import { useEffect, useState } from 'react'
import type { ReactElement } from 'react'
import { fetchPrintings } from '../../net/api'
import type { Printing, PrintingSet } from '../../net/api'

/** Acima disso a lista de coleções deixa de ser lida e passa a ser vasculhada:
 *  é a partir daí que o campo de filtro paga o espaço que ocupa. */
const COLECOES_ATE_DISPENSAR_FILTRO = 6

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
  onEscolher: (impressao: Printing) => void
  opcaoPadrao?: OpcaoPadrao
  variante?: VarianteDaGaleria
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
 */
export function GaleriaDeImpressoes({
  oracleId,
  nome,
  selecionadaId,
  onEscolher,
  opcaoPadrao,
  variante = 'coluna',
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

  if (estado === 'falhou') {
    return (
      <p className="text-[12.5px] text-ink-faint">Não deu para consultar as artes desta carta.</p>
    )
  }
  if (estado === 'carregando' && colecoes.length === 0) {
    return <p className="text-[12.5px] text-ink-faint">consultando as artes…</p>
  }
  if (colecoes.length === 0) {
    return (
      <p className="text-[12.5px] text-ink-faint">
        Nenhuma impressão no banco para esta carta. Rode <code>mtg-import printings</code> para
        carregar as artes do Scryfall.
      </p>
    )
  }

  const totalGeral = colecoes.reduce((soma, c) => soma + c.count, 0)
  const selecionada = colecoes.find((c) => c.setCode === colecao) ?? null
  const noRecorte = impressoes.find((p) => p.printingId === selecionadaId) ?? null
  const atual =
    noRecorte ??
    (lembrada !== null && lembrada.printingId === selecionadaId ? lembrada : null) ??
    // Sem ladrilho de padrão não existe "nenhuma escolhida": a primeira do
    // recorte é a que a carta está mostrando, e é dela que a linha fala.
    (selecionadaId === null && opcaoPadrao === undefined ? (impressoes[0] ?? null) : null)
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

  const painel = variante === 'painel'

  return (
    <div className={painel ? 'flex min-h-0 flex-1 flex-col gap-2.5' : 'flex flex-col gap-2.5'}>
      {/* A verdade antes das imagens: quantas foram carregadas contra quantas
          existem. Sem esta linha o teto de 60 vira uma mentira silenciosa. */}
      <p className="text-[11.5px] text-ink-faint">
        {selecionada !== null
          ? `${selecionada.setName || selecionada.setCode}: ${impressoes.length} de ${totalDoRecorte} — a carta tem ${totalGeral} em ${colecoes.length} coleções`
          : totalGeral > impressoes.length
            ? `Mostrando ${impressoes.length} de ${totalGeral} impressões (as mais recentes e a original). Escolha a coleção para chegar às outras.`
            : `${totalGeral} ${totalGeral === 1 ? 'impressão' : 'impressões'} em ${colecoes.length} ${colecoes.length === 1 ? 'coleção' : 'coleções'}`}
      </p>

      {colecoes.length > 1 ? (
        <div className="flex flex-col gap-1.5">
          {colecoes.length > COLECOES_ATE_DISPENSAR_FILTRO ? (
            <input
              type="search"
              value={filtro}
              onChange={(event) => setFiltro(event.target.value)}
              placeholder={`Filtrar coleção — código, nome ou ano (${colecoes.length})`}
              aria-label="Filtrar as coleções desta carta"
              className="w-full rounded-md border border-edge-hair bg-[rgba(0,0,0,0.28)] px-2.5 py-1.5 text-[12px] text-ink outline-none placeholder:text-ink-faint focus:border-[#f0b23f]"
            />
          ) : null}

          {/* Só texto, sem imagem: 300 coleções aqui são baratas, 300
              miniaturas não seriam. É o que permite o índice ser completo.

              A altura cabe um número INTEIRO de linhas: o passo é 26px de chip
              + 4px de `gap-1` = 30px, então 3 linhas terminam em 86px e 5 em
              146px. Altura solta corta a última linha no meio do glifo, e meia
              palavra cortada não lê como "role para ver mais" — lê como
              defeito de renderização. Era o que os 132px do painel faziam:
              paravam a 12px dentro da quinta linha. */}
          <div
            className={
              painel
                ? 'flex max-h-[146px] shrink-0 flex-wrap gap-1 overflow-y-auto pr-1'
                : 'flex max-h-[88px] flex-wrap gap-1 overflow-y-auto pr-1'
            }
          >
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
                rotulo={c.setCode.toUpperCase()}
                titulo={c.setName}
                ano={c.releasedAt?.slice(0, 4) ?? null}
                contagem={c.count}
                ativo={c.setCode === colecao}
                onClick={() => setColecao(c.setCode)}
              />
            ))}
            {visiveis.length === 0 ? (
              <span className="px-1 py-1 text-[11px] text-ink-faint">
                nenhuma coleção casa com “{filtro.trim()}”
              </span>
            ) : null}
          </div>
        </div>
      ) : null}

      {atual !== null ? (
        <p className="text-[12px] text-ink-muted">
          <strong className="text-ink-strong">{atual.setName || atual.setCode}</strong>
          {atual.collectorNum.length > 0 ? ` · nº ${atual.collectorNum}` : ''}
          {atual.artist !== null ? ` · arte de ${atual.artist}` : ''}
          {atual.promo ? ' · promo' : ''}
          {atual.frameEffects !== null ? ` · ${atual.frameEffects}` : ''}
        </p>
      ) : null}

      {/* `auto-rows-min` não é enfeite: sem ele o grid distribui a altura
          disponível entre as linhas e esmaga cada miniatura numa tira de ~18px,
          em vez de dar a cada uma a altura do seu `aspect-ratio` e rolar. */}
      <div
        aria-busy={estado === 'carregando'}
        className={
          painel
            ? 'grid min-h-0 flex-1 auto-rows-min grid-cols-[repeat(auto-fill,minmax(140px,1fr))] gap-2.5 overflow-y-auto pr-1'
            : 'grid max-h-[260px] auto-rows-min grid-cols-[repeat(auto-fill,minmax(104px,1fr))] gap-2 overflow-y-auto pr-1'
        }
      >
        {opcaoPadrao !== undefined ? (
          <button
            type="button"
            onClick={opcaoPadrao.onEscolher}
            aria-pressed={selecionadaId === null}
            className={classeDoLadrilho(selecionadaId === null)}
          >
            <span className="grid aspect-[626/457] w-full place-items-center px-2 text-center text-[11px] text-ink-muted">
              {opcaoPadrao.rotulo}
            </span>
          </button>
        ) : null}
        {impressoes.map((p) => {
          const ativa = atual !== null && p.printingId === atual.printingId
          return (
            <button
              key={p.printingId}
              type="button"
              onClick={() => {
                setLembrada(p)
                onEscolher(p)
              }}
              title={`${p.setName || p.setCode}${p.artist !== null ? ` — ${p.artist}` : ''}`}
              aria-pressed={ativa}
              className={classeDoLadrilho(ativa)}
            >
              {p.imageArtCrop !== null ? (
                <img
                  src={p.imageArtCrop}
                  alt={`${p.name} — ${p.setName || p.setCode}`}
                  loading="lazy"
                  decoding="async"
                  draggable={false}
                  className="block aspect-[626/457] w-full object-cover"
                />
              ) : (
                <span className="block px-2 py-4 text-[10px] text-ink-faint">sem arte</span>
              )}
              <span className="caps block px-1 py-1 text-[9px] tracking-[0.1em] text-ink-faint">
                {p.setCode}
              </span>
            </button>
          )
        })}
      </div>
    </div>
  )
}

function classeDoLadrilho(ativa: boolean): string {
  return ativa
    ? 'cursor-pointer overflow-hidden rounded-md border-2 border-[#f0b23f] bg-transparent p-0'
    : 'cursor-pointer overflow-hidden rounded-md border border-edge-hair bg-transparent p-0 opacity-80 hover:opacity-100'
}

/** Uma coleção no índice da galeria: código, ano e quantas artes tem lá. */
function ChipDeColecao({
  rotulo,
  titulo,
  ano,
  contagem,
  ativo,
  onClick,
}: {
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
      className={
        ativo
          ? 'shrink-0 cursor-pointer rounded border border-[#f0b23f] bg-[rgba(240,178,63,0.12)] px-1.5 py-1 text-[10px] text-ink-strong'
          : 'shrink-0 cursor-pointer rounded border border-edge-hair bg-transparent px-1.5 py-1 text-[10px] text-ink-muted hover:text-ink-strong'
      }
    >
      <span className="caps tracking-[0.1em]">{rotulo}</span>
      {ano !== null ? <span className="text-ink-faint tabular-nums"> {ano}</span> : null}
      <span className="text-ink-faint tabular-nums"> · {contagem}</span>
    </button>
  )
}
