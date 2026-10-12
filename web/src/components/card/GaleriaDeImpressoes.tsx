import { clsx } from 'clsx'
import { useEffect, useState } from 'react'
import type { ReactElement } from 'react'
import { fetchPrintings } from '../../net/api'
import type { Printing, PrintingSet } from '../../net/api'
import { AmostraDeFoil } from './CamadaFoil'
import { SimboloDeColecao } from './SimboloDeColecao'
import { acabamentoQueDestaca, opcoesDeAcabamento } from './acabamento'
import { impressaoEmDestaque } from './impressaoEmDestaque'
import './galeriaDeImpressoes.css'

/** Acima disso a lista de coleções deixa de ser lida e passa a ser vasculhada:
 *  é a partir daí que o campo de filtro paga o espaço que ocupa. */
const COLECOES_ATE_DISPENSAR_FILTRO = 6

/** Ladrilhos do esqueleto de carregando: uma fileira na coluna da ficha. */
const LADRILHOS_DO_ESQUELETO = 5

/** Ladrilho de arte. O realce da escolhida sai do `aria-pressed` no CSS: o
 *  estado que o leitor de tela anuncia é o mesmo que o olho vê. */
const CLASSE_DO_LADRILHO = 'galeria__arte mod-pressionavel'

/**
 * Onde a galeria está montada. Muda só a medida — o índice de coleções, o
 * filtro, a contagem honesta e o recorte por coleção são os mesmos nos dois.
 *
 * `coluna` é a barra do `CardModal`, que divide altura com o texto de oráculo e
 * por isso rola dentro de tetos fixos. `painel` é a sobreposição do editor, que
 * é a tela inteira: lá a grade cresce até o fim do painel em vez de se espremer
 * num teto de 260px que sobraria espaço vazio embaixo.
 */
export type VarianteDaGaleria = 'coluna' | 'painel'

/** O ladrilho que desfaz a escolha, para quem grava a impressão em algum lugar
 *  e precisa de um caminho de volta ao padrão do catálogo. */
export interface OpcaoPadrao {
  rotulo: string
  onEscolher: () => void
}

export interface GaleriaDeImpressoesProps {
  oracleId: string | null
  nome: string
  /** A impressão em destaque, pelo id. É id e não objeto porque quem guarda a
   *  escolha num deck salvo só tem o id — e a galeria já tem os objetos. */
  selecionadaId: string | null
  /** A imagem (`imageNormal`) que a carta está mostrando. Sem escolha e sem
   *  `opcaoPadrao`, é a impressão dela que fica em destaque. */
  imagemExibida?: string | null
  onEscolher: (impressao: Printing) => void
  opcaoPadrao?: OpcaoPadrao
  variante?: VarianteDaGaleria
  /**
   * A impressão em destaque mudou (ou deixou de existir no recorte). É como
   * quem monta a galeria fica sabendo o OBJETO da impressão — e com ele os
   * acabamentos dela — quando só tem o id guardado. Passe uma função estável.
   */
  onDestaque?: (impressao: Printing | null) => void
}

/**
 * As artes da mesma carta, navegáveis por coleção.
 *
 * A carta é a REGRA e a impressão é a ARTE: trocar de arte aqui não troca de
 * carta, e é essa separação que permite duas impressões do mesmo Lightning Bolt
 * continuarem contando como a mesma carta na regra de 4 cópias. Ver
 * `docs/DECK_EDITOR.md`.
 *
 * **A grade nunca mostra tudo, e é de propósito.** Forest tem 948 impressões:
 * uma tira com 948 miniaturas não é uma galeria, é um poço de rolagem onde
 * ninguém acha a arte que quer, e são 948 imagens baixadas para ver seis. O
 * servidor devolve no máximo 60 (as mais recentes mais a original) junto com o
 * índice de coleções INTEIRO — e é o índice, não a rolagem, que leva a uma arte
 * específica. É a mesma divisão da coleção do Magic Online: à esquerda onde
 * procurar, à direita o que foi achado.
 *
 * Busca a própria lista em vez de recebê-la pronta porque a coleção escolhida e
 * o filtro são estado de navegação, e quem monta a galeria não tem o que fazer
 * com eles. Trocar de carta remonta o componente (`key`), o que zera os dois.
 *
 * Visual em `galeriaDeImpressoes.css`.
 */
export function GaleriaDeImpressoes({
  oracleId,
  nome,
  selecionadaId,
  imagemExibida = null,
  onEscolher,
  opcaoPadrao,
  variante = 'coluna',
  onDestaque,
}: GaleriaDeImpressoesProps): ReactElement {
  const [impressoes, setImpressoes] = useState<readonly Printing[]>([])
  const [colecoes, setColecoes] = useState<readonly PrintingSet[]>([])
  /** Quantas casam com o recorte pedido — a coleção escolhida, ou a carta toda. */
  const [totalDoRecorte, setTotalDoRecorte] = useState(0)
  /** Coleção escolhida no índice. `null` = todas. */
  const [colecao, setColecao] = useState<string | null>(null)
  const [filtro, setFiltro] = useState('')
  const [estado, setEstado] = useState<'carregando' | 'pronta' | 'falhou'>('carregando')
  /** A última impressão clicada aqui dentro. Existe porque trocar de coleção
   *  tira a escolhida do recorte, e sem esta lembrança a linha de metadados
   *  passaria a descrever outra arte que o usuário não escolheu. */
  const [lembrada, setLembrada] = useState<Printing | null>(null)

  useEffect(() => {
    setLembrada(null)
  }, [oracleId, nome])

  useEffect(() => {
    setEstado('carregando')
    const controller = new AbortController()
    fetchPrintings({ oracleId, name: nome, setCode: colecao, signal: controller.signal })
      .then((pagina) => {
        setImpressoes(pagina.items)
        setTotalDoRecorte(pagina.total)
        // O índice vem igual em toda resposta porque nunca é recortado; manter
        // uma fonte só evita o índice e a grade discordarem entre si.
        setColecoes(pagina.sets)
        setEstado('pronta')
      })
      .catch(() => {
        if (controller.signal.aborted) return
        // Galeria vazia é degradação aceitável: a carta continua legível com a
        // arte que o catálogo já trouxe.
        setEstado('falhou')
      })
    return () => controller.abort()
  }, [oracleId, nome, colecao])

  const painel = variante === 'painel'

  // Sem ladrilho de padrão não existe "nenhuma escolhida": a destacada é a que
  // a carta está mostrando, e é dela que a linha de metadados fala. Calculada
  // antes dos estados de carregando e erro porque quem ouve `onDestaque`
  // precisa saber também quando ela deixou de existir.
  const atual = impressaoEmDestaque({
    impressoes,
    selecionadaId,
    lembrada,
    imagemExibida,
    temOpcaoPadrao: opcaoPadrao !== undefined,
  })

  useEffect(() => {
    onDestaque?.(atual)
  }, [atual, onDestaque])

  if (estado === 'falhou') {
    return (
      <p className="galeria__estado galeria__estado--erro">
        Não deu para consultar as artes desta carta. A arte do catálogo continua valendo.
      </p>
    )
  }
  if (estado === 'carregando' && colecoes.length === 0) {
    // Esqueleto com a forma da grade real: quando as artes chegam, os
    // ladrilhos ocupam o mesmo lugar em vez de empurrar o texto de baixo.
    return (
      <div
        className={clsx('galeria galeria--carregando', painel && 'galeria--painel')}
        aria-busy="true"
      >
        <p className="galeria__resumo">consultando as artes…</p>
        <div className="galeria__grade" aria-hidden="true">
          {Array.from({ length: LADRILHOS_DO_ESQUELETO }, (_, i) => (
            <span key={i} className="galeria__arte galeria__esqueleto">
              <span className="galeria__arte-vazia" />
              <span className="galeria__arte-legenda">&nbsp;</span>
            </span>
          ))}
        </div>
      </div>
    )
  }
  if (colecoes.length === 0) {
    return (
      <p className="galeria__estado">
        Nenhuma impressão no banco para esta carta. Rode <code>mtg-import printings</code> para
        carregar as artes do Scryfall.
      </p>
    )
  }

  const totalGeral = colecoes.reduce((soma, c) => soma + c.count, 0)
  const selecionada = colecoes.find((c) => c.setCode === colecao) ?? null
  const busca = filtro.trim().toLowerCase()
  const visiveis =
    busca.length === 0
      ? colecoes
      : colecoes.filter(
          (c) =>
            c.setCode.toLowerCase().includes(busca) ||
            c.setName.toLowerCase().includes(busca) ||
            (c.releasedAt ?? '').startsWith(busca),
        )

  return (
    <div className={clsx('galeria', painel && 'galeria--painel')}>
      {/* A verdade antes das imagens: quantas foram carregadas contra quantas
          existem. Sem esta linha o teto de 60 vira uma mentira silenciosa. */}
      <p className="galeria__resumo">
        {selecionada !== null
          ? `${selecionada.setName || selecionada.setCode}: ${impressoes.length} de ${totalDoRecorte} — a carta tem ${totalGeral} em ${colecoes.length} coleções`
          : totalGeral > impressoes.length
            ? `Mostrando ${impressoes.length} de ${totalGeral} impressões (as mais recentes e a original). Escolha a coleção para chegar às outras.`
            : `${totalGeral} ${totalGeral === 1 ? 'impressão' : 'impressões'} em ${colecoes.length} ${colecoes.length === 1 ? 'coleção' : 'coleções'}`}
      </p>

      {colecoes.length > 1 ? (
        <div className="galeria__indice">
          {colecoes.length > COLECOES_ATE_DISPENSAR_FILTRO ? (
            <input
              type="search"
              value={filtro}
              onChange={(event) => setFiltro(event.target.value)}
              placeholder={`Filtrar coleção — código, nome ou ano (${colecoes.length})`}
              aria-label="Filtrar as coleções desta carta"
              className="mod-campo galeria__filtro"
            />
          ) : null}

          {/* Só texto, sem imagem: 300 coleções aqui são baratas, 300
              miniaturas não seriam. É o que permite o índice ser completo. A
              altura que cabe um número inteiro de linhas está explicada em
              `galeriaDeImpressoes.css`. */}
          <div className="galeria__colecoes">
            <ChipDeColecao
              rotulo="Todas"
              ano={null}
              contagem={totalGeral}
              ativo={colecao === null}
              onClick={() => setColecao(null)}
            />
            {visiveis.map((c) => (
              <ChipDeColecao
                key={c.setCode}
                setCode={c.setCode}
                rotulo={c.setCode.toUpperCase()}
                titulo={c.setName}
                ano={c.releasedAt?.slice(0, 4) ?? null}
                contagem={c.count}
                ativo={c.setCode === colecao}
                onClick={() => setColecao(c.setCode)}
              />
            ))}
            {visiveis.length === 0 ? (
              <span className="galeria__colecoes-vazio">
                nenhuma coleção casa com “{filtro.trim()}”
              </span>
            ) : null}
          </div>
        </div>
      ) : null}

      {atual !== null ? (
        <p className="galeria__atual">
          <strong>{atual.setName || atual.setCode}</strong>
          {atual.collectorNum.length > 0 ? ` · nº ${atual.collectorNum}` : ''}
          {atual.artist !== null ? ` · arte de ${atual.artist}` : ''}
          {atual.promo ? ' · promo' : ''}
          {atual.frameEffects !== null ? ` · ${atual.frameEffects}` : ''}
        </p>
      ) : null}

      {/* A grade não mostra tudo de propósito (ver o comentário do
          componente); `grid-auto-rows` e o teto de altura estão em
          `galeriaDeImpressoes.css`. */}
      <div aria-busy={estado === 'carregando'} className="galeria__grade">
        {opcaoPadrao !== undefined ? (
          <button
            type="button"
            onClick={opcaoPadrao.onEscolher}
            aria-pressed={selecionadaId === null}
            className={CLASSE_DO_LADRILHO}
          >
            <span className="galeria__arte-vazia">{opcaoPadrao.rotulo}</span>
            <span className="galeria__arte-legenda">catálogo</span>
          </button>
        ) : null}
        {impressoes.map((p) => {
          const ativa = atual !== null && p.printingId === atual.printingId
          // Foil especial ou etched marcam o ladrilho: é o que deixa achar o
          // galaxy de uma carta sem abrir impressão por impressão.
          const destaque = acabamentoQueDestaca(opcoesDeAcabamento(p.finishes, p.promoTypes))
          const sufixo = destaque === null ? '' : ` · ${destaque.rotulo}`
          return (
            <button
              key={p.printingId}
              type="button"
              onClick={() => {
                setLembrada(p)
                onEscolher(p)
              }}
              title={`${p.setName || p.setCode}${p.artist !== null ? ` — ${p.artist}` : ''}${sufixo}`}
              aria-pressed={ativa}
              className={clsx(CLASSE_DO_LADRILHO, destaque !== null && 'foil-gatilho')}
            >
              {p.imageArtCrop !== null ? (
                <img
                  src={p.imageArtCrop}
                  alt={`${p.name} — ${p.setName || p.setCode}${sufixo}`}
                  loading="lazy"
                  decoding="async"
                  draggable={false}
                  className="galeria__arte-img"
                />
              ) : (
                <span className="galeria__arte-vazia">sem arte</span>
              )}
              <span className="galeria__arte-legenda">
                {p.setCode}
                {destaque !== null ? <AmostraDeFoil acabamento={destaque.id} /> : null}
              </span>
            </button>
          )
        })}
      </div>
    </div>
  )
}

/**
 * Uma coleção no índice da galeria: símbolo, código, ano e quantas artes tem
 * lá. O símbolo vai sem cor de raridade (a coleção não tem uma só) e acende
 * em ciano junto com a sigla quando o chip está marcado.
 */
function ChipDeColecao({
  setCode,
  rotulo,
  titulo,
  ano,
  contagem,
  ativo,
  onClick,
}: {
  /** Ausente no chip "Todas". */
  setCode?: string
  rotulo: string
  titulo?: string
  ano: string | null
  contagem: number
  ativo: boolean
  onClick: () => void
}): ReactElement {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={ativo}
      title={titulo !== undefined && titulo.length > 0 ? `${titulo} · ${contagem}` : undefined}
      className={clsx(
        'mod-pilula mod-pressionavel galeria__colecao',
        ativo && 'mod-pilula--ciano',
      )}
    >
      <SimboloDeColecao setCode={setCode} decorativo />
      <span className="galeria__colecao-codigo">{rotulo}</span>
      {ano !== null ? <span className="galeria__colecao-extra">{ano}</span> : null}
      <span className="galeria__colecao-extra">· {contagem}</span>
    </button>
  )
}
