import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import type { CSSProperties, KeyboardEvent, MouseEvent, ReactElement, ReactNode } from 'react'
import {
  Botao,
  FundoAurora,
  PainelVidro,
  Seletor,
  TopoDeTela,
  estiloCascata,
} from '../../design/moderno'
import type { OpcaoSeletor } from '../../design/moderno'
import { usePreferenciasStore, VELOCIDADES } from '../../state/preferenciasStore'
import type { Movimento, Ritmo, Vinheta } from '../../state/preferenciasStore'
import { ENGINES } from '../../types/protocol'
import type { Engine } from '../../types/protocol'
import { rotuloDoMotor } from '../hud/motorDaPartida'
import {
  CATEGORIAS,
  direcaoDaTroca,
  indiceAoTeclar,
  opcoesDaCategoria,
  rotuloQuantidade,
  rotuloVelocidade,
} from './categorias'
import type { CategoriaId, OpcaoId } from './categorias'
import { PreviaAoVivo } from './PreviaAoVivo'
import './config.css'

/**
 * Configurações: imagem, movimento, motor padrão, velocidade de simulação e os
 * decks de exemplo do Duelo.
 *
 * A regra que desenhou esta tela: só entra o ajuste que muda alguma coisa de
 * verdade. Cada linha abaixo tem um destino conhecido — uma custom property da
 * raiz, a chave global do `motion`, a store de partículas, a velocidade com
 * que a mesa abre ou os baralhos que o lobby oferece. Por isso NÃO há controle de som: o projeto não toca som
 * nenhum, e um cursor de volume ligado a nada seria mentira na cara do usuário.
 *
 * A assinatura (`onBack` e nada mais) é o contrato com o `App`: a tela não sabe
 * qual é a tela anterior, e o `App` não sabe o que a tela faz. O estado mora na
 * store, que persiste sozinha e se aplica desde a abertura do aplicativo.
 *
 * Desenho (redesign moderno, `docs/design/redesign-moderno.md`): categorias à
 * esquerda como abas verticais, as opções da categoria aberta no centro e a
 * prévia ao vivo à direita — a única peça que MOSTRA em vez de descrever.
 */

export interface ConfigScreenProps {
  onBack: () => void
}

const VINHETAS: readonly OpcaoSeletor<Vinheta>[] = [
  { valor: 'forte', rotulo: 'Forte' },
  { valor: 'suave', rotulo: 'Suave' },
  { valor: 'nenhuma', rotulo: 'Nenhuma' },
]

const MOVIMENTOS: readonly OpcaoSeletor<Movimento>[] = [
  { valor: 'automatico', rotulo: 'Automático' },
  { valor: 'reduzido', rotulo: 'Reduzido' },
]

const RITMOS: readonly OpcaoSeletor<Ritmo>[] = [
  { valor: 'calmo', rotulo: 'Calmo' },
  { valor: 'padrao', rotulo: 'Padrão' },
  { valor: 'agil', rotulo: 'Ágil' },
]

const LIGA_DESLIGA: readonly OpcaoSeletor<boolean>[] = [
  { valor: true, rotulo: 'Ligadas' },
  { valor: false, rotulo: 'Desligadas' },
]

const LIGADA_DESLIGADA: readonly OpcaoSeletor<boolean>[] = [
  { valor: true, rotulo: 'Ligada' },
  { valor: false, rotulo: 'Desligada' },
]

const SIM_NAO: readonly OpcaoSeletor<boolean>[] = [
  { valor: true, rotulo: 'Sim' },
  { valor: false, rotulo: 'Não' },
]

const VELOCIDADE_OPCOES: readonly OpcaoSeletor<number>[] = VELOCIDADES.map((valor) => ({
  valor,
  rotulo: rotuloVelocidade(valor),
}))

/** Mesmos rótulos do seletor do lobby (`hud/motorDaPartida.ts`). */
const MOTOR_OPCOES: readonly OpcaoSeletor<Engine>[] = ENGINES.map((valor) => ({
  valor,
  rotulo: rotuloDoMotor(valor),
}))

/** Quanto o conteúdo desliza ao trocar de categoria. */
const DESLIZE_TROCA_PX = 8

/** Por quanto tempo "Padrões restaurados" fica na tela. */
const AVISO_RESTAURADO_MS = 2400

const ID_PAINEL = 'config-painel'

interface Troca {
  /** `false` na abertura e quando a troca veio do teclado: aí não anima. */
  animar: boolean
  direcao: -1 | 1
}

export function ConfigScreen({ onBack }: ConfigScreenProps): ReactElement {
  const restaurar = usePreferenciasStore((s) => s.restaurar)
  const telaCheia = useTelaCheia()
  const aviso = useAvisoDeRestauracao()

  const [ativa, setAtiva] = useState<CategoriaId>('imagem')
  const [troca, setTroca] = useState<Troca>({ animar: false, direcao: 1 })
  const categoria = CATEGORIAS.find((c) => c.id === ativa) ?? CATEGORIAS[0]
  const opcoes = opcoesDaCategoria(categoria.id, telaCheia !== null)

  function escolherCategoria(id: CategoriaId, peloTeclado: boolean): void {
    if (id === ativa) return
    const de = CATEGORIAS.findIndex((c) => c.id === ativa)
    const para = CATEGORIAS.findIndex((c) => c.id === id)
    setTroca({ animar: !peloTeclado, direcao: direcaoDaTroca(de, para) < 0 ? -1 : 1 })
    setAtiva(id)
  }

  function restaurarPadroes(): void {
    restaurar()
    aviso.avisar()
  }

  const estiloTroca = {
    '--config-deslize': `${troca.direcao * DESLIZE_TROCA_PX}px`,
  } as CSSProperties

  return (
    <section className="mod-tela config-tela" aria-labelledby="config-titulo">
      <FundoAurora intensidade={0.6} parallax />

      <div className="config-rolagem">
        <div className="config-caixa">
          <TopoDeTela
            className="config-topo mod-entrada"
            titulo="Configurações"
            tituloId="config-titulo"
            subtitulo="Ajustes salvos neste computador. Valem na hora."
            onVoltar={onBack}
            focoVoltar
            direita={
              <>
                <span role="status" className="config-aviso">
                  {aviso.numero > 0 ? (
                    <span
                      key={aviso.numero}
                      className="config-aviso__texto"
                      data-saindo={aviso.saindo ? '' : undefined}
                      aria-hidden={aviso.saindo || undefined}
                    >
                      <IconeConfere />
                      Padrões restaurados
                    </span>
                  ) : null}
                </span>
                <Botao onClick={restaurarPadroes}>Restaurar padrões</Botao>
              </>
            }
          />

          <div className="config-grade">
            <div className="config-lateral mod-entrada" style={estiloCascata(1)}>
              <ListaDeCategorias
                ativa={ativa}
                telaCheiaSuportada={telaCheia !== null}
                onEscolher={escolherCategoria}
              />
              <p className="mod-apoio config-lateral__som">
                Som ainda não existe no MTGPRO: o simulador não toca uma nota sequer. Quando
                existir, o volume entra aqui — até lá, um cursor de volume seria um botão que não
                faz nada.
              </p>
              <p className="mod-apoio config-lateral__creditos">
                Símbolos: Mana e Keyrune, de Andrew Gioia. Símbolos de mana e de coleção são marcas
                da Wizards of the Coast; projeto pessoal, sem vínculo com a Wizards.
              </p>
            </div>

            <PainelVidro
              elemento="section"
              role="tabpanel"
              id={ID_PAINEL}
              aria-labelledby={idDaAba(categoria.id)}
              className="config-painel mod-entrada"
              style={estiloCascata(2)}
            >
              {/* A chave remonta o conteúdo a cada troca: é o que reinicia o deslize. */}
              <div
                key={categoria.id}
                className="config-conteudo"
                data-animar={troca.animar ? '' : undefined}
                style={estiloTroca}
              >
                <h2 className="mod-titulo-secao">{categoria.titulo}</h2>
                <p className="mod-apoio config-conteudo__nota">{categoria.nota}</p>
                <div className="config-linhas">
                  {opcoes.map((id) => (
                    <LinhaDaOpcao key={id} id={id} telaCheia={telaCheia} />
                  ))}
                </div>
              </div>
            </PainelVidro>

            <PreviaAoVivo
              categoria={categoria.id}
              className="mod-entrada"
              style={estiloCascata(3)}
            />
          </div>
        </div>
      </div>
    </section>
  )
}

function idDaAba(id: CategoriaId): string {
  return `config-aba-${id}`
}

// ---------------------------------------------------------------------------
// Categorias
// ---------------------------------------------------------------------------

/**
 * Abas verticais. A fileira inteira é uma parada só do Tab; as setas trocam de
 * categoria (e marcam), Home e End vão às pontas, e o Tab seguinte entra no
 * painel.
 *
 * O realce de vidro com a barra ciano é UM elemento que desliza até a aba
 * marcada — 220 ms quando a troca vem do ponteiro, instantâneo quando vem do
 * teclado (ação de teclado não espera animação). É o mesmo critério do
 * `Seletor` da base.
 */
function ListaDeCategorias({
  ativa,
  telaCheiaSuportada,
  onEscolher,
}: {
  ativa: CategoriaId
  telaCheiaSuportada: boolean
  onEscolher: (id: CategoriaId, peloTeclado: boolean) => void
}): ReactElement {
  const listaRef = useRef<HTMLDivElement | null>(null)
  const realceRef = useRef<HTMLSpanElement | null>(null)
  const abasRef = useRef<(HTMLButtonElement | null)[]>([])
  const medidoRef = useRef(false)
  const peloTecladoRef = useRef(false)
  const medirRef = useRef<(animar: boolean) => void>(() => {})
  const indiceAtivo = Math.max(
    0,
    CATEGORIAS.findIndex((c) => c.id === ativa),
  )

  useLayoutEffect(() => {
    medirRef.current = (animar: boolean): void => {
      const realce = realceRef.current
      const aba = abasRef.current[indiceAtivo]
      if (realce == null || aba == null) return
      // Atributo e posição no MESMO quadro: a transição usa o estilo de
      // depois da troca, então a presença de `data-animar` decide.
      if (animar) realce.setAttribute('data-animar', '')
      else realce.removeAttribute('data-animar')
      realce.style.width = `${aba.offsetWidth}px`
      realce.style.height = `${aba.offsetHeight}px`
      realce.style.transform = `translate3d(${aba.offsetLeft}px, ${aba.offsetTop}px, 0)`
      realce.setAttribute('data-medido', '')
      medidoRef.current = true
    }
    // A primeira medida e a que vem do teclado são instantâneas.
    medirRef.current(medidoRef.current && !peloTecladoRef.current)
  }, [indiceAtivo])

  // Fonte que termina de carregar ou janela que muda de largura: remede sem
  // animar. Só quando o tamanho MUDA — o primeiro disparo do observador apagaria
  // a transição de uma troca recém-medida.
  useEffect(() => {
    const lista = listaRef.current
    if (lista === null) return
    let anterior: { largura: number; altura: number } | null = null
    const observador = new ResizeObserver(([entrada]) => {
      if (entrada === undefined) return
      const { width: largura, height: altura } = entrada.contentRect
      if (anterior !== null && (anterior.largura !== largura || anterior.altura !== altura)) {
        medirRef.current(false)
      }
      anterior = { largura, altura }
    })
    observador.observe(lista)
    return () => observador.disconnect()
  }, [])

  function aoClicar(id: CategoriaId, evento: MouseEvent<HTMLButtonElement>): void {
    // `detail === 0`: clique sintetizado por Enter/Espaço, não pelo ponteiro.
    peloTecladoRef.current = evento.detail === 0
    onEscolher(id, peloTecladoRef.current)
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>): void {
    const focada = abasRef.current.findIndex((aba) => aba === document.activeElement)
    const destino = indiceAoTeclar(focada >= 0 ? focada : indiceAtivo, evento.key, CATEGORIAS.length)
    if (destino === null) return
    const alvo = CATEGORIAS[destino]
    if (alvo === undefined) return
    evento.preventDefault()
    peloTecladoRef.current = true
    abasRef.current[destino]?.focus()
    onEscolher(alvo.id, true)
  }

  return (
    <div
      ref={listaRef}
      role="tablist"
      aria-label="Categorias"
      aria-orientation="vertical"
      className="config-categorias"
      onKeyDown={aoTeclar}
    >
      <span ref={realceRef} className="config-categorias__realce" aria-hidden="true" />
      {CATEGORIAS.map((c, i) => {
        const marcada = c.id === ativa
        return (
          <button
            key={c.id}
            ref={(no) => {
              abasRef.current[i] = no
            }}
            type="button"
            role="tab"
            id={idDaAba(c.id)}
            aria-selected={marcada}
            aria-controls={ID_PAINEL}
            tabIndex={marcada ? 0 : -1}
            className="config-aba mod-pressionavel"
            onClick={(evento) => aoClicar(c.id, evento)}
          >
            <span className="config-aba__titulo">{c.titulo}</span>
            <span className="config-aba__contagem">
              {rotuloQuantidade(opcoesDaCategoria(c.id, telaCheiaSuportada).length)}
            </span>
          </button>
        )
      })}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Opções
// ---------------------------------------------------------------------------

/**
 * Uma linha por opção. Os textos, os valores e os destinos na store são os
 * mesmos de antes do redesign — só o desenho mudou.
 */
function LinhaDaOpcao({
  id,
  telaCheia,
}: {
  id: OpcaoId
  telaCheia: TelaCheia | null
}): ReactElement | null {
  const prefs = usePreferenciasStore()
  const reduzido = prefs.movimento === 'reduzido'
  // A nota da linha descreve o seletor dela: o leitor de tela lê o efeito
  // da opção junto com o nome, e não só quem passar o olho pela linha.
  const notaId = useId()

  switch (id) {
    case 'particulas':
      return (
        <Linha
          notaId={notaId}
          titulo="Partículas e brasas"
          nota="Brasas que sobem no fundo do menu e das outras telas. A mesa não tem partículas. É o efeito mais caro fora da partida."
        >
          <Seletor
            aria-describedby={notaId}
            rotulo="Partículas e brasas"
            opcoes={LIGA_DESLIGA}
            valor={prefs.particulas}
            onEscolher={(valor) => prefs.definir('particulas', valor)}
          />
        </Linha>
      )

    case 'texturas':
      return (
        <Linha
          notaId={notaId}
          titulo="Textura dos materiais"
          nota="O relevo das superfícies. Desligada, tudo fica liso e repinta mais barato."
        >
          <Seletor
            aria-describedby={notaId}
            rotulo="Textura dos materiais"
            opcoes={LIGADA_DESLIGADA}
            valor={prefs.texturas}
            onEscolher={(valor) => prefs.definir('texturas', valor)}
          />
        </Linha>
      )

    case 'vinheta':
      return (
        <Linha
          notaId={notaId}
          titulo="Vinheta da cena"
          nota="O escurecimento nos cantos. Menos vinheta clareia as cartas das bordas."
        >
          <Seletor
            aria-describedby={notaId}
            rotulo="Vinheta da cena"
            opcoes={VINHETAS}
            valor={prefs.vinheta}
            onEscolher={(valor) => prefs.definir('vinheta', valor)}
          />
        </Linha>
      )

    case 'telaCheia':
      if (telaCheia === null) return null
      return (
        <Linha
          notaId={notaId}
          titulo="Tela cheia"
          nota="Não fica guardada: o navegador só entra em tela cheia a pedido, no clique."
        >
          <Seletor
            aria-describedby={notaId}
            rotulo="Tela cheia"
            opcoes={LIGADA_DESLIGADA}
            valor={telaCheia.ativa}
            onEscolher={telaCheia.definir}
          />
        </Linha>
      )

    case 'movimento':
      return (
        <Linha
          notaId={notaId}
          titulo="Movimento"
          nota="Reduzido corta animação e transição em toda a interface, e soma ao que o sistema já pedir. Não devolve movimento a quem pediu redução no sistema."
        >
          <Seletor
            aria-describedby={notaId}
            rotulo="Movimento"
            opcoes={MOVIMENTOS}
            valor={prefs.movimento}
            onEscolher={(valor) => prefs.definir('movimento', valor)}
          />
        </Linha>
      )

    case 'ritmo':
      return (
        <Linha
          notaId={notaId}
          titulo="Ritmo da interface"
          nota={
            reduzido
              ? 'Sem efeito enquanto o movimento estiver reduzido.'
              : 'Multiplica todas as durações da interface: calmo alonga, ágil encurta.'
          }
        >
          <Seletor
            aria-describedby={notaId}
            rotulo="Ritmo da interface"
            opcoes={RITMOS}
            valor={prefs.ritmo}
            desabilitado={reduzido}
            onEscolher={(valor) => prefs.definir('ritmo', valor)}
          />
        </Linha>
      )

    case 'motor':
      return (
        <Linha
          notaId={notaId}
          titulo="Motor padrão"
          nota="Forge é o motor do Forge: todas as cartas dele, em duelo e em Commander de até 4. MTGPRO é o nosso motor, com os três níveis de bot. A tela da partida lembra o motor da última mesa; trocar aqui vale para a próxima."
        >
          <Seletor
            aria-describedby={notaId}
            rotulo="Motor padrão"
            opcoes={MOTOR_OPCOES}
            valor={prefs.motorPadrao}
            onEscolher={(valor) => prefs.definir('motorPadrao', valor)}
          />
        </Linha>
      )

    case 'velocidade':
      return (
        <Linha
          notaId={notaId}
          titulo="Velocidade inicial"
          nota="A tela da partida lembra a velocidade da última mesa; trocar aqui vale para a próxima. Durante a partida o botão de velocidade do dock troca na hora."
        >
          <Seletor
            aria-describedby={notaId}
            rotulo="Velocidade inicial"
            opcoes={VELOCIDADE_OPCOES}
            valor={prefs.velocidade}
            onEscolher={(valor) => prefs.definir('velocidade', valor)}
          />
        </Linha>
      )

    case 'decksDeExemplo':
      return (
        <Linha
          notaId={notaId}
          titulo="Mostrar decks de exemplo"
          nota="Os baralhos que vêm com o motor, como Conclave of Emmara e Storm of Adeliz. Ocultos, a tela da partida mostra só os seus, do Editor de Deck."
        >
          <Seletor
            aria-describedby={notaId}
            rotulo="Mostrar decks de exemplo"
            opcoes={SIM_NAO}
            valor={prefs.mostrarDecksDeExemplo}
            onEscolher={(valor) => prefs.definir('mostrarDecksDeExemplo', valor)}
          />
        </Linha>
      )
  }
}

function Linha({
  notaId,
  titulo,
  nota,
  children,
}: {
  /** Id da nota, o mesmo que o seletor da linha usa em `aria-describedby`. */
  notaId: string
  titulo: string
  nota: string
  children: ReactNode
}): ReactElement {
  return (
    <div className="config-linha">
      <div className="config-linha__textos">
        <p className="mod-item config-linha__titulo">{titulo}</p>
        <p id={notaId} className="mod-apoio config-linha__nota">
          {nota}
        </p>
      </div>
      <div className="config-linha__controle">{children}</div>
    </div>
  )
}

// ---------------------------------------------------------------------------
// Aviso de "Padrões restaurados"
// ---------------------------------------------------------------------------

/**
 * "Restaurar padrões" pode mudar opções de uma categoria que nem está aberta,
 * e aí o clique não mostraria nada. O aviso confirma que ele fez efeito.
 *
 * `numero` cresce a cada clique e é a chave do texto: um nó novo na região
 * `status` é o que faz o leitor de tela anunciar de novo no segundo clique.
 * Depois de `AVISO_RESTAURADO_MS` o texto apaga (sai de vista e do leitor).
 */
function useAvisoDeRestauracao(): { numero: number; saindo: boolean; avisar: () => void } {
  const [numero, setNumero] = useState(0)
  const [saindo, setSaindo] = useState(false)

  useEffect(() => {
    if (numero === 0) return
    const relogio = window.setTimeout(() => setSaindo(true), AVISO_RESTAURADO_MS)
    return () => window.clearTimeout(relogio)
  }, [numero])

  const avisar = useCallback(() => {
    setNumero((n) => n + 1)
    setSaindo(false)
  }, [])

  return { numero, saindo, avisar }
}

function IconeConfere(): ReactElement {
  return (
    <svg className="config-aviso__icone" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        d="M3.5 8.5 6.5 11.5 12.5 4.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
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
