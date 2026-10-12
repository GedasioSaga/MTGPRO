/**
 * O modelo do dock: quais painéis existem e onde eles começam.
 *
 * A geometria não foi desenhada aqui — ela é `forge-gui/res/defaults/match.xml`
 * transcrito. Aquele arquivo declara oito células em frações de 0 a 1, e é o
 * layout que todo mundo que abre o Forge desktop vê antes de mexer em nada.
 *
 * As frações são da área de conteúdo inteira e as células são CONTÍGUAS: o
 * `x+w` de uma é o `x` da vizinha (`SLayoutIO.java:466-486` lê a fração crua e
 * `SResizingUtil.java:145-191` converte para pixel com `Math.round`, justamente
 * para não sobrar meio pixel entre duas células). Não existe margem entre
 * células; a faixa de 5px que parece margem é a alça de redimensionamento
 * desenhada DENTRO de cada uma (ver `DOCK.BORDER_T` em `skin.ts`).
 */

import type { PlayerId } from '../../types/protocol.ts'
// Só o tipo de `layout.ts` entra em `dockGeometry.ts`, então este import não
// fecha ciclo em tempo de execução.
import { fillGap } from './dock/dockGeometry.ts'

/**
 * `EDocID` (`forge/gui/framework/EDocID.java:93-120`).
 *
 * Campos e mãos são indexados por assento — o Forge reserva oito de cada
 * (`FIELD_0..7`, `HAND_0..7`, `EDocID.java:103-120`). Nós paramos em quatro
 * porque quatro é o limite de mesa que este projeto vai ter, mas o índice é o
 * mesmo: `FIELD_<n>` é o campo do assento `n`.
 */
export type DocId =
  | 'REPORT_STACK'
  | 'REPORT_COMBAT'
  | 'REPORT_LOG'
  | 'REPORT_DEPENDENCIES'
  | 'REPORT_STATS'
  | 'BUTTON_DOCK'
  | 'REPORT_MESSAGE'
  | 'DEV_MODE'
  | 'CARD_DETAIL'
  | 'CARD_PICTURE'
  | `FIELD_${0 | 1 | 2 | 3}`
  | `HAND_${0 | 1 | 2 | 3}`

/** Limite de assentos desta mesa. O Forge vai a oito; nós, a quatro. */
export const MAX_SEATS = 4

export function fieldDoc(seat: PlayerId): DocId {
  return `FIELD_${seat as 0 | 1 | 2 | 3}`
}

export function handDoc(seat: PlayerId): DocId {
  return `HAND_${seat as 0 | 1 | 2 | 3}`
}

/** O assento embutido num `FIELD_n`/`HAND_n`, ou `null` se o doc não é de assento. */
export function seatOfDoc(id: DocId): PlayerId | null {
  const m = /^(?:FIELD|HAND)_(\d)$/.exec(id)
  return m === null ? null : Number(m[1])
}

/** Retângulo em frações de 0 a 1 da área de conteúdo. */
export interface CellRect {
  x: number
  y: number
  w: number
  h: number
}

export interface DockCell {
  /** Estável enquanto a célula existir; muda quando o usuário divide ou funde. */
  id: string
  rect: CellRect
  /** Ordem das abas, da esquerda para a direita. */
  docs: DocId[]
  /** Qual aba está à frente. Sempre um membro de `docs`. */
  active: DocId
}

export type DockLayout = DockCell[]

/**
 * `forge-gui/res/defaults/match.xml`, transcrito célula a célula.
 *
 * A ordem das abas dentro de cada célula é a ordem do XML, e ela importa: a
 * primeira listada é a que abre ativa.
 */
export const DEFAULT_MATCH_LAYOUT: DockLayout = [
  {
    id: 'c-reports',
    rect: { x: 0.0, y: 0.0, w: 0.2, h: 0.617 },
    // `REPORT_STATS` não é do `match.xml`: é nosso. A leitura de partida vivia
    // num trilho flutuante na borda direita da tela, fora do dock — um painel
    // que o dock não conhecia, não podia mover e não podia empilhar com os
    // outros. Como ela É um relatório, o lugar dela é junto dos relatórios.
    docs: ['REPORT_STACK', 'REPORT_COMBAT', 'REPORT_LOG', 'REPORT_DEPENDENCIES', 'REPORT_STATS'],
    active: 'REPORT_STACK',
  },
  {
    id: 'c-dock',
    rect: { x: 0.0, y: 0.617, w: 0.2, h: 0.115 },
    docs: ['BUTTON_DOCK'],
    active: 'BUTTON_DOCK',
  },
  {
    id: 'c-message',
    rect: { x: 0.0, y: 0.732, w: 0.2, h: 0.268 },
    docs: ['REPORT_MESSAGE', 'DEV_MODE'],
    active: 'REPORT_MESSAGE',
  },
  {
    id: 'c-field-top',
    rect: { x: 0.2, y: 0.0, w: 0.6, h: 0.364 },
    docs: ['FIELD_1'],
    active: 'FIELD_1',
  },
  {
    id: 'c-hand',
    rect: { x: 0.2, y: 0.732, w: 0.6, h: 0.268 },
    docs: ['HAND_0'],
    active: 'HAND_0',
  },
  {
    id: 'c-detail',
    rect: { x: 0.8, y: 0.0, w: 0.2, h: 0.466 },
    docs: ['CARD_DETAIL'],
    active: 'CARD_DETAIL',
  },
  {
    id: 'c-field-bottom',
    rect: { x: 0.2, y: 0.364, w: 0.6, h: 0.368 },
    docs: ['FIELD_0'],
    active: 'FIELD_0',
  },
  {
    id: 'c-picture',
    rect: { x: 0.8, y: 0.466, w: 0.2, h: 0.534 },
    docs: ['CARD_PICTURE'],
    active: 'CARD_PICTURE',
  },
]

/**
 * Títulos das abas que não dependem de quem está sentado.
 *
 * Os que dependem — campo e mão — saem de `docTitle` abaixo, porque o Forge
 * escreve o NOME DO JOGADOR na aba, não um rótulo genérico.
 *
 * Em português desde o redesign de 11/10/2026 (o desenho aprovado escreve
 * "Pilha 0", "Combate 0", "Carta em foco", "Sua mão"). "Log", "Dock",
 * "Prompt" e "Dev Mode" ficam como no Forge: são os nomes que o jogador de
 * Forge procura, e o desenho aprovado também os mantém.
 */
const STATIC_TITLES: Partial<Record<DocId, string>> = {
  REPORT_STACK: 'Pilha',
  REPORT_COMBAT: 'Combate',
  REPORT_LOG: 'Log',
  REPORT_DEPENDENCIES: 'Dependências',
  REPORT_STATS: 'Leitura',
  BUTTON_DOCK: 'Dock',
  REPORT_MESSAGE: 'Prompt',
  DEV_MODE: 'Dev Mode',
  CARD_DETAIL: 'Detalhe da carta',
  CARD_PICTURE: 'Carta em foco',
}

/**
 * O rótulo que aparece na aba.
 *
 * Três detalhes que vêm do Forge e não são decoração:
 *
 * - Aba de painel com conteúdo contável mostra a contagem (`VStack.java:129`,
 *   `VCombat.java:116`): `"Pilha 0"`, `"Combate 3"`.
 * - Aba de campo é o NOME do assento (o Forge escreve `"Gosford Field"`; o
 *   desenho aprovado em 11/10/2026 tirou o "Field", que só repetia o óbvio).
 * - Campo de oponente que mudou desde a última vez que foi olhado ganha
 *   `"(N novas)"` — é como o jogador sabe que algo aconteceu numa mesa que
 *   ele não está vendo. Sem isso, jogar de 3 ou 4 com os oponentes em aba
 *   seria jogar às cegas.
 *
 * A mão do assento local é "Sua mão"; `localSeat` ausente cai no nome.
 */
export function docTitle(
  id: DocId,
  ctx: {
    playerName: (seat: PlayerId) => string
    /** O assento deste cliente — a mão dele vira "Sua mão". */
    localSeat?: PlayerId
    /** Itens na pilha, para `REPORT_STACK`. */
    stackCount?: number
    /** Atacantes declarados, para `REPORT_COMBAT`. */
    combatCount?: number
    /** Novidades não vistas no campo do assento, para `FIELD_n`. */
    unseen?: (seat: PlayerId) => number
  },
): string {
  const seat = seatOfDoc(id)
  if (seat !== null) {
    if (id.startsWith('HAND_')) {
      return seat === ctx.localSeat ? 'Sua mão' : `Mão de ${ctx.playerName(seat)}`
    }
    const n = ctx.unseen?.(seat) ?? 0
    return n > 0 ? `${ctx.playerName(seat)} (${n} ${n === 1 ? 'nova' : 'novas'})` : ctx.playerName(seat)
  }
  if (id === 'REPORT_STACK' && ctx.stackCount !== undefined) {
    return `Pilha ${ctx.stackCount}`
  }
  if (id === 'REPORT_COMBAT' && ctx.combatCount !== undefined) {
    return `Combate ${ctx.combatCount}`
  }
  return STATIC_TITLES[id] ?? id
}

/** Quantas faixas de campo de oponente a mesa empilha, no máximo. */
export const FAIXAS_DE_OPONENTE = 2

/** Id estável da segunda faixa de oponente — a que nasce ao dividir a primeira. */
export const CELULA_SEGUNDA_FAIXA = 'c-field-top-2'

const EPS_LAYOUT = 1e-4

function perto(a: number, b: number): boolean {
  return Math.abs(a - b) < EPS_LAYOUT
}

/**
 * Como os oponentes se distribuem pelas faixas, de cima para baixo.
 *
 * Decisão do dono do projeto em 12/10/2026, olhando o Forge com quatro
 * jogadores: cada oponente ganha a SUA faixa de campo, empilhada acima da sua;
 * quando há mais oponentes do que faixas, o excedente vira ABA na faixa de
 * cima (`"Daniel Field | Aghon Field"`).
 *
 * A ordem é a de turno (`ordem` já vem rotacionada para o local ficar no 0), e
 * lida de cima para baixo ela termina em você: a faixa colada no seu campo é
 * a de quem joga logo antes de você — quem vai atacá-lo em seguida.
 */
export function faixasDeOponente(oponentes: readonly PlayerId[]): PlayerId[][] {
  if (oponentes.length <= 1) return [oponentes.slice()]
  const excedente = oponentes.length - (FAIXAS_DE_OPONENTE - 1)
  return [oponentes.slice(0, excedente), ...oponentes.slice(excedente).map((o) => [o])]
}

/** Troca os docs de campo e mão do assento `a` com os do `b`, em todo o layout. */
function trocarAssento(layout: DockLayout, a: PlayerId, b: PlayerId): DockLayout {
  if (a === b) return layout
  const troca = (d: DocId): DocId => {
    const seat = seatOfDoc(d)
    if (seat === a) return d.startsWith('FIELD_') ? fieldDoc(b) : handDoc(b)
    if (seat === b) return d.startsWith('FIELD_') ? fieldDoc(a) : handDoc(a)
    return d
  }
  return layout.map((c) => ({ ...c, docs: c.docs.map(troca), active: troca(c.active) }))
}

function semDocs(cell: DockCell, tirar: (d: DocId) => boolean): DockCell {
  const docs = cell.docs.filter((d) => !tirar(d))
  return { ...cell, docs, active: docs.includes(cell.active) ? cell.active : (docs[0] ?? cell.active) }
}

/**
 * Encaixa os assentos da mesa num layout de DUELO, criando as faixas e as abas
 * que faltam.
 *
 * O `match.xml` só declara `FIELD_0`, `FIELD_1` e `HAND_0` porque o Forge cria
 * os demais em tempo de execução (`CMatchUI.java:382-422` instancia um campo
 * por jogador; `VMatchUI.assignExtraFieldsToCells`, `VMatchUI.java:276-349`,
 * decide onde eles pousam).
 *
 * `base` é um layout de duas pessoas — o padrão ou o que o usuário arrumou
 * para o duelo. Com um oponente, nada muda. Com dois ou mais, a célula do
 * oponente vira duas faixas (`faixasDeOponente`):
 *
 * - quando o campo do oponente está logo acima do seu, na mesma coluna (o
 *   padrão), a altura dos DOIS é repartida em três faixas iguais — oponente,
 *   oponente, você;
 * - quando o usuário desmontou essa coluna, a célula do oponente é dividida
 *   ao meio, e o resto do layout dele fica como estava.
 *
 * As larguras de coluna e tudo o que não é campo vêm do `base`: quem ajustou
 * o duelo leva o ajuste para a mesa de três e de quatro.
 *
 * Só aceita layout de duelo. Aplicada sobre um layout que já tem as duas
 * faixas, dividiria de novo — para layout salvo de três ou quatro, quem
 * acerta os assentos é `reconciliarAssentos`.
 */
export function seatLayout(base0: DockLayout, ordem: readonly PlayerId[]): DockLayout {
  // `ordem[0]` é o assento local; o resto são os oponentes em ordem de turno a
  // partir dele. Quem produz essa lista é `seatOrderFrom` (`matchState.ts`),
  // que reproduz o `Collections.rotate(turnOrder, -localIndex)` de
  // `CMatchUI.sortPlayersForMultiplayer`.
  const assentos = ordem.slice(0, MAX_SEATS)
  const local = assentos[0] ?? 0
  const oponentes = assentos.slice(1)
  const ehCampoDeOponente = (d: DocId): boolean => d.startsWith('FIELD_') && seatOfDoc(d) !== local

  // O `match.xml` (e todo layout montado a partir dele) escreve o jogador local
  // como assento 0. Quem diz de quem é um layout é a MÃO aberta nele: sem a
  // mão do local, o layout é "do assento 0", e o 0 troca de lugar com o local.
  const base = base0.some((c) => c.docs.includes(handDoc(local))) ? base0 : trocarAssento(base0, 0, local)

  const anfitria = base.find((c) => c.docs.some(ehCampoDeOponente))
  if (anfitria === undefined) return base
  const minha = base.find((c) => c.docs.includes(fieldDoc(local)))

  // Tira todo campo de oponente de todo lugar — eles voltam abaixo, cada um na
  // sua faixa. A anfitriã pode ficar vazia por um instante; é preenchida já.
  const limpo = base.map((c) => semDocs(c, ehCampoDeOponente))
  const faixas = faixasDeOponente(oponentes)

  const preencher = (cell: DockCell, assentosDaFaixa: readonly PlayerId[]): DockCell => {
    const outros = cell.docs.filter((d) => !ehCampoDeOponente(d))
    const docs = [...assentosDaFaixa.map((s) => fieldDoc(s)), ...outros]
    return { ...cell, docs, active: docs[0] }
  }

  if (faixas.length === 1) {
    return limpo.map((c) => (c.id === anfitria.id ? preencher(c, faixas[0]) : c))
  }

  const r = anfitria.rect
  const empilhadaSobreMim =
    minha !== undefined &&
    minha.id !== anfitria.id &&
    perto(minha.rect.x, r.x) &&
    perto(minha.rect.w, r.w) &&
    perto(r.y + r.h, minha.rect.y)

  let rectTopo: CellRect
  let rectSegunda: CellRect
  let rectMinha: CellRect | null = null
  if (empilhadaSobreMim) {
    const alturaTotal = minha.rect.y + minha.rect.h - r.y
    const terco = alturaTotal / 3
    rectTopo = { x: r.x, y: r.y, w: r.w, h: terco }
    rectSegunda = { x: r.x, y: r.y + terco, w: r.w, h: terco }
    // A última faixa fecha exatamente na borda de baixo original: somar três
    // terços arredondados poderia deixar uma fresta de ponto flutuante.
    rectMinha = { x: r.x, y: r.y + 2 * terco, w: r.w, h: minha.rect.y + minha.rect.h - (r.y + 2 * terco) }
  } else {
    const metade = r.h / 2
    rectTopo = { x: r.x, y: r.y, w: r.w, h: metade }
    rectSegunda = { x: r.x, y: r.y + metade, w: r.w, h: r.h - metade }
  }

  const out: DockLayout = []
  for (const c of limpo) {
    if (c.id === anfitria.id) {
      out.push({ ...preencher(c, faixas[0]), rect: rectTopo })
      const docsSegunda = faixas[1].map((s) => fieldDoc(s))
      out.push({ id: CELULA_SEGUNDA_FAIXA, rect: rectSegunda, docs: docsSegunda, active: docsSegunda[0] })
    } else if (rectMinha !== null && minha !== undefined && c.id === minha.id) {
      out.push({ ...c, rect: rectMinha })
    } else {
      out.push(c)
    }
  }
  return out
}

/** Os docs que não dependem de assento, na ordem do layout padrão. */
const DOCS_FIXOS: readonly DocId[] = DEFAULT_MATCH_LAYOUT.flatMap((c) => c.docs).filter((d) => seatOfDoc(d) === null)

const DOCS_CONHECIDOS: ReadonlySet<string> = new Set<string>([
  ...DOCS_FIXOS,
  ...Array.from({ length: MAX_SEATS }, (_, n) => [`FIELD_${n}`, `HAND_${n}`]).flat(),
])

/**
 * Acerta um layout SALVO com os assentos desta partida, ou diz que ele não
 * serve (`null`, e quem chamou cai no padrão).
 *
 * Layout salvo é entrada hostil: pode ser de uma versão anterior da mesa, de
 * uma mesa com outro número de jogadores, ou editado à mão. O que é
 * consertável é consertado, sem jogar fora o arranjo do usuário:
 *
 * - aba de assento que não está nesta mesa (`FIELD_3` numa mesa de três) sai,
 *   e a célula que esvaziar é absorvida por um vizinho;
 * - aba desconhecida (nome que nenhuma versão usa mais) sai do mesmo jeito;
 * - aba repetida em duas células fica só na primeira;
 * - campo de oponente que falta entra como aba junto de outro oponente;
 * - painel fixo que falta (um que uma versão nova acrescentou) entra junto
 *   dos vizinhos dele no layout padrão.
 *
 * Não tem conserto — `null` — quando falta o seu campo, a sua mão, ou não
 * sobra lugar de oponente para receber um oponente; ou quando a geometria não
 * fecha (`layoutIsSound`).
 */
export function reconciliarAssentos(salvo: DockLayout, ordem: readonly PlayerId[]): DockLayout | null {
  const assentos = ordem.slice(0, MAX_SEATS)
  if (assentos.length === 0) return null
  const local = assentos[0]
  const naMesa = new Set(assentos)

  // 1) Tira o que não pertence: desconhecido, assento fora da mesa, repetido,
  //    e a mão de quem não é você (o padrão nunca mostra mão alheia aberta).
  const vistos = new Set<DocId>()
  let layout: DockLayout = salvo.map((c) =>
    semDocs(c, (d) => {
      if (!DOCS_CONHECIDOS.has(d)) return true
      const seat = seatOfDoc(d)
      if (seat !== null && !naMesa.has(seat)) return true
      if (d.startsWith('HAND_') && seat !== local) return true
      if (vistos.has(d)) return true
      vistos.add(d)
      return false
    }),
  )
  for (const vazia of layout.filter((c) => c.docs.length === 0).map((c) => c.id)) {
    layout = fillGap(layout, vazia)
  }
  if (layout.some((c) => c.docs.length === 0)) return null

  const presentes = new Set(layout.flatMap((c) => c.docs))
  if (!presentes.has(fieldDoc(local)) || !presentes.has(handDoc(local))) return null

  // 2) Oponente que falta entra como aba ao lado de outro oponente.
  const faltando = assentos.slice(1).map((s) => fieldDoc(s)).filter((d) => !presentes.has(d))
  if (faltando.length > 0) {
    const anfitria = layout.find((c) => c.docs.some((d) => d.startsWith('FIELD_') && seatOfDoc(d) !== local))
    if (anfitria === undefined) return null
    layout = layout.map((c) => (c.id === anfitria.id ? { ...c, docs: [...c.docs, ...faltando] } : c))
  }

  // 3) Painel fixo que falta entra junto dos vizinhos dele no padrão.
  for (const doc of DOCS_FIXOS) {
    if (presentes.has(doc)) continue
    const vizinhos = DEFAULT_MATCH_LAYOUT.find((c) => c.docs.includes(doc))?.docs ?? []
    const casa =
      layout.find((c) => c.docs.some((d) => vizinhos.includes(d))) ??
      layout.reduce((maior, c) => (c.rect.w * c.rect.h > maior.rect.w * maior.rect.h ? c : maior))
    layout = layout.map((c) => (c.id === casa.id ? { ...c, docs: [...c.docs, doc] } : c))
  }

  return layoutIsSound(layout) ? layout : null
}

/** Soma das áreas — deve dar 1 num layout íntegro. Usado pelo portão de validade. */
export function layoutCoverage(layout: DockLayout): number {
  return layout.reduce((sum, c) => sum + c.rect.w * c.rect.h, 0)
}

/**
 * Um layout é íntegro quando cobre a área toda sem sobrepor.
 *
 * Isto não é zelo: o dock deixa o usuário arrastar e redimensionar célula, e as
 * duas operações podem deixar buraco (`fillGap`, `SRearrangingUtil.java:313-459`,
 * existe justamente para tapar). Um buraco não aparece como erro — aparece como
 * um retângulo preto no meio da tela. Melhor detectar na conta.
 */
export function layoutIsSound(layout: DockLayout, epsilon = 0.002): boolean {
  if (Math.abs(layoutCoverage(layout) - 1) > epsilon) return false
  for (let i = 0; i < layout.length; i++) {
    for (let j = i + 1; j < layout.length; j++) {
      const a = layout[i].rect
      const b = layout[j].rect
      const overlapX = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)
      const overlapY = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y)
      if (overlapX > epsilon && overlapY > epsilon) return false
    }
  }
  return true
}
