import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { fetchFormats } from '../../net/api'
import type { CardSummary, FormatInfo } from '../../net/api'
import { VoltarAoMenu } from '../nav/VoltarAoMenu'
import { BaralhosSalvos } from './BaralhosSalvos'
import { BuscaDeCartas } from './BuscaDeCartas'
import { ListaDoDeck } from './ListaDoDeck'
import { PainelDeAnalise } from './PainelDeAnalise'
import { PreviaDaCarta, deCatalogo, deResumo } from './PreviaDaCarta'
import { TextoDoDeck } from './TextoDoDeck'
import type { RelatorioDeImportacao } from './TextoDoDeck'
import { TrocaDeArte } from './TrocaDeArte'
import { buscarCartasPorNome, buscarUmaCarta, cartaDoResumo } from './deckApi'
import type { Baralho, CartaCatalogo, EntradaDeck, Zona } from './deckModel'
import {
  adicionar,
  atualizarCarta,
  baralhoVazio,
  chaveDaCarta,
  copiasNoBaralho,
  escolherImpressao,
  mover,
  remover,
  renomear,
  trocarFormato,
} from './deckModel'
import { salvarBaralho } from './deckStorage'
import type { LinhaDeDeck } from './deckText'
import { regrasDoFormato, validarBaralho } from './deckValidation'
import './editor.css'

/**
 * Formatos usados enquanto `GET /api/formats` não responde (ou nunca responde,
 * com o servidor fora do ar). Espelham `Format::ALL` de `mtg-format`; o
 * servidor sobrescreve assim que chega, e `deckCount` fica em zero porque essa
 * conta é dele, não nossa.
 */
const FORMATOS_EMBUTIDOS: readonly FormatInfo[] = [
  { slug: 'standard', name: 'Standard', minDeckSize: 60, exactDeckSize: null, maxCopies: 4, requiresCommander: false, minPlayers: 2, maxPlayers: 2, deckCount: 0 },
  { slug: 'modern', name: 'Modern', minDeckSize: 60, exactDeckSize: null, maxCopies: 4, requiresCommander: false, minPlayers: 2, maxPlayers: 2, deckCount: 0 },
  { slug: 'pauper', name: 'Pauper', minDeckSize: 60, exactDeckSize: null, maxCopies: 4, requiresCommander: false, minPlayers: 2, maxPlayers: 2, deckCount: 0 },
  { slug: 'commander', name: 'Commander', minDeckSize: 100, exactDeckSize: 100, maxCopies: 1, requiresCommander: true, minPlayers: 2, maxPlayers: 4, deckCount: 0 },
  { slug: 'casual', name: 'Casual', minDeckSize: 40, exactDeckSize: null, maxCopies: null, requiresCommander: false, minPlayers: 2, maxPlayers: 2, deckCount: 0 },
]

const FORMATO_PADRAO = 'modern'

type Sobreposicao =
  | { tipo: 'nenhuma' }
  | { tipo: 'texto' }
  | { tipo: 'salvos' }
  | { tipo: 'arte'; zona: Zona; entrada: EntradaDeck }

export interface EditorScreenProps {
  onBack: () => void
}

/**
 * Editor de Deck: montagem de baralho e navegação da coleção.
 *
 * Todo o estado da tela mora aqui — o `App` só sabe devolver ao menu. Buscar,
 * montar e conferir acontecem lado a lado, em três colunas que rolam sozinhas,
 * porque montar deck é um ciclo curto: acha, adiciona, olha a curva, corrige.
 */
export function EditorScreen({ onBack }: EditorScreenProps): ReactElement {
  const [formatos, setFormatos] = useState<readonly FormatInfo[]>(FORMATOS_EMBUTIDOS)
  const [baralho, setBaralho] = useState<Baralho>(() => baralhoVazio(FORMATO_PADRAO))
  const [sobreposicao, setSobreposicao] = useState<Sobreposicao>({ tipo: 'nenhuma' })
  const [aviso, setAviso] = useState<string | null>(null)
  const [salvo, setSalvo] = useState(true)
  /** Carta sob o cursor na busca, desenhada grande na coluna da direita. */
  const [previa, setPrevia] = useState<CardSummary | null>(null)
  /** Carta sob o cursor na LISTA DO BARALHO — a outra fonte da mesma prévia. */
  const [previaDoDeck, setPreviaDoDeck] = useState<CartaCatalogo | null>(null)

  /**
   * Cartas já resolvidas com `legalities` e `color_identity`. Sem o cache, cada
   * cópia adicionada repetiria a mesma consulta ao servidor.
   */
  const cacheDeCartas = useRef(new Map<string, CartaCatalogo>())

  useEffect(() => {
    const controle = new AbortController()
    fetchFormats(controle.signal)
      .then((lista) => {
        if (lista.length > 0) setFormatos(lista)
      })
      .catch(() => {
        // Fica com os formatos embutidos; a tela continua utilizável.
      })
    return () => controle.abort()
  }, [])

  const formatoAtual = useMemo(() => {
    const escolhido = formatos.find((f) => f.slug === baralho.formato)
    if (escolhido !== undefined) return escolhido
    // Formato salvo que o servidor não conhece mais: cair no padrão é melhor
    // que validar contra regra nenhuma e chamar tudo de legal.
    return FORMATOS_EMBUTIDOS.find((f) => f.slug === FORMATO_PADRAO) ?? FORMATOS_EMBUTIDOS[0]
  }, [formatos, baralho.formato])
  const regras = useMemo(() => regrasDoFormato(formatoAtual), [formatoAtual])
  const violacoes = useMemo(() => validarBaralho(baralho, regras), [baralho, regras])
  const chavesComProblema = useMemo(
    () => new Set(violacoes.map((v) => v.chave).filter((c): c is string => c !== null)),
    [violacoes],
  )

  const alterar = useCallback((mudar: (atual: Baralho) => Baralho) => {
    setBaralho(mudar)
    setSalvo(false)
  }, [])

  /**
   * Completa a carta com o que só `POST /api/cards/lookup` traz. Roda depois de
   * a carta já estar no deck: esperar a rede antes de mostrar a adição faria um
   * clique que não responde, e o que falta (legalidade, identidade) só muda o
   * aviso, nunca a contagem.
   */
  const completarCarta = useCallback(async (nome: string, chave: string): Promise<void> => {
    if (cacheDeCartas.current.has(chave)) return
    try {
      const completa = await buscarUmaCarta(nome)
      if (completa === null) return
      cacheDeCartas.current.set(completa.chave, completa)
      setBaralho((atual) => atualizarCarta(atual, completa))
    } catch {
      // Sem o complemento a carta continua no deck com o que a busca sabia; a
      // validação de legalidade é que fica em silêncio até a próxima tentativa.
    }
  }, [])

  const adicionarDaBusca = useCallback(
    (resumo: CardSummary, zona: Zona) => {
      const chave = chaveDaCarta(resumo.oracleId, resumo.name)
      const conhecida = cacheDeCartas.current.get(chave)
      const carta = conhecida ?? cartaDoResumo(resumo)
      alterar((atual) => adicionar(atual, zona, carta))
      if (conhecida === undefined) void completarCarta(resumo.name, chave)
    },
    [alterar, completarCarta],
  )

  const adicionarCopia = useCallback(
    (zona: Zona, chave: string) => {
      alterar((atual) => {
        const entrada = [...atual.principal, ...atual.reserva].find((e) => e.carta.chave === chave)
        return entrada === undefined ? atual : adicionar(atual, zona, entrada.carta)
      })
    },
    [alterar],
  )

  const importar = useCallback(
    async (linhas: readonly LinhaDeDeck[]): Promise<RelatorioDeImportacao> => {
      if (linhas.length === 0) return { ausentes: [], erros: [], adicionadas: 0 }

      const nomes = [...new Set(linhas.map((l) => l.nome))]
      const { cartas, ausentes } = await buscarCartasPorNome(nomes)
      const porNome = new Map<string, CartaCatalogo>()
      for (const carta of cartas) {
        porNome.set(carta.nome.toLowerCase(), carta)
        cacheDeCartas.current.set(carta.chave, carta)
      }

      const reconhecidas = linhas.filter((l) => porNome.has(l.nome.toLowerCase()))
      // A conta sai FORA do atualizador de estado: em modo estrito o React roda
      // o atualizador duas vezes, e um contador incrementado lá dentro relataria
      // o dobro das cartas que entraram.
      const adicionadas = reconhecidas.reduce((total, l) => total + l.quantidade, 0)

      alterar((atual) =>
        reconhecidas.reduce((proximo, linha) => {
          const carta = porNome.get(linha.nome.toLowerCase())
          return carta === undefined
            ? proximo
            : adicionar(proximo, linha.zona, carta, linha.quantidade)
        }, atual),
      )
      return { ausentes, erros: [], adicionadas }
    },
    [alterar],
  )

  function salvar(): void {
    const resultado = salvarBaralho(baralho)
    setSalvo(resultado.ok)
    setAviso(resultado.ok ? `"${baralho.nome}" salvo neste navegador.` : resultado.erro)
  }

  function abrir(escolhido: Baralho): void {
    for (const entrada of [...escolhido.principal, ...escolhido.reserva]) {
      cacheDeCartas.current.set(entrada.carta.chave, entrada.carta)
    }
    setBaralho(escolhido)
    setSalvo(true)
    setSobreposicao({ tipo: 'nenhuma' })
    setAviso(null)
  }

  const semSobreposicao = sobreposicao.tipo === 'nenhuma'

  return (
    <section
      className="editor-tela fixed inset-0 z-[100] bg-surface-void"
      aria-label="Editor de Deck"
    >
      <header className="flex flex-wrap items-center gap-x-4 gap-y-3 border-b border-edge-hair px-6 py-3">
        <VoltarAoMenu onBack={onBack} foco atalhoEsc={semSobreposicao} />
        <h1 className="caps text-[16px] tracking-wide-caps text-ink-strong">Editor de Deck</h1>

        <label className="sr-only" htmlFor="editor-nome-do-deck">
          Nome do baralho
        </label>
        <input
          id="editor-nome-do-deck"
          type="text"
          value={baralho.nome}
          onChange={(evento) => alterar((atual) => renomear(atual, evento.target.value))}
          className="metal-well min-w-[220px] rounded-md px-3 py-2 text-[13px] text-ink-strong outline-none focus:ring-1 focus:ring-accent/60"
        />

        <label className="sr-only" htmlFor="editor-formato">
          Formato
        </label>
        <select
          id="editor-formato"
          value={baralho.formato}
          onChange={(evento) => alterar((atual) => trocarFormato(atual, evento.target.value))}
          className="metal-well cursor-pointer rounded-md px-3 py-2 text-[13px] text-ink-strong outline-none focus:ring-1 focus:ring-accent/60"
        >
          {formatos.map((formato) => (
            <option key={formato.slug} value={formato.slug}>
              {formato.name}
            </option>
          ))}
        </select>

        <div className="ml-auto flex flex-wrap items-center gap-2">
          {aviso !== null ? (
            <span className="text-[11.5px] text-ink-muted" role="status">
              {aviso}
            </span>
          ) : salvo ? null : (
            <span className="text-[11.5px] text-warning">alterações não salvas</span>
          )}
          <button
            type="button"
            onClick={() => setSobreposicao({ tipo: 'salvos' })}
            className="editor-acao editor-acao-secundaria"
          >
            Meus baralhos
          </button>
          <button
            type="button"
            onClick={() => setSobreposicao({ tipo: 'texto' })}
            className="editor-acao editor-acao-secundaria"
          >
            Texto
          </button>
          <button
            type="button"
            onClick={() => {
              setBaralho(baralhoVazio(baralho.formato))
              setSalvo(true)
              setAviso(null)
            }}
            className="editor-acao editor-acao-secundaria"
          >
            Novo
          </button>
          {/* Última na fila e única colorida: a ação primária fica onde o olho
              termina de varrer a barra, e não disputa com as três de apoio. */}
          <button type="button" onClick={salvar} className="editor-acao editor-acao-primaria">
            Salvar
          </button>
        </div>
      </header>

      <div className="editor-corpo">
        <BuscaDeCartas
          copiasDe={(chave) => copiasNoBaralho(baralho, chave)}
          onAdicionar={adicionarDaBusca}
          onRemoverDoDeck={(zona, chave) => alterar((atual) => remover(atual, zona, chave))}
          permiteComandante={regras.exigeComandante}
          onPreview={setPrevia}
        />
        <ListaDoDeck
          onPreview={setPreviaDoDeck}
          onSoltarCarta={adicionarDaBusca}
          baralho={baralho}
          chavesComProblema={chavesComProblema}
          exigeComandante={regras.exigeComandante}
          onAdicionar={adicionarCopia}
          onRemover={(zona, chave) => alterar((atual) => remover(atual, zona, chave))}
          onMover={(de, para, chave) => alterar((atual) => mover(atual, de, para, chave))}
          onEscolherArte={(zona, entrada) => setSobreposicao({ tipo: 'arte', zona, entrada })}
        />
        <div className="editor-coluna-direita">
          {/* A busca e o baralho alimentam o MESMO slot. O do baralho vence
              quando os dois estão preenchidos: se o cursor está sobre o
              baralho, é dele que o jogador quer saber agora. */}
          <PreviaDaCarta
            carta={
              previaDoDeck !== null
                ? deCatalogo(previaDoDeck)
                : previa !== null
                  ? deResumo(previa)
                  : null
            }
          />
          <PainelDeAnalise baralho={baralho} regras={regras} violacoes={violacoes} />
        </div>
      </div>

      {sobreposicao.tipo === 'texto' ? (
        <TextoDoDeck
          baralho={baralho}
          onImportar={importar}
          onFechar={() => setSobreposicao({ tipo: 'nenhuma' })}
        />
      ) : null}

      {sobreposicao.tipo === 'salvos' ? (
        <BaralhosSalvos
          idAtual={baralho.id}
          onAbrir={abrir}
          onFechar={() => setSobreposicao({ tipo: 'nenhuma' })}
        />
      ) : null}

      {sobreposicao.tipo === 'arte' ? (
        <TrocaDeArte
          entrada={sobreposicao.entrada}
          onEscolher={(printingId, imagem) => {
            const { zona, entrada } = sobreposicao
            alterar((atual) =>
              escolherImpressao(atual, zona, entrada.carta.chave, printingId, imagem),
            )
            setSobreposicao({ tipo: 'nenhuma' })
          }}
          onFechar={() => setSobreposicao({ tipo: 'nenhuma' })}
        />
      ) : null}
    </section>
  )
}
