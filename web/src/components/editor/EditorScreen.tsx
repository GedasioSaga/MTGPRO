import { AnimatePresence } from 'motion/react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { fetchFormats } from '../../net/api'
import type { CardSummary, FormatInfo } from '../../net/api'
import { Botao, Brasas, FundoAurora, Pilula, Seletor, estiloCascata } from '../../design/moderno'
import { VoltarAoMenu } from '../nav/VoltarAoMenu'
import { AvisoComDesfazer } from './AvisoComDesfazer'
import type { AvisoDoEditor } from './AvisoComDesfazer'
import { BaralhosSalvos } from './BaralhosSalvos'
import { EspiadaDaCarta } from './EspiadaDaCarta'
import { BuscaDeCartas } from './BuscaDeCartas'
import { ListaDoDeck } from './ListaDoDeck'
import type { UltimaAdicao } from './ListaDoDeck'
import { PainelDeAnalise } from './PainelDeAnalise'
import { PainelEdhrec } from './PainelEdhrec'
import { PreviaDaCarta } from './PreviaDaCarta'
import { TextoDoDeck } from './TextoDoDeck'
import type { RelatorioDeImportacao } from './TextoDoDeck'
import { TrocaDeArte } from './TrocaDeArte'
import { buscarUmaCarta, cartaDoResumo, dependenciasDeResolucao } from './deckApi'
import type { Baralho, CartaCatalogo, EntradaDeck, Zona } from './deckModel'
import {
  adicionar,
  atualizarCarta,
  baralhoVazio,
  cartaForaDoCatalogo,
  chaveDaCarta,
  copiasNoBaralho,
  escolherAcabamento,
  escolherImpressao,
  mover,
  remover,
  renomear,
  tipoPrincipal,
  trocarFormato,
  usarComoCapa,
} from './deckModel'
import { entradaDeCapa } from './capaDoBaralho'
import { listarBaralhos, salvarBaralho } from './deckStorage'
import type { TextoAnalisado } from './deckText'
import { aplicarImportacao, prepararImportacao } from './resolverImportacao'
import { regrasDoFormato, validarBaralho } from './deckValidation'
import {
  GRAVACAO_EM_DIA,
  deCatalogo,
  deResumo,
  gravacaoAposEditar,
  gravacaoAposSalvar,
  pilulaDaBarra,
  proximaCartaEmFoco,
  rotuloDoGrupo,
} from './editorVisual'
import type { AvisoDeGravacao, CartaDaPrevia, EstadoDeGravacao } from './editorVisual'
import { Chevron, IconeExpandir, IconeRecolher } from './icones'
import type { AbaDireita } from './painelDireito'
import { PAINEL_INICIAL, abaMostrada, escRecolheOPainel, opcoesDasAbas, reduzirPainel } from './painelDireito'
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

/** Recado da importação que terminou com outro baralho aberto (`prepararImportacao`). */
const IMPORTACAO_DESCARTADA = 'Importação descartada: outro baralho foi aberto antes de ela terminar.'

/**
 * Tela de trabalho: a aurora fica em 60% para não disputar com o conteúdo, e
 * as brasas são poucas — moram nas frestas entre os painéis, não atrás do texto.
 */
const INTENSIDADE_AURORA = 0.6
const BRASAS_DO_EDITOR = 14
const SEMENTE_DAS_BRASAS = 31

type Sobreposicao =
  | { tipo: 'nenhuma' }
  | { tipo: 'texto' }
  /** `importarDoForge`: a grade abre já trazendo os decks do Forge. */
  | { tipo: 'salvos'; importarDoForge?: boolean }
  | { tipo: 'arte'; zona: Zona; entrada: EntradaDeck }

export interface EditorScreenProps {
  onBack: () => void
  /** Sai para o duelo com este baralho (já salvo) no Jogador 1. */
  onJogar?: (baralho: Baralho) => void
}

/**
 * Editor de Deck: montagem de baralho e navegação da coleção.
 *
 * Todo o estado da tela mora aqui — o `App` só sabe devolver ao menu. Buscar,
 * montar e conferir acontecem lado a lado, em três colunas que rolam sozinhas,
 * porque montar deck é um ciclo curto: acha, adiciona, olha a curva, corrige.
 */
export function EditorScreen({ onBack, onJogar }: EditorScreenProps): ReactElement {
  const [formatos, setFormatos] = useState<readonly FormatInfo[]>(FORMATOS_EMBUTIDOS)
  const [baralho, setBaralho] = useState<Baralho>(() => baralhoVazio(FORMATO_PADRAO))
  const [sobreposicao, setSobreposicao] = useState<Sobreposicao>({ tipo: 'nenhuma' })
  /** Salvo ou não, e o recado do último salvamento — um estado só, para editar
   *  não poder esquecer de apagar o recado (`gravacaoAposEditar`). */
  const [gravacao, setGravacao] = useState<EstadoDeGravacao>(GRAVACAO_EM_DIA)
  /** "Novo" com alterações não salvas pede um segundo clique, como o Menu. */
  const [novoArmado, setNovoArmado] = useState(false)
  /** A carta em foco na coluna da direita — a última olhada, da busca ou do baralho. */
  const [foco, setFoco] = useState<CartaDaPrevia | null>(null)
  /** A última carta que entrou, para a linha dela deslizar e brilhar. */
  const [ultimaAdicao, setUltimaAdicao] = useState<UltimaAdicao | null>(null)
  const marcaRef = useRef(0)
  /**
   * Há baralho salvo neste navegador. Sem nenhum, o baralho vazio oferece
   * trazer os decks do Forge — é a primeira coisa que quem joga no Forge quer.
   */
  const [temSalvos, setTemSalvos] = useState(() => listarBaralhos().length > 0)

  /**
   * Cartas já resolvidas com `legalities` e `color_identity`. Sem o cache, cada
   * cópia adicionada repetiria a mesma consulta ao servidor.
   */
  const cacheDeCartas = useRef(new Map<string, CartaCatalogo>())
  /** O baralho do último render, para quem roda depois de um `await`. */
  const baralhoRef = useRef(baralho)
  useEffect(() => {
    baralhoRef.current = baralho
  }, [baralho])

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
  const alvo = Math.max(1, regras.exato ?? regras.minimo)

  // Análise, EDHREC ou Carta no mesmo lugar da coluna direita, e o Expandir
  // que dá à aba a área do Baralho (`painelDireito.ts`). O EDHREC só existe
  // para Commander com comandante; sem ele, a Análise aparece no lugar.
  const [painel, setPainel] = useState(PAINEL_INICIAL)
  const podeEdhrec = regras.exigeComandante && baralho.comandante !== null
  const aba = abaMostrada(painel, podeEdhrec)
  /**
   * A troca de aba anima o conteúdo só quando veio do ponteiro: pelas setas do
   * seletor ela é instantânea — ação de teclado não anima. Guarda a origem do
   * último gesto no cabeçalho, e a marca de entrada da troca que ele causou.
   */
  const gestoPeloPonteiro = useRef(false)
  const [entrada, setEntrada] = useState(0)
  const trocarPainel = useCallback((acao: Parameters<typeof reduzirPainel>[1]) => {
    setPainel((atual) => reduzirPainel(atual, acao))
    setEntrada(gestoPeloPonteiro.current ? (n) => n + 1 : 0)
  }, [])
  const escolherAba = useCallback((valor: AbaDireita) => trocarPainel({ tipo: 'aba', aba: valor }), [trocarPainel])
  const [aviso, setAviso] = useState<AvisoDoEditor | null>(null)
  const fecharAviso = useCallback(() => setAviso(null), [])

  const alterar = useCallback((mudar: (atual: Baralho) => Baralho) => {
    setBaralho(mudar)
    setGravacao(gravacaoAposEditar())
  }, [])

  const marcarAdicao = useCallback((chave: string, zona: Zona) => {
    marcaRef.current += 1
    setUltimaAdicao({ chave, zona, marca: marcaRef.current })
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
      marcarAdicao(chave, zona)
      if (conhecida === undefined) void completarCarta(resumo.name, chave)
    },
    [alterar, completarCarta, marcarAdicao],
  )

  /**
   * "+" do painel do EDHREC: a carta vem só pelo nome. O lookup traz a carta
   * inteira; sem catálogo (ou sem servidor) ela entra pelo nome, como na
   * importação. Nunca rejeita — o painel só espera para liberar o botão.
   */
  const adicionarPorNome = useCallback(
    async (nome: string, jaResolvida?: CartaCatalogo): Promise<void> => {
      const origem = baralhoRef.current.id
      let carta: CartaCatalogo
      if (jaResolvida !== undefined) {
        // A miniatura do painel já trouxe a carta do catálogo: sem segunda ida.
        carta = cacheDeCartas.current.get(jaResolvida.chave) ?? jaResolvida
      } else {
        try {
          carta = (await buscarUmaCarta(nome)) ?? cartaForaDoCatalogo(nome)
        } catch {
          carta = cartaForaDoCatalogo(nome)
        }
      }
      if (carta.foraDoCatalogo !== true) cacheDeCartas.current.set(carta.chave, carta)
      // O lookup pode terminar com outro baralho aberto: a carta foi pedida
      // para o de antes, e no de agora seria intrusa.
      if (baralhoRef.current.id !== origem) return
      alterar((atual) => adicionar(atual, 'principal', carta))
      marcarAdicao(carta.chave, 'principal')
      marcaRef.current += 1
      const marca = marcaRef.current
      const desfeito = carta.nome
      setAviso({
        texto: `${carta.nome} entrou no baralho (${rotuloDoGrupo(tipoPrincipal(carta))}).`,
        marca,
        desfazer: () => {
          // Desfazer com outro baralho aberto tiraria a carta do baralho errado.
          if (baralhoRef.current.id === origem) {
            alterar((atual) => remover(atual, 'principal', carta.chave))
            marcaRef.current += 1
            setAviso({ texto: `Desfeito: ${desfeito} saiu de novo.`, marca: marcaRef.current })
          } else {
            setAviso(null)
          }
        },
      })
    },
    [alterar, marcarAdicao],
  )

  const adicionarCopia = useCallback(
    (zona: Zona, chave: string) => {
      alterar((atual) => {
        const entrada = [...atual.principal, ...atual.reserva].find((e) => e.carta.chave === chave)
        return entrada === undefined ? atual : adicionar(atual, zona, entrada.carta)
      })
      marcarAdicao(chave, zona)
    },
    [alterar, marcarAdicao],
  )

  const removerCopia = useCallback(
    (zona: Zona, chave: string) => alterar((atual) => remover(atual, zona, chave)),
    [alterar],
  )

  const moverCopia = useCallback(
    (de: Zona, para: Zona, chave: string) => alterar((atual) => mover(atual, de, para, chave)),
    [alterar],
  )

  const importar = useCallback(
    async (analisado: TextoAnalisado): Promise<RelatorioDeImportacao> => {
      const vazio: RelatorioDeImportacao = {
        naoAchadas: [],
        erros: analisado.erros,
        avisos: [],
        adicionadas: 0,
        artes: 0,
        ignoradas: analisado.ignoradas,
      }
      if (analisado.linhas.length === 0) return vazio

      const opcoes = {
        exigeComandante: regras.exigeComandante,
        formatoComComandante: formatos.find((f) => f.requiresCommander)?.slug ?? null,
      }
      // As não achadas entram também, pelo nome e fora do catálogo: carta nova
      // chega antes do catálogo, e sumir com ela entregava deck de 99.
      const preparada = await prepararImportacao(
        analisado.linhas,
        dependenciasDeResolucao,
        () => baralhoRef.current,
        opcoes,
      )
      if (preparada === null) {
        // A janela do texto já fechou (só assim dá para abrir outro baralho),
        // então o recado vai para a barra; o erro serve se ela ainda existir.
        marcaRef.current += 1
        const aviso: AvisoDeGravacao = { texto: IMPORTACAO_DESCARTADA, tom: 'derrota', marca: marcaRef.current }
        setGravacao((atual) => ({ ...atual, aviso }))
        throw new Error(IMPORTACAO_DESCARTADA)
      }
      const { resultado, todas, previa } = preparada
      for (const r of resultado.resolvidas) cacheDeCartas.current.set(r.carta.chave, r.carta)
      // O relatório sai da prévia, aplicada FORA do atualizador de estado: em
      // modo estrito o React roda o atualizador duas vezes, e o que se conta lá
      // dentro sairia em dobro. A função é pura, então as duas dão o mesmo.
      alterar((atual) => aplicarImportacao(atual, todas, opcoes).baralho)
      return {
        ...vazio,
        naoAchadas: resultado.naoAchadas,
        avisos: previa.avisos,
        adicionadas: previa.adicionadas,
        artes: previa.artes,
      }
    },
    [alterar, formatos, regras.exigeComandante],
  )

  // As duas listas alimentam a MESMA carta em foco; a mais recente vence.
  const focarDaBusca = useCallback((carta: CardSummary | null) => {
    setFoco((atual) => proximaCartaEmFoco(atual, carta === null ? null : deResumo(carta)))
  }, [])
  // Do baralho a prévia leva a arte e o acabamento escolhidos — é a carta como
  // ela vai para a mesa, não a do catálogo.
  const focarDoBaralho = useCallback((carta: CartaCatalogo | null, entrada?: EntradaDeck) => {
    setFoco((atual) => proximaCartaEmFoco(atual, carta === null ? null : deCatalogo(carta, entrada)))
  }, [])

  const fecharSobreposicao = useCallback(() => {
    setSobreposicao({ tipo: 'nenhuma' })
    // A grade pode ter importado ou apagado: a oferta do Forge segue o que ficou.
    setTemSalvos(listarBaralhos().length > 0)
  }, [])
  const abrirTexto = useCallback(() => setSobreposicao({ tipo: 'texto' }), [])
  const abrirSalvos = useCallback(() => setSobreposicao({ tipo: 'salvos' }), [])
  const importarDoForge = useCallback(() => setSobreposicao({ tipo: 'salvos', importarDoForge: true }), [])
  const escolherArte = useCallback(
    (zona: Zona, entrada: EntradaDeck) => setSobreposicao({ tipo: 'arte', zona, entrada }),
    [],
  )

  function salvar(): boolean {
    const resultado = salvarBaralho(baralho)
    marcaRef.current += 1
    setGravacao(gravacaoAposSalvar(resultado, baralho.nome, marcaRef.current))
    if (resultado.ok) setTemSalvos(true)
    return resultado.ok
  }

  function novo(): void {
    if (!gravacao.salvo && !novoArmado) {
      setNovoArmado(true)
      return
    }
    setNovoArmado(false)
    setBaralho(baralhoVazio(baralho.formato))
    setGravacao(GRAVACAO_EM_DIA)
    setUltimaAdicao(null)
  }

  function abrir(escolhido: Baralho): void {
    const entradas = [
      ...(escolhido.comandante === null ? [] : [escolhido.comandante]),
      ...escolhido.principal,
      ...escolhido.reserva,
    ]
    for (const entrada of entradas) {
      // Só carta completa entra no cache: uma que foi salva só com o resumo
      // da busca (sem `legalities`) ficaria sem nunca ser completada.
      if (Object.keys(entrada.carta.legalities).length > 0) {
        cacheDeCartas.current.set(entrada.carta.chave, entrada.carta)
      }
    }
    setBaralho(escolhido)
    setGravacao(GRAVACAO_EM_DIA)
    setSobreposicao({ tipo: 'nenhuma' })
    setUltimaAdicao(null)
  }

  /** Apagar na grade o baralho aberto: ele continua na tela, mas não está mais salvo. */
  const aoApagar = useCallback((id: string) => {
    if (id === baralhoRef.current.id) setGravacao(gravacaoAposEditar())
  }, [])

  /** Clicar na capa escolhida de novo devolve a escolha à regra padrão. */
  const usarCapa = useCallback(
    (chave: string) => alterar((atual) => usarComoCapa(atual, atual.capa === chave ? null : chave)),
    [alterar],
  )
  const chaveDaCapa = entradaDeCapa(baralho)?.carta.chave ?? null

  const pilula = pilulaDaBarra(gravacao)
  const semSobreposicao = sobreposicao.tipo === 'nenhuma'
  const arte = sobreposicao.tipo === 'arte' ? sobreposicao : null
  const expandido = painel.expandido

  // Expandido, o Esc recolhe — e só recolhe: o "voltar ao menu" fica sem a
  // tecla enquanto isso (`atalhoEsc` abaixo). Escuta na fase de bolha, então
  // quem fecha uma janela própria antes (o detalhe da busca) fica com o Esc; e
  // o Esc num campo de texto é do campo (`escRecolheOPainel`).
  useEffect(() => {
    if (!expandido || !semSobreposicao) return
    const aoTeclar = (evento: KeyboardEvent): void => {
      if (!escRecolheOPainel(evento)) return
      evento.preventDefault()
      gestoPeloPonteiro.current = false
      trocarPainel({ tipo: 'recolher' })
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [expandido, semSobreposicao, trocarPainel])

  const problemas = violacoes.length

  return (
    <section
      className="mod-tela editor-tela fixed inset-0 z-[100]"
      aria-label="Editor de Deck"
    >
      <FundoAurora intensidade={INTENSIDADE_AURORA} />
      <Brasas quantidade={BRASAS_DO_EDITOR} semente={SEMENTE_DAS_BRASAS} />

      <header className="editor-barra mod-entrada" style={estiloCascata(0)}>
        {/* Com alteração não salva, sair pede um segundo clique (e o Esc só
            desarma): um Esc no campo de busca não pode jogar fora o deck. */}
        <VoltarAoMenu
          onBack={onBack}
          foco
          atalhoEsc={semSobreposicao && !expandido}
          confirmacao={gravacao.salvo ? undefined : 'Sair sem salvar?'}
        />
        <h1 className="editor-barra__titulo">Editor de Deck</h1>

        <label className="sr-only" htmlFor="editor-nome-do-deck">
          Nome do baralho
        </label>
        <input
          id="editor-nome-do-deck"
          type="text"
          value={baralho.nome}
          onChange={(evento) => alterar((atual) => renomear(atual, evento.target.value))}
          autoComplete="off"
          className="mod-campo editor-barra__nome"
        />

        <label className="sr-only" htmlFor="editor-formato">
          Formato
        </label>
        <span className="editor-select">
          <select
            id="editor-formato"
            value={baralho.formato}
            onChange={(evento) => alterar((atual) => trocarFormato(atual, evento.target.value))}
            className="mod-campo editor-barra__formato editor-select__campo"
          >
            {formatos.map((formato) => (
              <option key={formato.slug} value={formato.slug}>
                {formato.name}
              </option>
            ))}
          </select>
          <Chevron className="editor-select__chevron" />
        </span>

        <div className="editor-barra__acoes">
          <div className="editor-barra__estado" role="status">
            {pilula.tipo === 'aviso' ? (
              <Pilula key={pilula.aviso.marca} tom={pilula.aviso.tom} ponto className="mod-entrada">
                <span className="editor-barra__estado-texto">{pilula.aviso.texto}</span>
              </Pilula>
            ) : pilula.tipo === 'nao-salvo' ? (
              <Pilula ponto="var(--mod-brasa-ambar)" className="mod-entrada">
                alterações não salvas
              </Pilula>
            ) : null}
          </div>
          <Botao tamanho="compacto" onClick={abrirSalvos}>
            Meus baralhos
          </Botao>
          <Botao tamanho="compacto" onClick={abrirTexto}>
            Texto
          </Botao>
          <Botao
            tamanho="compacto"
            variante={novoArmado ? 'perigo' : 'secundario'}
            onClick={novo}
            onBlur={() => setNovoArmado(false)}
            aria-label={novoArmado ? 'Descartar as alterações e começar um baralho novo' : 'Baralho novo'}
          >
            {novoArmado ? 'Descartar e criar?' : 'Novo'}
          </Botao>
          {/* Última na fila e única colorida: a ação primária fica onde o olho
              termina de varrer a barra, e não disputa com as três de apoio. */}
          <Botao variante="primario" tamanho="compacto" onClick={salvar}>
            Salvar
          </Botao>
        </div>
      </header>

      <div className="editor-corpo" data-expandido={expandido || undefined}>
        <BuscaDeCartas
          copiasDe={(chave) => copiasNoBaralho(baralho, chave)}
          onAdicionar={adicionarDaBusca}
          onRemoverDoDeck={removerCopia}
          permiteComandante={regras.exigeComandante}
          onPreview={focarDaBusca}
          className="mod-entrada"
          style={estiloCascata(1)}
        />
        <ListaDoDeck
          baralho={baralho}
          alvo={alvo}
          chavesComProblema={chavesComProblema}
          exigeComandante={regras.exigeComandante}
          onAdicionar={adicionarCopia}
          onRemover={removerCopia}
          onMover={moverCopia}
          onEscolherArte={escolherArte}
          onPreview={focarDoBaralho}
          onSoltarCarta={adicionarDaBusca}
          ultimaAdicao={ultimaAdicao}
          onAbrirTexto={abrirTexto}
          onAbrirSalvos={abrirSalvos}
          onImportarDoForge={temSalvos ? undefined : importarDoForge}
          capa={chaveDaCapa}
          onUsarComoCapa={usarCapa}
          className="mod-entrada"
          style={estiloCascata(2)}
        />
        <section
          className="mod-vidro editor-painel editor-direita mod-entrada"
          style={estiloCascata(3)}
          aria-label="Análise, EDHREC e carta"
        >
          <header
            className="editor-painel__topo editor-direita__topo"
            onPointerDown={() => {
              gestoPeloPonteiro.current = true
            }}
            onKeyDown={() => {
              gestoPeloPonteiro.current = false
            }}
          >
            <Seletor<AbaDireita>
              rotulo="Painel da direita"
              compacto
              opcoes={opcoesDasAbas({ podeEdhrec, problemas })}
              valor={aba}
              onEscolher={escolherAba}
            />
            <Botao
              tamanho="compacto"
              className="editor-painel__direita editor-expandir"
              aria-pressed={expandido}
              aria-keyshortcuts={expandido ? 'Escape' : undefined}
              title={expandido ? 'Devolver a área ao Baralho (Esc)' : 'Usar a área do Baralho também (Esc recolhe)'}
              onClick={() => trocarPainel({ tipo: 'expandir' })}
            >
              {expandido ? <IconeRecolher className="editor-expandir__icone" /> : <IconeExpandir className="editor-expandir__icone" />}
              {expandido ? 'Recolher' : 'Expandir'}
            </Botao>
          </header>
          {/* `key`: trocar de aba (ou de largura) remonta o corpo, e a entrada
              anima só quando a troca veio do ponteiro. */}
          <div
            key={`${aba}-${expandido ? 'larga' : 'estreita'}`}
            className="editor-direita__corpo"
            data-entrar={entrada > 0 ? '' : undefined}
          >
            {aba === 'edhrec' ? (
              <PainelEdhrec baralho={baralho} onAdicionar={adicionarPorNome} onPreview={focarDoBaralho} />
            ) : aba === 'carta' ? (
              <PreviaDaCarta carta={foco} />
            ) : (
              <PainelDeAnalise baralho={baralho} regras={regras} violacoes={violacoes} />
            )}
          </div>
        </section>
      </div>

      <EspiadaDaCarta ligada={semSobreposicao && aba !== 'carta'} />
      <AvisoComDesfazer aviso={aviso} onFechar={fecharAviso} />

      <AnimatePresence>
        {sobreposicao.tipo === 'texto' ? (
          <TextoDoDeck
            key="texto"
            baralho={baralho}
            onImportar={importar}
            onFechar={fecharSobreposicao}
          />
        ) : null}

        {sobreposicao.tipo === 'salvos' ? (
          <BaralhosSalvos
            key="salvos"
            idAtual={baralho.id}
            nomeAtual={baralho.nome}
            naoSalvo={!gravacao.salvo}
            importarDoForgeAoAbrir={sobreposicao.importarDoForge === true}
            onAbrir={abrir}
            onJogar={(escolhido) => onJogar?.(escolhido)}
            onSalvarAtual={salvar}
            onApagado={aoApagar}
            onFechar={fecharSobreposicao}
          />
        ) : null}

        {arte !== null ? (
          <TrocaDeArte
            key="arte"
            entrada={arte.entrada}
            // Os dois gravam e nenhum fecha: o acabamento só pode ser escolhido
            // depois da impressão, então o modal fica até o "Fechar" ou o Esc.
            onEscolher={(printingId, imagem, acabamento) =>
              alterar((atual) =>
                escolherImpressao(atual, arte.zona, arte.entrada.carta.chave, printingId, imagem, acabamento),
              )
            }
            onEscolherAcabamento={(acabamento) =>
              alterar((atual) => escolherAcabamento(atual, arte.zona, arte.entrada.carta.chave, acabamento))
            }
            onFechar={fecharSobreposicao}
          />
        ) : null}
      </AnimatePresence>
    </section>
  )
}
