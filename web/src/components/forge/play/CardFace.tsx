/**
 * A carta em jogo, de verdade: a imagem impressa do Scryfall (`card/cardImage.ts`)
 * com as camadas de jogo — virada, P/T quando modificado, dano marcado,
 * contadores, enjoo de invocação, realce de "jogável" — desenhadas por cima,
 * como o Forge desktop faz (`CardPanel.java`).
 *
 * Compartilhado por CAMPO (`CardPanel.tsx`) e MÃO (`Hand.tsx`, import
 * cruzado de propósito — as duas telas precisam da MESMA lógica de imagem +
 * camadas, e duplicá-la seria a mesma regra escrita duas vezes) e pelos
 * painéis que mostram carta (`CardPicturePanel`, `StackPanel`, `LogPanel`).
 * Mora em `forge/play/` porque `CardPanel` é o consumidor mais completo
 * (todas as camadas fazem sentido ali); os demais usam um subconjunto que já
 * é `null`/vazio nos campos que não se aplicam à zona deles.
 *
 * Enquanto a URL não resolve (`useCardImageUrl`, ainda em lote), OU a imagem
 * ainda não baixou, OU a URL não tem a forma de CDN de carta do Scryfall
 * (arte local, ou o último recurso por nome exato — ver `cardImage.ts`), o
 * fallback é a carta MONTADA de sempre (`card/Card.tsx`, que também decide o
 * verso quando a carta está oculta) — nunca há buraco. Assim que a imagem
 * termina de baixar, ela assume e o fallback desmonta. Com a impressa a
 * caminho, o fallback vem sem a foto do recorte: uma imagem por carta, não
 * duas disputando a banda (`imagemDaFace.ts`).
 *
 * O hover-zoom (`CardDetail`, o popup que `Card.tsx` abre sozinho) migra pra
 * cá: o fallback interno recebe `detailOnHover={false}` sempre, porque dois
 * gatilhos de popup no mesmo ponteiro (o de `Card` por dentro e um daqui por
 * fora) abririam dois popups ao mesmo tempo. Este componente é o único dono
 * do hover-zoom agora, em qualquer dos dois estados (fallback ou imagem).
 */
import { memo, useEffect, useMemo, useRef, useState } from 'react'
import type { CSSProperties, KeyboardEvent, MouseEvent, PointerEvent, ReactElement } from 'react'
import clsx from 'clsx'
import type { CardView } from '../../../types/protocol'
import { initialsOf } from '../../board/boardVisuals'
import { CamadaFoil } from '../../card/CamadaFoil'
import { Card } from '../../card/Card'
import { CardDetail } from '../../card/CardDetail'
import { comFaceReal } from '../../card/duasFaces'
import { MarcaDoMarcador } from '../../card/MarcaDoMarcador'
import { useCardImageUrl } from '../../card/cardImage'
import { useVisualDaCarta } from '../../card/useVisualDaCarta'
import { counterBadges, ptDisplay } from '../../card/cardVisuals'
import { keywordBadges } from '../../card/palavrasChave'
import { ligarCompassoDaAura } from './compassoDaAura'
import { carregamentoDaImpressa, cartaDoReserva, estadoDaImagem, reservaDaFace } from './imagemDaFace'
import { abrirMenuDeInformacao } from './menuDeInformacaoAberto'
import { descricaoDosMarcadores, seloDoPt } from './selosDaCarta'
import { TrilhoDePalavrasChave } from './TrilhoDePalavrasChave'
import type { CardSize, CounterBadge, PtDisplay } from '../../card/cardVisuals'
import type { EstadoDaImagem, ImagemGuardada } from './imagemDaFace'
import './play.css'

/**
 * Sobrevive à desmontagem: uma carta que sai e volta pra tela (reflow do
 * empacotador, troca de aba) não deve recomeçar o carregamento do zero.
 * Cache próprio, não o de `card/CardArt.tsx` — aquele é privado ao módulo
 * dele e guarda outra URL (a arte recortada, não a carta inteira).
 */
const RESOLVED = new Map<string, EstadoDaImagem>()

/** Nenhuma URL vista ainda: `estadoDaImagem` parte daqui para a URL atual
 *  (o desfecho já conhecido em `RESOLVED`, ou `'loading'`). */
const NENHUMA_IMAGEM: ImagemGuardada = { url: null, estado: 'failed' }

// A aura de jogável (`.forgePlayable`) é desta carta: onde quer que ela
// apareça (mão, campo, janela de zona), respira no mesmo compasso. Uma vez
// por documento, no carregar do módulo, e não um efeito por carta na mesa.
ligarCompassoDaAura()

export interface CardFaceProps {
  card: CardView
  size: CardSize
  /** Preenche o contêiner do pai em vez da largura nominal do tamanho — mesmo contrato de `Card`. */
  fill?: boolean
  /** Painel de zoom ao passar o mouse (`CardDetail`). Mesmo contrato de
   *  `Card`; desligue em telas que já têm outro hover cuidando disso (a mão
   *  alimenta os painéis do dock via `onFocus`, não este popup). */
  detailOnHover?: boolean
  className?: string
  style?: CSSProperties
  interactive?: boolean
  /** `comShift`: o Shift estava apertado no clique (ou no Enter/Espaço). */
  onSelect?: (comShift?: boolean) => void
  /** Nome do hospedeiro quando esta carta é desenhada presa a ele no campo
   *  (`CardPanel.tsx`, `PlacedCard.hospedeiro`). Só entra no rótulo
   *  acessível: na tela, a escada atrás da criatura já diz isso. */
  anexoDe?: string
  /** Largura da carta na mesa (px), quando o campo a decide (`CardPanel`):
   *  em carta pequena o selo de P/T mostra só o atual (`seloDePt.ts`). */
  larguraNaMesa?: number
  /** Já escolhida na pergunta em aberto (`escolhaMultipla.ts`): 0 = check,
   *  n >= 1 = número de ordem. `undefined`: não escolhida. */
  marca?: number
  /** O gesto do clique, quando ele não é o de sempre ("descartar Swiftfoot
   *  Boots"): vira o rótulo acessível no lugar da descrição da carta. */
  rotuloAcessivel?: string
  /** Coluna de ícones de palavra-chave na borda direita. Só o campo liga, e
   *  só na carta da frente da pilha (`CardPanel.tsx`); exige `larguraNaMesa`. */
  mostrarPalavrasChave?: boolean
  /** Carta sempre à vista (mão, campo): a impressa é pedida já e com
   *  prioridade alta, sem esperar o lazy loading. Listas e painéis, não. */
  eager?: boolean
  /** Nome do dono quando não é ele quem controla a carta (Treachery): ganha o
   *  selo com as iniciais dele. Quem chama decide (`card/donoDaCarta.ts`,
   *  `nomeDoSeloDeDono`); `undefined`, sem selo. */
  nomeDoDono?: string
  /** Marcadores, P/T e escolha. O campo desliga nas cartas de trás da pilha
   *  (`selosDaCarta.ts::desenhaSelos`); o resto das telas deixa ligado. */
  mostrarSelos?: boolean
  /** A escolha feita ao entrar, curta ("Myr"), no selo do meio da carta. Só o
   *  campo passa (`selosDaCarta.ts::seloDaEscolha`); `undefined`, sem selo. */
  escolha?: string
  /** A mesma escolha por extenso ("Tipo escolhido: Myr"), no rótulo acessível. */
  descricaoDaEscolha?: string
}

/**
 * `React.memo` com o comparador PADRÃO (raso), de propósito — é o caso
 * crítico do defeito medido (uma instância por carta, custo de estilo alto,
 * até dezenas na mesa ao mesmo tempo). Um comparador próprio faria igualdade
 * PROFUNDA de `card` para compensar props instáveis, e isso é a armadilha:
 * comparar campo a campo custa tanto quanto o hover que se quer evitar —
 * escala com o tamanho de `CardView`, por carta, a cada quadro.
 *
 * O que faz a comparação rasa bastar é a REFERÊNCIA de `card` já vir estável:
 * `matchState.ts::stableCard` devolve o mesmo objeto de quadro em quadro
 * enquanto o conteúdo da carta não muda, então "carta igual" e "mesma
 * referência" já são a mesma pergunta antes de chegar aqui. O único prop de
 * objeto além de `card` é `style`; `CardPanel.tsx` memoiza esse valor por
 * `rect.w`, então também chega estável. O resto (`size`, `fill`,
 * `detailOnHover`, `className`, `interactive`) são primitivos — comparação
 * por valor já é o que `Object.is` faz.
 */
export const CardFace = memo(function CardFace({
  card: recebida,
  size,
  fill = false,
  detailOnHover = true,
  className,
  style,
  interactive = false,
  onSelect,
  anexoDe,
  larguraNaMesa,
  marca,
  rotuloAcessivel,
  mostrarPalavrasChave = false,
  eager = false,
  nomeDoDono,
  mostrarSelos = true,
  escolha,
  descricaoDaEscolha,
}: CardFaceProps): ReactElement {
  // Virada para baixo que o observador pode olhar (o próprio morph): desenha a
  // face real; o selo "Virada" da mesa (`estadoNaMesa.ts`) diz que os outros
  // não a veem. Sem face real, a mesma referência (`duasFaces.ts`).
  const card = useMemo(() => comFaceReal(recebida), [recebida])
  const naReserva = useMemo(() => cartaDoReserva(card), [card])
  // Arte e acabamento que o jogador escolheu no Editor, só nas cartas DELE
  // (`card/visualNaMesa.ts`). A arte escolhida vence a do catálogo: o foil
  // pertence à impressão, e um galaxy foil com a arte de outra coleção seria
  // uma carta que não existe.
  const visual = useVisualDaCarta(card)
  const imagemDoCatalogo = useCardImageUrl(card)
  const imageUrl = visual?.imagem ?? imagemDoCatalogo
  const acabamento = visual?.acabamento ?? null
  // O estado guarda a URL a que se refere e é lido pela URL atual, sem efeito
  // de reset: na volta do lote (URL null -> impressa) o primeiro render já
  // sabe que a impressa está a caminho, e o fallback não pede o recorte.
  const [guardada, setGuardada] = useState<ImagemGuardada>(NENHUMA_IMAGEM)
  const state = estadoDaImagem(guardada, imageUrl, RESOLVED)
  const imgRef = useRef<HTMLImageElement | null>(null)
  const rootRef = useRef<HTMLDivElement | null>(null)
  const [anchor, setAnchor] = useState<DOMRect | null>(null)

  // Imagem servida do cache do browser termina antes de o React ligar o
  // `onLoad` — mesma checagem de `card/CardArt.tsx`; sem ela a carta ficaria
  // presa no fallback pra sempre mesmo já tendo a imagem pronta.
  useEffect(() => {
    if (imageUrl === null) return
    const img = imgRef.current
    if (img !== null && img.complete && img.naturalWidth > 0) {
      RESOLVED.set(imageUrl, 'ready')
      setGuardada({ url: imageUrl, estado: 'ready' })
    }
  }, [imageUrl])

  // Carta oculta: `Card` já resolve pra `CardBack` sozinha (`card/Card.tsx`,
  // `hidden = !revealed || card.faceDown || card.name === null`) e não liga
  // nenhum dos dois hovers (zoom nem clique) nesse caminho. Delegar 100% a
  // ela aqui, ANTES de qualquer camada de imagem/overlay, é o que preserva
  // esse comportamento sem reescrevê-lo — `artKey`/`name` já chegam `null`
  // do motor pra objeto oculto (`artLookup.ts`), então `imageUrl` acima já
  // teria vindo `null` mesmo sem este atalho; o atalho existe pelo hover, não
  // pela imagem.
  if (card.faceDown || card.name === null) {
    return (
      <Card
        card={card}
        size={size}
        fill={fill}
        detailOnHover={detailOnHover}
        className={className}
        style={style}
        interactive={interactive}
        onSelect={onSelect}
      />
    )
  }

  const ready = state === 'ready'
  const reserva = reservaDaFace(imageUrl, state)
  const carregamento = carregamentoDaImpressa(eager)
  const pt = ptDisplay(card)
  const counters = counterBadges(card)
  // Quando o selo de P/T aparece, e com que cor: `selosDaCarta.ts`.
  const seloPt = seloDoPt(card, larguraNaMesa)
  const desenhaBase = ready && mostrarSelos && (counters.length > 0 || seloPt !== null)
  const clickable = interactive || onSelect !== undefined
  const showDetail = detailOnHover && size !== 'large'

  /**
   * Botão direito: o menu de informação da carta (`MenuDeInformacao.tsx`) no
   * lugar do menu do navegador. `ponto` nulo quando o evento veio do teclado
   * (o Chromium manda `contextmenu` no Shift+F10 e na tecla Menu): sem o
   * ponteiro em cima da carta, o menu abre colado nela.
   */
  function abrirMenu(event: MouseEvent<HTMLDivElement>): void {
    const raiz = rootRef.current
    if (raiz === null) return
    event.preventDefault()
    // O zoom de hover e o menu disputariam o mesmo canto da carta.
    closeDetail()
    const ponto = raiz.matches(':hover') ? { x: event.clientX, y: event.clientY } : null
    abrirMenuDeInformacao(card, raiz, ponto)
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    // Também pelo `keydown`: nem todo teclado faz o navegador mandar o
    // `contextmenu`. Se ele mandar mesmo assim, reabre no mesmo lugar.
    if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
      event.preventDefault()
      closeDetail()
      abrirMenuDeInformacao(card, event.currentTarget, null)
      return
    }
    if (onSelect === undefined) return
    if (event.key !== 'Enter' && event.key !== ' ') return
    event.preventDefault()
    onSelect(event.shiftKey)
  }

  function openDetail(event: PointerEvent<HTMLDivElement>): void {
    if (!showDetail || event.pointerType === 'touch') return
    setAnchor(rootRef.current?.getBoundingClientRect() ?? null)
  }

  function closeDetail(): void {
    setAnchor(null)
  }

  return (
    <div
      ref={rootRef}
      className={clsx(
        'forgeCardFace',
        fill && 'forgeCardFace--fill',
        card.tapped && 'forgeCardFace--tapped',
        clickable && 'forgeCardFace--interactive',
        marca !== undefined && 'forgeCardFace--escolhida',
        // O hover/foco desta raiz solta o brilho, que fica parado no resto
        // do tempo (`card/foil.css`): velocidade na mesa vem antes do enfeite.
        acabamento !== null && 'foil-gatilho',
        className,
      )}
      style={style}
      role={clickable ? 'button' : 'img'}
      tabIndex={clickable ? 0 : undefined}
      aria-label={
        rotuloAcessivel === undefined
          ? describeCardFace(card, pt, counters, anexoDe, marca, nomeDoDono, descricaoDaEscolha)
          : marca === undefined
            ? rotuloAcessivel
            : `${rotuloAcessivel}, marcada`
      }
      onClick={onSelect === undefined ? undefined : (event) => onSelect(event.shiftKey)}
      onKeyDown={handleKeyDown}
      onContextMenu={abrirMenu}
      onPointerEnter={openDetail}
      onPointerLeave={closeDetail}
    >
      {/* Impressa e reserva giram na MESMA camada: a carta sem imagem impressa
          vira com o pivô e o tamanho da impressa, nunca num padrão próprio. */}
      <div className="forgeCardFace__tilt">
        {reserva !== 'nenhum' ? (
          <div className="forgeCardFace__fallback" aria-hidden="true">
            <Card card={naReserva} size={size} fill detailOnHover={false} semFoto={reserva === 'semFoto'} />
          </div>
        ) : null}

        {imageUrl !== null ? (
          <>
            <img
              ref={imgRef}
              className={clsx('forgeCardFace__img', ready && 'forgeCardFace__img--ready')}
              src={imageUrl}
              alt=""
              aria-hidden="true"
              loading={carregamento.loading}
              fetchPriority={carregamento.fetchPriority}
              decoding="async"
              draggable={false}
              onLoad={() => {
                RESOLVED.set(imageUrl, 'ready')
                setGuardada({ url: imageUrl, estado: 'ready' })
              }}
              onError={() => {
                RESOLVED.set(imageUrl, 'failed')
                setGuardada({ url: imageUrl, estado: 'failed' })
              }}
            />
            {/* Dentro da camada que gira: carta virada leva o brilho junto. */}
            <CamadaFoil acabamento={acabamento} contexto="mesa" />
          </>
        ) : null}
      </div>

      {ready && card.summoningSick ? (
        <span className="forgeCardFace__sickWash" aria-hidden="true" />
      ) : null}

      {/* A faixa de baixo: P/T no canto direito, marcadores no esquerdo. Na
          carta estreita os marcadores sobem uma linha em vez de cobrir o P/T
          (`play.css`, `.forgeCardFace__base`). */}
      {desenhaBase ? (
        <div className="forgeCardFace__base" aria-hidden="true">
          {seloPt !== null ? (
            <div className={clsx('forgeCardFace__pt', seloPt.realce !== null && `forgeCardFace__pt--${seloPt.realce}`)}>
              {/* O impresso, pequeno e riscado, antes do atual: "era 1/2, agora
                  4/3" se lê da esquerda para a direita, sem legenda. */}
              {seloPt.impresso !== null ? <span className="forgeCardFace__ptBase">{seloPt.impresso}</span> : null}
              <span className={clsx(seloPt.tomPoder !== null && `forgeCardFace__pt--${seloPt.tomPoder}`)}>
                {seloPt.poder}
              </span>
              <span>/</span>
              <span className={clsx(seloPt.tomResistencia !== null && `forgeCardFace__pt--${seloPt.tomResistencia}`)}>
                {seloPt.resistencia}
              </span>
            </div>
          ) : null}
          {counters.length > 0 ? (
            <div className="forgeCardFace__counters">
              {counters.map((badge) => (
                <span
                  key={badge.kind}
                  className={`forgeCardFace__counter forgeCardFace__counter--${badge.tone}`}
                >
                  <MarcaDoMarcador badge={badge} className="forgeCardFace__counterIcon" />
                  {/* Elemento próprio: a sigla de texto (marcador sem ícone) e o
                      número seriam um texto só no flex, sem o respiro do `gap`. */}
                  <span>{badge.count}</span>
                </span>
              ))}
            </div>
          ) : null}
        </div>
      ) : null}

      {/* Fora de `ready`, como o selo de dono: a carta montada do fallback não
          desenha escolha nenhuma. */}
      {mostrarSelos && escolha !== undefined ? (
        <span className="forgeCardFace__escolha" aria-hidden="true">
          {escolha}
        </span>
      ) : null}

      {/* Depois da imagem pronta, como os marcadores e o P/T: enquanto a
          carta montada está no lugar, ela desenha os próprios badges. */}
      {ready && mostrarPalavrasChave && larguraNaMesa !== undefined && card.zone === 'Battlefield' ? (
        <TrilhoDePalavrasChave keywords={card.keywords} largura={larguraNaMesa} />
      ) : null}

      {card.zone === 'Battlefield' && card.blocking.length > 0 ? (
        <span className="forgeCombatBadge forgeCombatBadge--block" aria-hidden="true">
          <IconeEscudo />
        </span>
      ) : card.zone === 'Battlefield' && card.attacking !== null ? (
        <span className="forgeCombatBadge forgeCombatBadge--attack" aria-hidden="true">
          <IconeEspadas />
        </span>
      ) : null}

      {/* Fora de `ready`, como a marca de combate: a carta montada do
          fallback não desenha selo de dono nenhum. As iniciais são as do
          retrato do dono no campo dele (`avatarIdentity.ts`). */}
      {nomeDoDono !== undefined ? (
        <span className="forgeCardFace__dono" aria-hidden="true">
          {initialsOf(nomeDoDono)}
        </span>
      ) : null}

      {/* Escolhida: número da ordem quando a ordem conta (alvos), check
          quando não conta. Mora na raiz, fora do giro: fica de pé. */}
      {marca !== undefined ? (
        <span className="forgeCardFace__marca" aria-hidden="true">
          {marca > 0 ? marca : <IconeCheck />}
        </span>
      ) : null}

      {anchor !== null ? <CardDetail card={card} anchor={anchor} /> : null}
    </div>
  )
})

function IconeCheck(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="3.2" strokeLinecap="round" strokeLinejoin="round">
      <polyline points="20 6 9 17 4 12" />
    </svg>
  )
}

// Marca de combate na própria carta: a seta diz QUEM, a marca diz QUE a carta
// está no combate, mesmo quando a seta passa por trás de outra carta. Antes
// nada na carta mudava ao bloquear (relato jogando, 11/10/2026).
function IconeEscudo(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z" />
    </svg>
  )
}

// Exportado: o selo de atacantes do defensor escolhido (retrato e
// planeswalker) usa o mesmo desenho da marca de quem ataca.
export function IconeEspadas(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
      <polyline points="14.5 17.5 3 6 3 3 6 3 17.5 14.5" />
      <line x1="13" x2="19" y1="19" y2="13" />
      <line x1="16" x2="20" y1="16" y2="20" />
      <line x1="19" x2="21" y1="21" y2="19" />
      <polyline points="14.5 6.5 18 3 21 3 21 6 17.5 9.5" />
      <line x1="5" x2="9" y1="14" y2="18" />
      <line x1="7" x2="4" y1="17" y2="20" />
      <line x1="3" x2="5" y1="19" y2="21" />
    </svg>
  )
}

/**
 * Rótulo acessível da carta. Réplica compacta de `describe()` em
 * `card/Card.tsx` (não exportada de lá, e este componente não pode editar
 * aquele arquivo) — mesmo conteúdo, texto próprio.
 */
function describeCardFace(
  card: CardView,
  pt: PtDisplay | null,
  counters: readonly CounterBadge[],
  anexoDe?: string,
  marca?: number,
  nomeDoDono?: string,
  descricaoDaEscolha?: string,
): string {
  const parts: string[] = [card.name ?? 'carta']
  if (marca !== undefined) parts.push(marca > 0 ? `escolhida, ${marca}ª` : 'escolhida')
  if (card.isCommander) parts.push('comandante')
  if (nomeDoDono !== undefined) parts.push(`dono: ${nomeDoDono}`)
  if (card.manaCost) parts.push(card.manaCost)
  if (card.typeLine) parts.push(card.typeLine)
  if (anexoDe !== undefined) parts.push(`presa a ${anexoDe}`)
  if (pt !== null) {
    parts.push(pt.printed !== null ? `${pt.power}/${pt.toughness} (impresso ${pt.printed})` : `${pt.power}/${pt.toughness}`)
    if (pt.damage > 0) parts.push(`${pt.damage} de dano marcado`)
  }
  // Os selos de marcadores e de escolha são mudos: o que eles mostram é dito aqui.
  const marcadores = descricaoDosMarcadores(counters)
  if (marcadores !== null) parts.push(marcadores)
  if (descricaoDaEscolha !== undefined) parts.push(descricaoDaEscolha)
  // As mesmas da coluna de ícones, na mesma ordem (lembrado por array, não recalcula).
  for (const badge of keywordBadges(card.keywords)) parts.push(badge.label.toLowerCase())
  if (card.attachments.length > 0) {
    parts.push(card.attachments.length === 1 ? '1 anexo' : `${card.attachments.length} anexos`)
  }
  if (card.tapped) parts.push('virada')
  if (card.summoningSick) parts.push('com enjoo de invocação')
  if (card.attacking !== null) parts.push('atacando')
  if (card.blocking.length > 0) parts.push('bloqueando')
  return parts.join(', ')
}
