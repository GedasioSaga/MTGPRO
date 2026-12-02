import { clsx } from 'clsx'
import { useId, useMemo, useState } from 'react'
import type { MouseEvent, ReactElement, ReactNode, RefObject } from 'react'
import { Botao, estiloCascata } from '../../design/moderno'
import type { DeckInfo, FormatInfo } from '../../net/api'
import { useCardArtUrl } from '../card/artLookup'
import { ImportarDoForge } from '../editor/ImportarDoForge'
import { useImportacaoDoForge } from '../editor/useImportacaoDoForge'
import type { Baralho } from '../editor/deckModel'
import { IconeEstrela } from '../editor/icones'
import { ORIGENS_DO_BARALHO, ROTULO_DA_ORIGEM, TITULO_DO_GRUPO, origemDoBaralho, separarPorOrigem } from '../editor/origemDoBaralho'
import { CaixaDeDeck } from '../ui/CaixaDeDeck'
import {
  capaDoDeck,
  fixadosDaGrade,
  linhaDaLegenda,
  metaDaCaixa,
  rotuloDaCaixa,
  rotuloDoMostrar,
  separarPorFormato,
  textoDaGradeVazia,
} from './baralhosDoLobby'
import type { Fixados } from './baralhosDoLobby'
import { formatLabel, tamanhoExigido } from './lobby'
import './gradeDeBaralhos.css'

/**
 * Lembra se o jogador quer ver os baralhos fora do formato. É conveniência
 * deste navegador: sem armazenamento (janela anônima, site bloqueado) a grade
 * só começa escondendo, como na primeira visita.
 */
const CHAVE_MOSTRAR_FORA = 'mtgpro.lobby.mostrarForaDoFormato'

function lerMostrarFora(): boolean {
  try {
    return window.localStorage.getItem(CHAVE_MOSTRAR_FORA) === '1'
  } catch {
    return false
  }
}

function gravarMostrarFora(mostrar: boolean): void {
  try {
    window.localStorage.setItem(CHAVE_MOSTRAR_FORA, mostrar ? '1' : '0')
  } catch {
    // Sem armazenamento a escolha vale só até a tela fechar.
  }
}

/** Passo da primeira caixa na cascata do lobby: depois do topo, formatos, assentos e cabeçalho. */
const PASSO_DA_PRIMEIRA_CAIXA = 5

export interface GradeDeBaralhosProps {
  /** Catálogo e Editor juntos, na ordem da tela. */
  decks: readonly DeckInfo[]
  /** Baralho do Editor por id de lobby: a capa e a estrela vêm dele. */
  baralhosDoEditor: ReadonlyMap<string, Baralho>
  format: FormatInfo
  /** O assento que a grade edita, a partir de 0. */
  assento: number
  /** O baralho que esse assento tem escolhido. */
  escolhido: string
  onEscolher: (deckId: string, evento: MouseEvent<HTMLButtonElement>) => void
  /** A tela acabou de abrir: as caixas entram em cascata. */
  abrindo: boolean
  /** O atalho do estado vazio: monta o baralho que falta. */
  onAbrirEditor: () => void
  /** "Importar do Forge" gravou baralhos: quem tem a lista a relê. */
  onBaralhosImportados: () => void
  /** Os decks de exemplo estão fora da grade (preferência): o estado vazio diz como trazê-los. */
  exemplosOcultos: boolean
  /** O grupo de rádios, para o "Trocar" do assento levar o foco até ele. */
  gradeRef: RefObject<HTMLDivElement | null>
}

/**
 * Os baralhos que o assento pode escolher, em caixas de deck com a arte do
 * comandante (ou da carta de capa).
 *
 * Só aparece o que serve no formato escolhido; o resto fica atrás de "Mostrar
 * N fora do formato", desligado por padrão. O baralho que o assento já tem
 * escolhido nunca some, e o que já estava à vista não sai debaixo do ponteiro
 * no clique seguinte (ver `separarPorFormato` e `fixadosDaGrade`).
 */
export function GradeDeBaralhos({
  decks,
  baralhosDoEditor,
  format,
  assento,
  escolhido,
  onEscolher,
  abrindo,
  onAbrirEditor,
  onBaralhosImportados,
  exemplosOcultos,
  gradeRef,
}: GradeDeBaralhosProps): ReactElement {
  const tituloId = useId()
  const foraId = useId()
  const [mostrarFora, setMostrarFora] = useState(lerMostrarFora)
  const forge = useImportacaoDoForge(onBaralhosImportados)
  // A oferta vale para quem não tem baralho nenhum do Editor; depois de usada
  // fica, para o resumo não sumir junto com o estado vazio.
  const semBaralhoSeu = baralhosDoEditor.size === 0
  const blocoForge =
    semBaralhoSeu || forge.estado.fase !== 'parado' ? (
      <ImportarDoForge
        estado={forge.estado}
        onImportar={forge.importar}
        primario={semBaralhoSeu}
        className="gradeDeBaralhos__forge"
      />
    ) : null
  // Quem fica na grade principal mesmo fora do formato (`fixadosDaGrade`).
  // Ajustado durante o render, o padrão do React para estado que depende do
  // render anterior: sem efeito, a grade nunca pinta um quadro com o fixado
  // fora do lugar.
  const contexto = `${format.slug}|${assento}|${mostrarFora ? 'mostrando' : 'ocultando'}`
  const [fixados, setFixados] = useState<Fixados>(() => ({ contexto, ids: [escolhido] }))
  const fixadosAgora = fixadosDaGrade(fixados, contexto, escolhido, mostrarFora)
  if (fixadosAgora !== fixados) setFixados(fixadosAgora)
  const grade = useMemo(
    () => separarPorFormato(decks, format.slug, fixadosAgora.ids),
    [decks, format.slug, fixadosAgora.ids],
  )
  const nomeDoFormato = formatLabel(format)
  // Decks prontos e médios do EDHREC ficam em grupos próprios, depois dos do
  // jogador (e dos exemplos). Sem nenhum deles, a grade fica sem títulos.
  const grupos = useMemo(
    () => separarPorOrigem(grade.principais, (deck) => baralhosDoEditor.get(deck.id)?.id ?? ''),
    [grade.principais, baralhosDoEditor],
  )
  const comGrupos = grupos.precon.length + grupos.medio.length > 0
  const tituloDosSeus = grupos.seu.every((deck) => deck.origin === 'editor') ? TITULO_DO_GRUPO.seu : 'Seus baralhos e exemplos'
  let passo = PASSO_DA_PRIMEIRA_CAIXA

  const alternarFora = (): void => {
    const proximo = !mostrarFora
    setMostrarFora(proximo)
    gravarMostrarFora(proximo)
  }

  const caixa = (deck: DeckInfo): ReactElement => (
    <CaixaDoLobby
      deck={deck}
      doEditor={baralhosDoEditor.get(deck.id)}
      formatSlug={format.slug}
      escolhido={deck.id === escolhido}
      onEscolher={onEscolher}
    />
  )

  return (
    <section className="gradeDeBaralhos" aria-labelledby={tituloId}>
      {/* Cascata no cabeçalho e em cada caixa, não na seção: fade dentro de
          fade chega embaçado e atrasado. */}
      <div className="gradeDeBaralhos__topo mod-entrada" style={estiloCascata(4)}>
        <h2 id={tituloId} className="gradeDeBaralhos__titulo">
          Baralhos para o Jogador {assento + 1}
        </h2>
        <span className="gradeDeBaralhos__regra">
          {nomeDoFormato} · {tamanhoExigido(format)}
        </span>
      </div>

      {grade.validos === 0 ? (
        <div className="mod-vidro mod-vidro--item gradeDeBaralhos__vazio mod-entrada" style={estiloCascata(5)}>
          <p className="gradeDeBaralhos__vazioTexto">{textoDaGradeVazia(nomeDoFormato, exemplosOcultos)}</p>
          <Botao tamanho="compacto" onClick={onAbrirEditor}>
            Abrir o Editor de Deck
          </Botao>
          {blocoForge}
        </div>
      ) : blocoForge === null ? null : (
        <div className="mod-vidro mod-vidro--item gradeDeBaralhos__vazio">{blocoForge}</div>
      )}

      <div
        ref={gradeRef}
        className="gradeDeBaralhos__grupo"
        role="radiogroup"
        aria-label={`Baralho do jogador ${assento + 1}`}
      >
        {ORIGENS_DO_BARALHO.map((origem) =>
          grupos[origem].length === 0 ? null : (
            <div key={origem} className="gradeDeBaralhos__secao">
              {comGrupos ? (
                <p className="gradeDeBaralhos__foraTitulo">{origem === 'seu' ? tituloDosSeus : TITULO_DO_GRUPO[origem]}</p>
              ) : null}
              <div className="gradeDeBaralhos__grade">
                {grupos[origem].map((deck) => (
                  <EntradaEmCascata key={deck.id} indice={passo++} abrindo={abrindo}>
                    {caixa(deck)}
                  </EntradaEmCascata>
                ))}
              </div>
            </div>
          ),
        )}

        {mostrarFora && grade.foraDoFormato.length > 0 ? (
          <div id={foraId} className="gradeDeBaralhos__fora">
            <p className="gradeDeBaralhos__foraTitulo">Fora do {nomeDoFormato}</p>
            <div className="gradeDeBaralhos__grade">
              {grade.foraDoFormato.map((deck) => (
                <EntradaEmCascata key={deck.id} indice={0} abrindo={false}>
                  {caixa(deck)}
                </EntradaEmCascata>
              ))}
            </div>
          </div>
        ) : null}
      </div>

      {grade.foraDoFormato.length > 0 ? (
        <Botao
          variante="fantasma"
          tamanho="compacto"
          aria-expanded={mostrarFora}
          aria-controls={mostrarFora ? foraId : undefined}
          onClick={alternarFora}
          className="gradeDeBaralhos__mostrar"
        >
          {rotuloDoMostrar(grade.foraDoFormato.length, mostrarFora)}
        </Botao>
      ) : null}
    </section>
  )
}

/**
 * Invólucro de entrada em cascata para cada caixa. O passo é lido só na
 * montagem: caixa que aparece com a tela abrindo entra na vez dela; caixa que
 * aparece depois (troca de formato, "Mostrar", baralho novo) entra sem atraso.
 *
 * A cascata mora numa casca separada da caixa: o `fill-mode` da entrada
 * seguraria `transform: none` e mataria a pressão da caixa se os dois
 * estivessem no mesmo elemento.
 */
function EntradaEmCascata({ indice, abrindo, children }: { indice: number; abrindo: boolean; children: ReactNode }) {
  const [passo] = useState(() => (abrindo ? indice : 0))
  return (
    <div className="gradeDeBaralhos__item mod-entrada" style={estiloCascata(passo)}>
      {children}
    </div>
  )
}

interface CaixaDoLobbyProps {
  deck: DeckInfo
  doEditor: Baralho | undefined
  formatSlug: string
  escolhido: boolean
  onEscolher: (deckId: string, evento: MouseEvent<HTMLButtonElement>) => void
}

/**
 * Uma opção da grade: a caixa de deck comum com o rádio esticado por cima.
 * Enter e Espaço escolhem (é um `button`); Enter na opção já escolhida inicia
 * a partida, pelo atalho do lobby.
 *
 * A arte chega pela URL que o Editor guardou ou, para o catálogo do servidor,
 * pelo nome em lote (`useCardArtUrl`) — enquanto não chega, a frente mostra a
 * inicial do baralho.
 *
 * A legenda embaixo da caixa diz quem comanda e, na segunda linha, a contagem
 * e de onde o baralho veio ("Meu baralho") — ou, fora do formato, o motivo em
 * vermelho (`linhaDaLegenda`). A estrela do Editor aparece no canto dela só
 * como marca: favoritar é coisa do Editor.
 */
function CaixaDoLobby({ deck, doEditor, formatSlug, escolhido, onEscolher }: CaixaDoLobbyProps): ReactElement {
  const metaId = useId()
  const capa = capaDoDeck(deck, doEditor)
  const porNome = useCardArtUrl({ artKey: capa !== null && capa.arte === null ? capa.nome : null, name: null })
  const arte = capa?.arte ?? porNome
  const meta = metaDaCaixa(deck, formatSlug)
  const origem = ROTULO_DA_ORIGEM[origemDoBaralho(doEditor?.id ?? '')]
  const linha = linhaDaLegenda(meta, deck.origin, origem)
  const favorito = doEditor?.favorito === true

  return (
    <CaixaDeDeck
      elemento="div"
      nomeComoTitulo={false}
      nome={deck.name}
      arte={arte}
      dicaDaArte={capa === null ? undefined : `Capa: ${capa.nome}`}
      cores={deck.colorIdentity ?? []}
      realce={escolhido}
      selo="escolhido"
      fora={!meta.legal}
      className="caixaLobby"
      naLegenda={
        favorito ? (
          <span className="caixaLobby__favorito" title="Favorito" aria-hidden="true">
            <IconeEstrela cheia />
          </span>
        ) : null
      }
      metaId={metaId}
      meta={
        <>
          {meta.comandante !== null ? (
            <span className="caixaLobby__comandante">
              <span className="caixaLobby__rotulo">Comandante </span>
              {meta.comandante}
            </span>
          ) : null}
          {linha !== '' ? (
            <span className={clsx('caixa__linha', !meta.legal && 'caixaLobby__linha--fora')}>{linha}</span>
          ) : null}
        </>
      }
      acao={
        <button
          type="button"
          role="radio"
          aria-checked={escolhido}
          aria-label={rotuloDaCaixa(deck, favorito, origem)}
          aria-describedby={metaId}
          title={meta.legal ? undefined : meta.motivos}
          className="caixa__acao"
          onClick={(evento) => onEscolher(deck.id, evento)}
        />
      }
    />
  )
}
