/**
 * O VField do Forge desktop: a coluna de identidade do jogador (retrato +
 * painel de detalhes) mais a trilha de fases, ao lado do campo de batalha.
 *
 * Proporções de `VField.java:168-171` (`FIELD.*` em `skin.ts`) — vêm de
 * restrições MigLayout travadas (`w 10%!`, `w 5%!`, `w 85%!`), então são
 * exatas, não sugestões. Este componente NÃO desenha o campo de batalha: ele
 * reserva os 85% (`FIELD.TABLE_W`) e desenha o que vier em `children` ali.
 */

import clsx from 'clsx'
import { memo, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { useMovimentoReduzido } from '../../../design/moderno'
import { IconeLapis, ImagemDoRetrato, JanelaDeRetrato } from '../../avatar/Retrato'
import { rotuloDaChave } from '../../avatar/retratos'
import { useChaveDoJogador } from '../../avatar/useChaveDoJogador'
import { useComandanteDoAssento, useRetratoDoJogador } from '../../avatar/useRetratoDoJogador'
import { CRITICAL, FIELD } from '../skin'
import type { Seat } from '../types'
import type { Step } from '../../../types/protocol'
import { status } from '../../../design/tokens'
import { cssVars } from '../../board/boardVisuals'
import { textoDosAtacantes, type DefensorEscolhido } from '../input/modoCombate'
import { IconeEspadas } from '../play/CardFace'
import { CantoDoCampo, useCantoReservado } from '../play/cantoDoCampo'
import { portraitFor } from './avatarIdentity'
import { useAnimatedLife, useLifeFlash } from './lifeMotion'
import { PlayerDetailsPanel } from './PlayerDetailsPanel'
import type { FieldZoneKey } from './PlayerDetailsPanel'
import { ComandoNaMesa } from './ComandoNaMesa'
import { DanoDeComandante } from './DanoDeComandante'
import { PhaseTrack } from './PhaseTrack'
import './field.css'

/**
 * A cor do veneno — a única do campo que não tem token na base moderna
 * (`--mod-*` não modela veneno), então vem de `design/tokens.status`. As
 * demais (vez, prioridade, vida crítica, pulso de ganho/perda) saem de
 * `--mod-*`/`--mesa-*` direto no `field.css`.
 */
const LIFE_VARS = cssVars({
  '--forge-poison': status.poison,
  // Em variável, não em `height` direto: na faixa baixa da mesa de 4 o cartão
  // vira linha e a vida passa a ocupar a altura toda (`field.css`, modo compacto).
  '--forge-vida-h': `${FIELD.LIFE_BAR_H}px`,
})

export interface FieldProps {
  seat: Seat
  /** `GameView.step` — a mesma fase para os dois lados da mesa; só o painel muda com o assento. */
  currentStep: Step
  /** Campo espelhado — o do oponente, no topo da tela. Inverte avatar/detalhes, NÃO a trilha de fases. */
  mirror?: boolean
  /** Passos com parada armada — mesmo conjunto em toda trilha da mesa (ver `PhaseTrack.tsx`). */
  armedStops?: ReadonlySet<Step>
  onToggleStop?: (step: Step) => void
  onOpenZone?: (zone: FieldZoneKey) => void
  /** Zonas com carta da pergunta em aberto dentro (`zonasComAcao`): o ícone acende. */
  zonasAcesas?: ReadonlySet<FieldZoneKey>
  /**
   * Este assento é um alvo legal agora (defeito 7).
   *
   * Uma mágica que mira jogador — Lightning Bolt no jogador 2 — não tem carta
   * para acender: o alvo é o avatar. Sem isto, o modo de alvo acende as
   * criaturas e deixa o jogador sem caminho para mirar a cara de alguém.
   */
  alvoAceso?: boolean
  /**
   * No modo de ataque, este jogador é o defensor corrente ou já recebe
   * atacante (`modoCombate.ts`, `estadoDoDefensor`): o retrato sai do verde
   * de "dá para atacar" para o laranja da seta, com o selo de quantos vão nele.
   */
  defensorEscolhido?: DefensorEscolhido
  /** Clique no avatar. Só faz sentido enquanto se escolhe alvo. */
  onEscolherJogador?: () => void
  /** Nome de um assento pelo id — para os selos de dano de comandante dizerem de quem é o comandante. */
  nomeDoAssento?: (id: number) => string
  /** O campo de batalha em si — quem chama desenha; este componente só reserva os 85% (`FIELD.TABLE_W`). */
  children?: ReactNode
  className?: string
}

/**
 * `React.memo` de comparador PADRÃO — mais hígiene que ganho hoje, e por
 * honestidade vale registrar por quê: `ForgeMatch.tsx::render` cria
 * `onOpenZone`/`onEscolherJogador` como arrow function nova a cada chamada, e
 * `children` (o `<AutoSize><PlayArea/></AutoSize>` do campo) é elemento JSX
 * novo a cada render dali — nenhum dos dois é meu arquivo para estabilizar.
 * Com isso, a comparação rasa quase nunca bate e `Field` continua
 * redesenhando a cada quadro. NÃO dá para excluir `children` do comparador
 * para forçar o bail: React reconciliaria com a árvore VELHA de `children`, e
 * é exatamente o "memoização errada congela a mesa num quadro velho" que a
 * tarefa pede para evitar. O ganho de verdade mora um nível abaixo — em
 * `PlayArea`, que É memoizável (não recebe `children`) e É onde o custo por
 * carta de fato vive; `Field` em si é barato (alguns `div`, um retrato, uma
 * trilha de 12 células).
 */
export const Field = memo(function Field({
  seat,
  currentStep,
  mirror = false,
  armedStops,
  onToggleStop,
  onOpenZone,
  zonasAcesas,
  alvoAceso = false,
  defensorEscolhido,
  onEscolherJogador,
  nomeDoAssento = nomeDoAssentoPadrao,
  children,
  className,
}: FieldProps) {
  const reduced = useMovimentoReduzido()
  const life = useAnimatedLife(seat.life, reduced)
  const flash = useLifeFlash(seat.life, reduced)
  const portrait = portraitFor(seat.name)
  const chaveDoRetrato = useChaveDoJogador(seat.id)
  // Sem retrato escolhido, o Commander mostra a arte do comandante; o Duelo, as iniciais.
  const comandante = useComandanteDoAssento(seat.id, seat.comandante)
  const retrato = useRetratoDoJogador(chaveDoRetrato, comandante)
  const [trocandoRetrato, setTrocandoRetrato] = useState(false)
  const cantoRef = useRef<HTMLDivElement>(null)
  const canto = useCantoReservado(cantoRef, mirror)

  const lifeCritical = seat.life <= CRITICAL.LIFE
  const poisonCritical = seat.poison >= CRITICAL.POISON
  const hasPoison = seat.poison > 0

  return (
    <div
      className={clsx(
        'forge-field',
        seat.hasLost && 'forge-field--lost',
        // A faixa INTEIRA do assento acende, não só o degrau da trilha —
        // "sou eu ou inimigo?" (defeito 6) não pode depender de achar o
        // único chip colorido entre 24 quase-idênticos numa coluna de 54px.
        // O contorno dourado que esta classe acende é do painel inteiro e
        // mora em `dock.css` (`:has`), não aqui.
        seat.isActive && 'forge-field--active-turn',
        className,
      )}
    >
      <div
        className={clsx('forge-field__side', mirror && 'forge-field__side--mirror')}
        style={{ width: `${FIELD.SIDE_W * 100}%` }}
      >
        {/* Ancora as setas de alvo de `TargetArrows.tsx`: `data-player-portrait` para dano
            de combate no jogador, `data-player-id` para feitiço/habilidade que mira o
            jogador. Os dois na mesma célula porque são o mesmo "cabeçalho do assento". */}
        <div
          className={clsx(
            'forge-field__avatar',
            alvoAceso && 'forgePlayable',
            defensorEscolhido !== undefined && 'forge-field__avatar--defensor',
            defensorEscolhido?.corrente === true && 'forge-field__avatar--corrente',
          )}
          data-player-portrait={seat.id}
          data-player-id={seat.id}
          style={{ height: `${FIELD.AVATAR_H * 100}%` }}
          // Só vira botão quando é de fato mirável. Avatar clicável o tempo
          // todo prometeria uma ação que não existe fora do modo de alvo.
          role={alvoAceso ? 'button' : undefined}
          tabIndex={alvoAceso ? 0 : undefined}
          // O defensor corrente é o "item atual" do conjunto de defensores:
          // o leitor de tela anuncia para quem vão as próximas criaturas.
          aria-current={alvoAceso && defensorEscolhido?.corrente === true ? 'true' : undefined}
          onClick={alvoAceso ? onEscolherJogador : undefined}
          onKeyDown={
            alvoAceso
              ? (e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault()
                    onEscolherJogador?.()
                  }
                }
              : undefined
          }
        >
          <div
            className="forge-field__portrait"
            style={{ background: portrait.gradient, color: portrait.onColor }}
          >
            <span className="forge-field__initials">{portrait.initials}</span>
            <ImagemDoRetrato retrato={retrato} />
            {/* Atalho para trocar o retrato. Some no modo de alvo: ali o
                clique no avatar é a escolha do alvo, e um botão por cima
                roubaria o clique de quem mira. */}
            {alvoAceso ? null : (
              <button
                type="button"
                className="forge-field__trocarRetrato"
                aria-label={
                  chaveDoRetrato === 'voce'
                    ? `Trocar o seu retrato (${seat.name})`
                    : `Trocar o retrato do ${rotuloDaChave(chaveDoRetrato)} (${seat.name})`
                }
                title="Trocar retrato"
                aria-haspopup="dialog"
                onClick={() => setTrocandoRetrato(true)}
              >
                <IconeLapis />
              </button>
            )}
          </div>
          {defensorEscolhido !== undefined && defensorEscolhido.atacantes > 0 ? (
            <span
              className="forge-seloAtaque forge-field__seloAtaque"
              role="img"
              aria-label={textoDosAtacantes(defensorEscolhido.atacantes, seat.name)}
              title={textoDosAtacantes(defensorEscolhido.atacantes, seat.name)}
            >
              <IconeEspadas />
              {defensorEscolhido.atacantes}
            </span>
          ) : null}
          {trocandoRetrato ? (
            <JanelaDeRetrato chave={chaveDoRetrato} contexto="mesa" onFechar={() => setTrocandoRetrato(false)} />
          ) : null}
          {/* "De quem é a vez" e "quem tem prioridade" são perguntas
              diferentes (turno passa de vez em quando; prioridade troca a
              cada ação). Este selo NÃO se funde com `--active-turn` acima —
              cor diferente (teal, não amarelo), forma diferente (anel no
              retrato, não contorno da faixa) — porque as duas podem
              divergir ao mesmo tempo (ex.: seu turno, oponente responde com
              prioridade). */}
          {seat.hasPriority && (
            <span
              className="forge-field__priority-badge"
              role="img"
              aria-label={`${seat.name} está com a prioridade`}
              title={`${seat.name}: prioridade`}
            />
          )}
          {/* DE QUEM É A VEZ, ESCRITO.
              O anel amarelo de `--active-turn` já dizia isso, mas ele contorna
              a faixa INTEIRA — fica longe do avatar, que é onde o olho procura
              "quem é quem", e some do enquadramento assim que o jogador olha
              só a coluna de estatísticas. O ponto teal ao lado é PRIORIDADE,
              outra pergunta, e sem rótulo os dois viram um adorno só.
              Relatado em 28/08/2026: "nesses momentos não sei quem é a vez".
              Duas letras no lugar certo resolvem o que 3px de contorno a 900px
              de distância não resolviam. */}
          {seat.isActive && (
            <span
              className="forge-field__turn-badge forge-caps"
              title={`É a vez de ${seat.name}`}
            >
              {seat.isLocal ? 'Sua vez' : 'Vez'}
            </span>
          )}
          <div
            className={clsx(
              'forge-field__life-bar',
              lifeCritical && 'forge-field__life-bar--critical',
              flash !== null && `forge-field__life-bar--${flash}`,
            )}
            style={LIFE_VARS}
          >
            {hasPoison ? (
              <>
                <span className="forge-field__life-value forge-field__life-value--split">{life}</span>
                <span
                  className={clsx(
                    'forge-field__poison-value',
                    poisonCritical && 'forge-field__poison-value--critical',
                  )}
                  aria-label={`Veneno: ${seat.poison}`}
                >
                  {seat.poison}
                </span>
              </>
            ) : (
              <span className="forge-field__life-value">{life}</span>
            )}
          </div>
        </div>
        <div className="forge-field__details" style={{ height: `${FIELD.DETAILS_H * 100}%` }}>
          <PlayerDetailsPanel seat={seat} onOpenZone={onOpenZone} zonasAcesas={zonasAcesas} />
        </div>
      </div>

      <div className="forge-field__phases" style={{ width: `${FIELD.PHASE_W * 100}%` }}>
        <PhaseTrack
          currentStep={currentStep}
          // Só a trilha de quem está na vez acende o degrau atual — ver o
          // comentário de `isActiveTurn` em `PhaseTrack.tsx`.
          isActiveTurn={seat.isActive}
          armedStops={armedStops}
          onToggleStop={onToggleStop}
        />
      </div>

      <div className="forge-field__table" style={{ width: `${FIELD.TABLE_W * 100}%` }}>
        {/* O campo empacota em volta do canto: o comandante é botão, e carta
            debaixo dele não recebia o clique (`play/cantoDoCampo.ts`). */}
        <CantoDoCampo.Provider value={canto}>{children}</CantoDoCampo.Provider>
        <div ref={cantoRef} className={clsx('forge-field__canto', mirror && 'forge-field__canto--espelhado')}>
          <ComandoNaMesa
            comandantes={seat.comandantesNoComando}
            selos={seat.selosDeComando}
            jogador={seat.name}
            onAbrirComando={onOpenZone === undefined ? undefined : () => onOpenZone('command')}
            acesa={zonasAcesas?.has('command') === true}
            espelhado={mirror}
            maldicoes={seat.maldicoes}
            nomeDoAssento={nomeDoAssento}
            marcadores={seat.marcadores}
          />
          <DanoDeComandante danos={seat.commanderDamage} nomeDoAssento={nomeDoAssento} espelhado={mirror} />
        </div>
      </div>
    </div>
  )
})

function nomeDoAssentoPadrao(id: number): string {
  return `Jogador ${id + 1}`
}
