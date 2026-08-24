import { clsx } from 'clsx'
import { useCallback, useEffect, useState } from 'react'
import type { ReactElement, ReactNode } from 'react'
import { VoltarAoMenu } from '../nav/VoltarAoMenu'
import { Panel } from '../ui/Panel'
import { usePreferenciasStore, VELOCIDADES } from '../../state/preferenciasStore'
import type { Movimento, Ritmo, Vinheta } from '../../state/preferenciasStore'
import './config.css'

/**
 * Configurações: imagem, movimento e velocidade de simulação.
 *
 * A regra que desenhou esta tela: só entra o ajuste que muda alguma coisa de
 * verdade. Cada linha abaixo tem um destino conhecido — uma custom property da
 * raiz, a chave global do `motion`, a store de partículas ou a velocidade com
 * que a mesa abre. Por isso NÃO há controle de som: o projeto não toca som
 * nenhum, e um cursor de volume ligado a nada seria mentira na cara do usuário.
 *
 * A assinatura (`onBack` e nada mais) é o contrato com o `App`: a tela não sabe
 * qual é a tela anterior, e o `App` não sabe o que a tela faz. O estado mora na
 * store, que persiste sozinha e se aplica desde a abertura do aplicativo.
 *
 * O desenho é de duas colunas a partir de 1280px porque uma coluna estreita num
 * monitor largo custa duas vezes: joga metade da tela fora E empurra a lista
 * para baixo da dobra, obrigando a rolar para achar um ajuste que caberia
 * inteiro na primeira tela. A AMOSTRA fica em cima e atravessa as duas colunas
 * — ela é a única peça aqui que mostra em vez de descrever, e a vinheta que ela
 * pré-visualiza é um gradiente radial da caixa inteira: caixa maior, vinheta
 * mais fiel ao que a mesa vai fazer.
 */

export interface ConfigScreenProps {
  onBack: () => void
}

interface Opcao<T> {
  valor: T
  rotulo: string
}

const VINHETAS: readonly Opcao<Vinheta>[] = [
  { valor: 'forte', rotulo: 'Forte' },
  { valor: 'suave', rotulo: 'Suave' },
  { valor: 'nenhuma', rotulo: 'Nenhuma' },
]

const MOVIMENTOS: readonly Opcao<Movimento>[] = [
  { valor: 'automatico', rotulo: 'Automático' },
  { valor: 'reduzido', rotulo: 'Reduzido' },
]

const RITMOS: readonly Opcao<Ritmo>[] = [
  { valor: 'calmo', rotulo: 'Calmo' },
  { valor: 'padrao', rotulo: 'Padrão' },
  { valor: 'agil', rotulo: 'Ágil' },
]

const LIGA_DESLIGA: readonly Opcao<boolean>[] = [
  { valor: true, rotulo: 'Ligadas' },
  { valor: false, rotulo: 'Desligadas' },
]

const LIGADA_DESLIGADA: readonly Opcao<boolean>[] = [
  { valor: true, rotulo: 'Ligada' },
  { valor: false, rotulo: 'Desligada' },
]

const VELOCIDADE_OPCOES: readonly Opcao<number>[] = VELOCIDADES.map((valor) => ({
  valor,
  rotulo: `${valor}×`,
}))

/** Cabeçalho e conteúdo compartilham a mesma caixa; um só valor os alinha. */
const CAIXA = 'mx-auto w-full max-w-[1464px]'

export function ConfigScreen({ onBack }: ConfigScreenProps): ReactElement {
  const prefs = usePreferenciasStore()
  const telaCheia = useTelaCheia()
  const reduzido = prefs.movimento === 'reduzido'

  return (
    <section
      className="fixed inset-0 z-[100] overflow-y-auto bg-surface-void px-8 py-6"
      aria-label="Configurações"
    >
      <header className={clsx(CAIXA, 'flex flex-wrap items-center gap-6')}>
        <VoltarAoMenu onBack={onBack} foco />
        <h1 className="caps text-[20px] tracking-wide-caps text-ink-strong">Configurações</h1>
        <button
          type="button"
          onClick={prefs.restaurar}
          className={clsx(
            'caps ml-auto cursor-pointer rounded-md border border-edge-hair px-3.5 py-2',
            'text-hud text-ink-muted',
            'transition-colors duration-[var(--duration-micro)] ease-standard',
            'hover:border-edge hover:text-ink-strong',
          )}
        >
          Restaurar padrões
        </button>
      </header>

      <div
        className={clsx(
          CAIXA,
          'mt-6 grid grid-cols-1 gap-6 pb-10',
          'xl:grid-cols-[minmax(0,880px)_minmax(0,1fr)]',
        )}
      >
        <div className="flex flex-col gap-5">
          <Grupo titulo="Imagem" nota="Custo de placa de vídeo e leitura da mesa.">
            <Linha
              titulo="Partículas e brasas"
              nota="Brasas do menu e faíscas de dano, cura e morte na mesa. É o efeito mais caro da tela."
            >
              <Segmentado
                rotulo="Partículas"
                opcoes={LIGA_DESLIGA}
                valor={prefs.particulas}
                onEscolher={(valor) => prefs.definir('particulas', valor)}
              />
            </Linha>

            <Linha
              titulo="Textura dos materiais"
              nota="O relevo do feltro, do metal escovado e da pedra. Desligada, as superfícies ficam lisas e repintam mais barato."
            >
              <Segmentado
                rotulo="Textura dos materiais"
                opcoes={LIGADA_DESLIGADA}
                valor={prefs.texturas}
                onEscolher={(valor) => prefs.definir('texturas', valor)}
              />
            </Linha>

            <Linha
              titulo="Vinheta da cena"
              nota="O escurecimento nos cantos. Menos vinheta clareia as cartas das bordas."
            >
              <Segmentado
                rotulo="Vinheta da cena"
                opcoes={VINHETAS}
                valor={prefs.vinheta}
                onEscolher={(valor) => prefs.definir('vinheta', valor)}
              />
            </Linha>

            {telaCheia !== null ? (
              <Linha
                titulo="Tela cheia"
                nota="Não fica guardada: o navegador só entra em tela cheia a pedido direto, no clique."
              >
                <Segmentado
                  rotulo="Tela cheia"
                  opcoes={LIGADA_DESLIGADA}
                  valor={telaCheia.ativa}
                  onEscolher={telaCheia.definir}
                />
              </Linha>
            ) : null}
          </Grupo>

          <Grupo titulo="Movimento" nota="Vale para a tela inteira, inclusive fora daqui.">
            <Linha
              titulo="Movimento"
              nota="Reduzido corta animação e transição em toda a interface, e soma ao que o sistema já pedir. Não devolve movimento a quem pediu redução no sistema."
            >
              <Segmentado
                rotulo="Movimento"
                opcoes={MOVIMENTOS}
                valor={prefs.movimento}
                onEscolher={(valor) => prefs.definir('movimento', valor)}
              />
            </Linha>

            <Linha
              titulo="Ritmo da interface"
              nota={
                reduzido
                  ? 'Sem efeito enquanto o movimento estiver reduzido.'
                  : 'Multiplica todas as durações da interface: calmo alonga, ágil encurta.'
              }
            >
              <Segmentado
                rotulo="Ritmo da interface"
                opcoes={RITMOS}
                valor={prefs.ritmo}
                desabilitado={reduzido}
                onEscolher={(valor) => prefs.definir('ritmo', valor)}
              />
            </Linha>
          </Grupo>

          <Grupo titulo="Simulação" nota="Com que ritmo o motor entrega a partida.">
            <Linha
              titulo="Velocidade inicial"
              nota="Valor com que a mesa abre. Durante a partida a barra de reprodução continua mandando — Espaço pausa, 1 a 4 trocam a velocidade."
            >
              <Segmentado
                rotulo="Velocidade inicial"
                opcoes={VELOCIDADE_OPCOES}
                valor={prefs.velocidade}
                onEscolher={(valor) => prefs.definir('velocidade', valor)}
              />
            </Linha>
          </Grupo>

          <p className="px-1 text-[12px] leading-5 text-ink-muted">
            Som ainda não existe no MTGPRO: o simulador não toca uma nota sequer. Quando existir, o
            volume entra aqui — até lá, um cursor de volume seria um botão que não faz nada.
          </p>
        </div>

        <Amostra />
      </div>
    </section>
  )
}

// ---------------------------------------------------------------------------
// Amostra
// ---------------------------------------------------------------------------

/**
 * A tela cobre o `body`, então a vinheta de verdade fica embaixo dela e mudá-la
 * não se veria daqui. Esta amostra repete feltro, metal e vinheta com as mesmas
 * variáveis, e a ficha desliza no ponteiro — assim textura, vinheta, ritmo e
 * movimento mostram o efeito na hora, sem exigir uma volta ao menu.
 *
 * Ocupa a coluna inteira à direita (`h-full`) porque a vinheta é um gradiente
 * radial da caixa: numa tira baixa só aparece o miolo transparente, e o ajuste
 * que ela existe para mostrar não aparece. Caixa alta, canto escuro visível.
 */
function Amostra(): ReactElement {
  return (
    <div className="config-amostra table-felt flex h-[220px] flex-col items-center justify-center gap-6 rounded-xl px-10 xl:h-full">
      <p className="caps text-hud text-ink">Amostra</p>
      <div className="config-amostra__ficha metal-plate flex w-fit items-center gap-3 rounded-lg px-4 py-3">
        <span className="size-2.5 rounded-full bg-accent accent-glow" aria-hidden="true" />
        <span className="caps text-hud text-ink">Ficha</span>
      </div>
      <span className="config-amostra__vinheta" aria-hidden="true" />
    </div>
  )
}

// ---------------------------------------------------------------------------
// Peças da lista
// ---------------------------------------------------------------------------

function Grupo({
  titulo,
  nota,
  children,
}: {
  titulo: string
  nota: string
  children: ReactNode
}): ReactElement {
  return (
    // `pt-7` não é respiro: é o que põe o cabeçalho ABAIXO da faixa de realce da
    // chapa (28px em `.metal-plate`), onde o fundo já é constante e escuro.
    <Panel material="metal" className="px-6 pt-7 pb-4">
      <div className="flex flex-wrap items-baseline gap-x-4 gap-y-1">
        <h2 className="caps text-[13px] tracking-wide-caps text-ink-strong">{titulo}</h2>
        <p className="text-[12px] text-ink-muted">{nota}</p>
      </div>
      <div className="mt-1 divide-y divide-edge-hair">{children}</div>
    </Panel>
  )
}

function Linha({
  titulo,
  nota,
  children,
}: {
  titulo: string
  nota: string
  children: ReactNode
}): ReactElement {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-8 gap-y-2.5 py-3.5">
      <div className="min-w-[240px] flex-1">
        <p className="text-[13.5px] text-ink-strong">{titulo}</p>
        <p className="mt-1 max-w-[56ch] text-[12px] leading-[1.45] text-ink-muted">{nota}</p>
      </div>
      {children}
    </div>
  )
}

function Segmentado<T extends string | number | boolean>({
  rotulo,
  opcoes,
  valor,
  desabilitado = false,
  onEscolher,
}: {
  rotulo: string
  opcoes: readonly Opcao<T>[]
  valor: T
  desabilitado?: boolean
  onEscolher: (valor: T) => void
}): ReactElement {
  return (
    <div
      role="radiogroup"
      aria-label={rotulo}
      className={clsx(
        'metal-well flex shrink-0 gap-1 rounded-md p-1',
        'transition-opacity duration-[var(--duration-micro)] ease-standard',
        desabilitado && 'pointer-events-none opacity-40',
      )}
    >
      {opcoes.map((opcao) => (
        <button
          key={String(opcao.valor)}
          type="button"
          role="radio"
          aria-checked={opcao.valor === valor}
          disabled={desabilitado}
          onClick={() => onEscolher(opcao.valor)}
          className={clsx(
            'min-w-[76px] cursor-pointer rounded-sm px-3 py-1.5 text-[12.5px] font-semibold',
            'transition-[background-color,color] duration-[var(--duration-micro)] ease-standard',
            opcao.valor === valor
              ? 'bg-accent text-ink-inverse'
              : 'text-ink-muted hover:bg-white/8 hover:text-ink-strong',
          )}
        >
          {opcao.rotulo}
        </button>
      ))}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Tela cheia
// ---------------------------------------------------------------------------

interface TelaCheia {
  ativa: boolean
  definir: (ativa: boolean) => void
}

/**
 * `null` quando o navegador não permite tela cheia — aí a linha inteira nem
 * aparece, em vez de aparecer e falhar no clique.
 *
 * O estado verdadeiro é `document.fullscreenElement`, não o nosso: quem sai com
 * F11 ou Esc sai por fora do aplicativo, e só o evento conta a verdade.
 */
function useTelaCheia(): TelaCheia | null {
  const [ativa, setAtiva] = useState(() => document.fullscreenElement !== null)
  const suportada = document.fullscreenEnabled

  useEffect(() => {
    if (!suportada) return
    function onChange(): void {
      setAtiva(document.fullscreenElement !== null)
    }
    document.addEventListener('fullscreenchange', onChange)
    return () => document.removeEventListener('fullscreenchange', onChange)
  }, [suportada])

  const definir = useCallback((querAtiva: boolean) => {
    const pedido = querAtiva
      ? document.documentElement.requestFullscreen()
      : document.exitFullscreen()
    // Recusa do navegador (gesto perdido, política de permissão) não é erro
    // desta tela: o evento acima mantém o botão contando a verdade.
    void pedido.catch(() => undefined)
  }, [])

  if (!suportada) return null
  return { ativa, definir }
}
