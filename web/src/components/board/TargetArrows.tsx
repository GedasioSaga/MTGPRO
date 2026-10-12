import { useCallback, useEffect, useRef, useState } from 'react'
import type { Defender, GameView, ObjectId } from '../../types/protocol'
import { defenderObject, defenderPlayer } from '../../types/protocol'
import { EVENTO_LAYOUT_DA_MESA } from '../forge/dock/eventoLayout'
import { EMPTY_COMBAT_PLAN } from './combatPlan'
import type { CombatPlan } from './combatPlan'

type ArrowTone = 'breach' | 'spell' | 'attack' | 'block'

interface Point {
  x: number
  y: number
}

interface Arrow {
  key: string
  tone: ArrowTone
  from: Point
  to: Point
  /** Só o vetor de dano ao jogador carrega número. */
  label: string | null
  /** Onde o número mora. Sempre colado no ALVO, nunca solto no vão. */
  labelAt: Point | null
}

/**
 * Cores das setas. As de ataque e bloqueio são as mesmas das marcas de
 * combate na carta (`forge/play/play.css`, `.forgeCombatBadge--*`), e
 * `breach`/`block` coincidem com o vermelho e o azul de mana da base moderna
 * (`--mod-mana-r`, `--mod-mana-u`). Ficam literais aqui porque viram atributo
 * `fill`/`stroke` de SVG e cor de `<marker>`, que não herdam bem `var()`.
 */
const TONE_COLOR: Record<ArrowTone, string> = {
  breach: '#e8604f',
  spell: '#e8a94c',
  // Medido no arco de combate do Forge (`docs/ref/forge/interface-overview.png`,
  // ampliado 3x): laranja saturado, translúcido, uma faixa por atacante.
  attack: '#e2761b',
  // Azul do outro lado do círculo do laranja: bloqueio e ataque são as duas
  // pontas do mesmo combate, e precisam se separar num relance.
  block: '#3d8fd6',
}

/**
 * O número de dano na ponta do traço, na pele moderna (11/10/2026): Jost no
 * lugar da fonte de exibição antiga, e a pastilha no escuro da base. Por
 * `style` inline porque a regra base mora em `App.css`, fora desta peça, e
 * estilo inline vence classe sem precisar de `!important`.
 */
const ESTILO_NUMERO = { fontFamily: 'var(--mod-fonte)', fontWeight: 600 } as const
const ESTILO_PASTILHA = { fill: 'rgb(8 8 13 / 0.92)', stroke: 'rgb(232 96 79 / 0.5)' } as const

/** Comprimento do traço de dano, em px de tela. Curto de propósito. */
const STUB_LENGTH = 46
/** Distância do número ao centro do alvo, na direção de onde o dano vem. */
const LABEL_OFFSET = 34

/** Quanto a ponta recua para não entrar por baixo da carta. */
const EDGE_INSET = 0.44
/** Quanto a curva arqueia em relação ao comprimento do vão. */
const BOW = 0.16
/**
 * Teto da janela de reassentamento: cobre transições de tap, leque e entrada de
 * carta. É teto, não duração — o laço para antes quando a medição estabiliza.
 */
const SETTLE_MS = 900

/**
 * Quantos quadros seguidos sem mudança encerram o reassentamento.
 *
 * Três, e não um: uma animação com mola passa pelo valor final e volta, então
 * um único quadro estável pode ser o pico da oscilação e não o repouso.
 */
const QUADROS_ESTAVEIS = 3

/**
 * Ataque/bloqueio que o jogador está montando no cliente (defeito 9), ainda
 * NÃO aceito pelo servidor — `card.attacking`/`blocking` da `view` só mudam
 * depois que o `DeclareAttack`/`DeclareBlockFrame` é validado e os eventos
 * voltam. Sem isto a seta só apareceria DEPOIS de clicar em "Confirmar", e o
 * pedido da tarefa é ver a seta enquanto monta: "Clico nas minhas criaturas e
 * cada uma passa a atacar ele, com seta ligando as duas."
 */
export interface CombatDraft {
  attackers: readonly (readonly [ObjectId, Defender])[]
  blockers: readonly (readonly [ObjectId, ObjectId])[]
}

export interface TargetArrowsProps {
  view: GameView
  plan?: CombatPlan
  combatDraft?: CombatDraft
  /** Só as setas de ataque e bloqueio — quando a preferência de setas está
   *  desligada, o combate continua aparecendo e as setas de mágica não. */
  somenteCombate?: boolean
}

/**
 * Vetores de alvo, ancorados no DOM real.
 *
 * Três tipos, e cada um existe por um motivo diferente:
 *
 * - **ataque**: um arco por atacante, ligando a criatura a quem ela ataca. Numa
 *   mesa de três ou quatro, é a única coisa que responde "atacando QUEM" — ver
 *   o comentário grande em `collectArrows`, que explica por que esta seta não
 *   existia antes e por que passou a existir.
 * - **arrombamento**: o dano que PASSA vira um traço CURTO encostado no retrato
 *   do defensor, com o número ancorado nele — não um vetor atravessando a tela.
 * - **mágica**: setas finas do que está na pilha para o que ele mira.
 */
export function TargetArrows({ view, plan = EMPTY_COMBAT_PLAN, combatDraft, somenteCombate = false }: TargetArrowsProps) {
  const [arrows, setArrows] = useState<Arrow[]>([])

  /**
   * Assinatura da última medição aceita.
   *
   * Num ref, e não lida de dentro do atualizador de `setArrows`: o atualizador
   * roda na fase de render, não no ato da chamada, então uma variável escrita
   * lá dentro ainda estaria falsa quando o laço a lesse. O ref é síncrono e
   * responde na hora.
   */
  const ultima = useRef('')

  /** Remede e diz se alguma coisa mudou de lugar. */
  const measure = useCallback((): boolean => {
    const todas = collectArrows(view, plan, combatDraft)
    const next = somenteCombate ? todas.filter((a) => a.tone === 'attack' || a.tone === 'block') : todas
    const assinatura = signature(next)
    if (assinatura === ultima.current) return false
    ultima.current = assinatura
    setArrows(next)
    return true
  }, [view, plan, combatDraft, somenteCombate])

  /**
   * Batida do dock: troca de aba e divisória arrastada mexem nas âncoras sem
   * mudar `view` nem a janela. Cada aviso reabre o laço de reassentamento
   * abaixo — a aba nova entra num esmaecimento curto e a velha ainda está no
   * DOM por esse tempo, então uma medição só pegaria a âncora velha.
   */
  const [batidaDoDock, setBatidaDoDock] = useState(0)
  useEffect(() => {
    const onLayout = (): void => setBatidaDoDock((n) => n + 1)
    window.addEventListener(EVENTO_LAYOUT_DA_MESA, onLayout)
    return () => window.removeEventListener(EVENTO_LAYOUT_DA_MESA, onLayout)
  }, [])

  useEffect(() => {
    measure()
    // O tabuleiro ainda está animando quando a view chega; remedir por alguns
    // quadros é o que impede a seta de apontar para onde a carta ESTAVA.
    //
    // Mas o laço para quando a medição ASSENTA, não quando o relógio acaba.
    // Antes ele rodava os 900ms inteiros — cerca de 54 quadros — e cada quadro
    // fazia um `querySelector` mais um `getBoundingClientRect` por seta. Com
    // quatro atacantes isso dava umas 540 leituras forçadas de layout a cada
    // evento do motor, e `getBoundingClientRect` foi o item mais caro do perfil
    // de produção. As setas assentam em três ou quatro quadros; o resto era
    // trabalho jogado fora.
    //
    // `SETTLE_MS` continua existindo como TETO, para o caso de uma animação
    // longa nunca estabilizar dentro da janela.
    let frame = 0
    let estaveis = 0
    const started = performance.now()
    const loop = (): void => {
      estaveis = measure() ? 0 : estaveis + 1
      if (estaveis < QUADROS_ESTAVEIS && performance.now() - started < SETTLE_MS) {
        frame = requestAnimationFrame(loop)
      }
    }
    frame = requestAnimationFrame(loop)
    return () => cancelAnimationFrame(frame)
  }, [measure, batidaDoDock])

  useEffect(() => {
    // `measure` agora devolve se mudou; aqui o retorno não interessa.
    const onResize = (): void => {
      measure()
    }
    // Campo que rola por dentro também tira a âncora do lugar (revisão R2,
    // `TargetArrows.tsx:162`): captura, porque rolagem de elemento não sobe
    // até a janela, e no máximo uma medição por quadro.
    let quadro = 0
    const onScroll = (): void => {
      if (quadro !== 0) return
      quadro = requestAnimationFrame(() => {
        quadro = 0
        measure()
      })
    }
    window.addEventListener('resize', onResize)
    window.addEventListener('scroll', onScroll, true)
    return () => {
      window.removeEventListener('resize', onResize)
      window.removeEventListener('scroll', onScroll, true)
      cancelAnimationFrame(quadro)
    }
  }, [measure])

  if (arrows.length === 0) return null

  return (
    <svg className="target-arrows" aria-hidden="true" focusable="false">
      <defs>
        {(Object.keys(TONE_COLOR) as ArrowTone[]).map((tone) => (
          <marker
            key={tone}
            id={`arrow-head-${tone}`}
            viewBox="0 0 10 10"
            refX="7"
            refY="5"
            markerWidth={tone === 'breach' ? 4 : 7}
            markerHeight={tone === 'breach' ? 4 : 7}
            orient="auto-start-reverse"
          >
            <path d="M 0 0 L 10 5 L 0 10 z" fill={TONE_COLOR[tone]} />
          </marker>
        ))}
      </defs>

      {arrows.map((arrow) => {
        const d =
          arrow.tone === 'breach'
            ? `M ${round(arrow.from.x)} ${round(arrow.from.y)} L ${round(arrow.to.x)} ${round(arrow.to.y)}`
            : curve(arrow.from, arrow.to)
        const color = TONE_COLOR[arrow.tone]
        return (
          <g key={arrow.key} className={`target-arrows__group target-arrows__group--${arrow.tone}`}>
            <path className="target-arrows__halo" d={d} stroke={color} />
            <path
              className="target-arrows__line"
              d={d}
              stroke={color}
              markerEnd={`url(#arrow-head-${arrow.tone})`}
            />
            {arrow.label === null || arrow.labelAt === null ? (
              <circle
                className="target-arrows__origin"
                cx={arrow.from.x}
                cy={arrow.from.y}
                r={3.5}
                fill={color}
              />
            ) : (
              <>
                <circle
                  className="target-arrows__chip"
                  cx={arrow.labelAt.x}
                  cy={arrow.labelAt.y}
                  r={14}
                  style={ESTILO_PASTILHA}
                />
                <text
                  className="target-arrows__label"
                  x={arrow.labelAt.x}
                  y={arrow.labelAt.y}
                  fill={color}
                  style={ESTILO_NUMERO}
                >
                  {arrow.label}
                </text>
              </>
            )}
          </g>
        )
      })}
    </svg>
  )
}

// ---------------------------------------------------------------------------
// Coleta
// ---------------------------------------------------------------------------

/** Âncora de um `Defender` (jogador OU permanente) — usada tanto pelas setas
 *  de ataque já confirmadas quanto pelo rascunho ainda em construção. */
function defenderAnchor(view: GameView, defender: Defender): Anchor | null {
  const alvoJogador = defenderPlayer(defender)
  if (alvoJogador !== null) {
    return (
      anchorRect(`[data-player-portrait="${alvoJogador}"]`) ??
      playerAnchor(alvoJogador) ??
      anchorRect(`[data-doc-id="FIELD_${alvoJogador}"]`)
    )
  }
  const alvoObjeto = defenderObject(defender)
  return alvoObjeto !== null ? cardOrTabAnchor(view, alvoObjeto) : null
}

function collectArrows(view: GameView, plan: CombatPlan, draft?: CombatDraft): Arrow[] {
  const arrows: Arrow[] = []

  // O rascunho de ataque/bloqueio (defeito 9): mesmo tom que o ataque
  // confirmado abaixo, porque é a MESMA relação — só ainda não validada pelo
  // servidor. Entra ANTES do loop de `view.cards` de propósito: se o clique
  // já foi confirmado e os eventos ainda não voltaram, as duas fontes podem
  // coincidir por um instante, e não há problema em desenhar a mesma seta
  // duas vezes (chaves diferentes, mesmo traço por cima do outro).
  if (draft !== undefined) {
    for (const [atacante, defensor] of draft.attackers) {
      const source = cardOrTabAnchor(view, atacante)
      const target = defenderAnchor(view, defensor)
      if (source === null || target === null || mesmoLugar(source, target)) continue
      arrows.push({ key: `atk-draft-${atacante}`, tone: 'attack', label: null, labelAt: null, ...trim(source, target) })
    }
    for (const [bloqueador, atacante] of draft.blockers) {
      const source = cardOrTabAnchor(view, bloqueador)
      const target = cardOrTabAnchor(view, atacante)
      if (source === null || target === null || mesmoLugar(source, target)) continue
      arrows.push({
        key: `blk-draft-${bloqueador}-${atacante}`,
        tone: 'block',
        label: null,
        labelAt: null,
        ...trim(source, target),
      })
    }
  }

  // Uma seta por ATACANTE, do atacante para quem ele está atacando.
  //
  // Este bloco reverte uma decisão que estava certa e deixou de estar. A mesa
  // antiga era de duelo e pareava atacante e bloqueador por COLUNA: quem ataca
  // quem se lia pela posição, e seta atravessando a tela só somava ruído.
  //
  // A mesa do Forge não pareia coluna, e tem até três oponentes. Aí "aquela
  // criatura está atacando" deixa de ser a informação: a informação é "atacando
  // QUEM", e nenhum destaque na própria carta responde isso. O Forge desenha um
  // arco por atacante justamente por causa disso.
  //
  // Quando o campo do defensor está numa aba escondida, o alvo vira a ABA dele
  // — a pergunta continua respondida, e o jogador ainda descobre para onde
  // olhar. É a única parte daqui que o original não faz.
  for (const card of view.cards) {
    if (card.attacking === null || card.zone !== 'Battlefield') continue
    // O atacante também pode estar numa aba escondida — o de um oponente
    // atacando outro, com o campo dele atrás de outra aba.
    const source = cardOrTabAnchor(view, card.id)
    if (source === null) continue

    const target = defenderAnchor(view, card.attacking)
    if (target === null || mesmoLugar(source, target)) continue

    arrows.push({
      key: `atk-${card.id}`,
      tone: 'attack',
      label: null,
      labelAt: null,
      ...trim(source, target),
    })
  }

  // Uma seta por par bloqueador → atacante, já aceito pelo motor. Antes só o
  // RASCUNHO de bloqueio tinha seta: confirmado o bloqueio, ou quando quem
  // bloqueava era o oponente, nada na mesa dizia quem segurava quem (relato
  // jogando, 11/10/2026).
  for (const card of view.cards) {
    if (card.blocking.length === 0 || card.zone !== 'Battlefield') continue
    const source = cardOrTabAnchor(view, card.id)
    if (source === null) continue
    for (const atacante of card.blocking) {
      const target = cardOrTabAnchor(view, atacante)
      if (target === null || mesmoLugar(source, target)) continue
      arrows.push({ key: `blk-${card.id}-${atacante}`, tone: 'block', label: null, labelAt: null, ...trim(source, target) })
    }
  }

  // Um único vetor para todo o dano que passa, do arrombamento ao retrato.
  if (plan.active && plan.breachDamage > 0 && plan.defender !== null) {
    const source = anchorRect('[data-breach-anchor="true"]')
    const target = anchorRect(`[data-player-portrait="${plan.defender}"]`)
    if (source !== null && target !== null) {
      const span = trim(source, target)
      arrows.push({
        key: 'breach',
        tone: 'breach',
        label: `-${plan.breachDamage}`,
        labelAt: offsetToward(target.center, span.from, target.radius + LABEL_OFFSET),
        ...stub(span, STUB_LENGTH),
      })
    }
  }

  for (const item of view.stack) {
    // A pilha também é uma aba: com outro relatório à frente, a seta sai da
    // aba "Pilha", que é onde o jogador clica para ver o item.
    const source =
      anchorRect(`[data-stack-id="${item.id}"]`) ??
      cardOrTabAnchor(view, item.sourceCard) ??
      anchorRect('.dock-tab[data-doc-id="REPORT_STACK"]')
    if (source === null) continue
    for (const target of item.targets) {
      const to = cardOrTabAnchor(view, target)
      if (to !== null && !mesmoLugar(source, to)) {
        arrows.push({ key: `spl-${item.id}-c${target}`, tone: 'spell', label: null, labelAt: null, ...trim(source, to) })
      }
    }
    for (const target of item.targetPlayers) {
      const to = playerOrTabAnchor(target)
      if (to !== null && !mesmoLugar(source, to)) {
        arrows.push({ key: `spl-${item.id}-p${target}`, tone: 'spell', label: null, labelAt: null, ...trim(source, to) })
      }
    }
  }

  return arrows
}

interface Anchor {
  center: Point
  radius: number
}

function anchorRect(selector: string): Anchor | null {
  const element = document.querySelector(selector)
  if (element === null) return null
  const rect = element.getBoundingClientRect()
  if (rect.width === 0 && rect.height === 0) return null
  return {
    center: { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 },
    radius: Math.min(rect.width, rect.height) * EDGE_INSET,
  }
}

function cardAnchor(id: ObjectId): Anchor | null {
  return anchorRect(`[data-card-id="${id}"]`)
}

function playerAnchor(id: ObjectId): Anchor | null {
  return anchorRect(`[data-player-id="${id}"]`)
}

/** A aba do campo de um assento no dock (`Dock.tsx` marca `data-doc-id`). */
function fieldTabAnchor(seat: ObjectId): Anchor | null {
  return anchorRect(`.dock-tab[data-doc-id="FIELD_${seat}"]`)
}

/**
 * A carta, ou a ABA do campo do dono dela quando o campo está escondido atrás
 * de outra aba (mesa de três e de quatro). Sem isto, mirar ou bloquear algo de
 * um oponente que não está à frente não desenhava seta nenhuma — e a seta é o
 * que diz "atacando QUEM" e "mirando O QUÊ". Apontar para a aba ainda responde
 * a pergunta e diz onde clicar para ver.
 */
function cardOrTabAnchor(view: GameView, id: ObjectId): Anchor | null {
  const direta = cardAnchor(id)
  if (direta !== null) return direta
  const carta = view.cards.find((c) => c.id === id)
  if (carta === undefined || carta.zone !== 'Battlefield') return null
  return fieldTabAnchor(carta.controller)
}

/** O avatar do jogador, ou a aba do campo dele se estiver escondido. */
function playerOrTabAnchor(id: ObjectId): Anchor | null {
  return playerAnchor(id) ?? fieldTabAnchor(id)
}

/** Duas pontas no mesmo lugar (as duas caíram na mesma aba) não são seta. */
function mesmoLugar(a: Anchor, b: Anchor): boolean {
  return Math.abs(a.center.x - b.center.x) < 1 && Math.abs(a.center.y - b.center.y) < 1
}

/** Encosta as pontas na borda de cada âncora em vez de no centro. */
function trim(from: Anchor, to: Anchor): { from: Point; to: Point } {
  const dx = to.center.x - from.center.x
  const dy = to.center.y - from.center.y
  const length = Math.hypot(dx, dy)
  if (length < 1) return { from: from.center, to: to.center }
  const ux = dx / length
  const uy = dy / length
  return {
    from: { x: from.center.x + ux * from.radius, y: from.center.y + uy * from.radius },
    to: { x: to.center.x - ux * to.radius, y: to.center.y - uy * to.radius },
  }
}

/**
 * Encurta um vão para um traço colado no ALVO. O olho completa o resto do
 * caminho sozinho; a flecha inteira só serviria para gritar.
 */
function stub(span: { from: Point; to: Point }, length: number): { from: Point; to: Point } {
  const dx = span.to.x - span.from.x
  const dy = span.to.y - span.from.y
  const total = Math.hypot(dx, dy)
  if (total <= length) return span
  return {
    from: {
      x: span.to.x - (dx / total) * length,
      y: span.to.y - (dy / total) * length,
    },
    to: span.to,
  }
}

/** Ponto a `distance` de `origin`, na direção de `toward`. */
function offsetToward(origin: Point, toward: Point, distance: number): Point {
  const dx = toward.x - origin.x
  const dy = toward.y - origin.y
  const length = Math.hypot(dx, dy)
  if (length < 1) return origin
  return { x: origin.x + (dx / length) * distance, y: origin.y + (dy / length) * distance }
}

/** Bezier quadrática arqueada para a lateral: duas setas paralelas não colam. */
function curve(from: Point, to: Point): string {
  const dx = to.x - from.x
  const dy = to.y - from.y
  const length = Math.hypot(dx, dy) || 1
  const mx = (from.x + to.x) / 2
  const my = (from.y + to.y) / 2
  const bow = length * BOW
  const cx = mx + (-dy / length) * bow
  const cy = my + (dx / length) * bow
  return `M ${round(from.x)} ${round(from.y)} Q ${round(cx)} ${round(cy)} ${round(to.x)} ${round(to.y)}`
}

function round(value: number): number {
  return Math.round(value * 10) / 10
}

function signature(arrows: readonly Arrow[]): string {
  return arrows
    .map((a) => `${a.key}:${round(a.from.x)},${round(a.from.y)}>${round(a.to.x)},${round(a.to.y)}`)
    .join('|')
}
