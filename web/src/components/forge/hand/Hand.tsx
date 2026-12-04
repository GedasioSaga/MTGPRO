import { memo, useCallback, useEffect, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { clsx } from 'clsx'
import { AnimatePresence, motion } from 'motion/react'
import { useMovimentoReduzido } from '../../../design/moderno'
import type { CardView, ChoiceOption, ObjectId } from '../../../types/protocol'
import { soltarFocoDe } from '../focusStore'
import { DURACAO_MESA_S, EASE_MESA, transformDaMao } from '../movimentoMesa'
import { CardFace } from '../play/CardFace'
import { MenuDeDesempate } from '../play/MenuDeDesempate'
import type { Rect } from '../types'
import { packHand } from './handArea'
import { rotuloDaAcaoNaMao, textoDaFaixa } from '../input/escolhaMultipla'
import type { PerguntaDaMao } from '../input/escolhaMultipla'
import './hand.css'

export interface HandProps {
  /** As cartas da mão, na ordem em que o motor manda — vira a ordem de coluna. */
  cards: readonly CardView[]
  /** Área útil da célula do dock (`HAND_n`), já resolvida em pixels. */
  width: number
  height: number
  /**
   * `HandArea.java:64-67` — passar o mouse sobre uma carta troca a carta em
   * foco da tela (alimenta os painéis Card Detail e Card Picture). NÃO existe
   * zoom-on-hover aqui — isso é o que `detailOnHover={false}` desliga abaixo.
   */
  onFocus: (card: CardView | null) => void
  /** Objeto → opções da pergunta em aberto que o tocam (`ForgeMatch`,
   *  `linkChoiceToObjects`). `undefined` fora de uma pergunta. */
  choiceLinks?: ReadonlyMap<ObjectId, ChoiceOption[]>
  /** Carta com o menuzinho de desempate aberto — no máximo uma na mesa. */
  pickerCardId?: ObjectId | null
  /** Resposta a um clique numa carta jogável. */
  onCardChoice?: (card: CardView, options: ChoiceOption[]) => void
  /** Fecha o menuzinho de desempate (Esc ou clique fora dele). */
  onFecharPicker?: () => void
  /** Cartas já escolhidas na pergunta em aberto (`escolhaMultipla.ts`): 0 = check, n = ordem. */
  marcas?: ReadonlyMap<ObjectId, number>
  /**
   * A pergunta em aberto TIRA carta da mão (descartar, exilar, pôr no
   * grimório): faixa no topo, tom de perigo e o rótulo "descartar X" em cada
   * carta. Relato de 01/12/2026: a mão parecia a de sempre, e o clique nas
   * Boots descartou em vez de conjurar.
   */
  tiraDaMao?: PerguntaDaMao | null
  /** Pedindo uma carta só, a que o clique marcou e o Prompt ainda vai confirmar. */
  marcadaNaMao?: ObjectId | null
}

/** Altura da faixa da pergunta que tira da mão (px); as cartas descem por ela. */
const ALTURA_DA_FAIXA = 30

/** "Descartar Swiftfoot Boots" → "descartar Swiftfoot Boots": o verbo, não o nome. */
function minusculaNoInicio(texto: string): string {
  return texto.charAt(0).toLowerCase() + texto.slice(1)
}

/**
 * Entrada e reflow: carta comprada desliza da direita, e carta que muda de
 * lugar desliza até o lugar novo.
 *
 * Uma curva só para os dois porque desde que a posição passou a ir por
 * `transform` (ver o comentário grande em `style`, abaixo) os dois são o MESMO
 * movimento — uma interpolação até o valor que o empacotador calculou. A
 * curva e o teto são os da mesa (`movimentoMesa.ts`): 180 ms, saída forte.
 */
const SLIDE_TRANSITION = { duration: DURACAO_MESA_S, ease: EASE_MESA }
/** Carta jogada: sobe em direção ao campo, com fade — mais rápida que a entrada. */
const PLAY_TRANSITION = { duration: 0.15, ease: EASE_MESA }
const INSTANT = { duration: 0 }

/** Fecho que não fecha nada: o padrão quando o dono não passa `onFecharPicker`. */
function semFechar(): void {}

/**
 * A mão do jogador — porta visual de `HandArea`/`VHand` (Forge desktop).
 *
 * NÃO é leque: `handArea.ts` empacota em coluna reta, de cima para baixo (ver
 * o comentário lá para a justificativa). Este componente só aplica a posição
 * que o empacotador calculou e anima as transições — comprar, jogar, reflow e
 * hover — que são a única diferença deliberada em relação ao Forge original.
 *
 * `React.memo` de comparador padrão — mesma lógica de `PlayArea.tsx`: o
 * defeito medido é a mão redesenhando 25 vezes por segundo parada, e a saída
 * é `cards` chegar estável (`matchState.ts::stableList`), não comparar
 * conteúdo aqui por carta a cada quadro.
 */
export const Hand = memo(function Hand({
  cards,
  width,
  height,
  onFocus,
  choiceLinks,
  pickerCardId = null,
  onCardChoice,
  onFecharPicker = semFechar,
  marcas,
  tiraDaMao = null,
  marcadaNaMao = null,
}: HandProps): ReactElement {
  // Sistema OU preferência "Movimento: Reduzido" (o hook do motion só via o sistema).
  const reduceMotion = useMovimentoReduzido()
  const [hoveredId, setHoveredId] = useState<number | null>(null)
  // A faixa ocupa o topo e as cartas encolhem para caber embaixo dela: por
  // cima, ela tamparia o nome, que é o que se lê para escolher.
  const faixa = tiraDaMao === null ? 0 : Math.min(ALTURA_DA_FAIXA, Math.floor(height / 4))
  const { placed } = packHand({ cards, width, height: height - faixa })

  // Identidade estável: o hover muda `hoveredId` e re-renderiza a mão, e um
  // handler novo por render invalidava o memo de TODAS as cartas a cada
  // passada do mouse (revisão R2, `Hand.tsx:94`).
  const handleEnter = useCallback(
    (card: CardView) => {
      setHoveredId(card.id)
      onFocus(card)
    },
    [onFocus],
  )
  const handleLeave = useCallback(() => {
    setHoveredId(null)
    onFocus(null)
  }, [onFocus])

  return (
    <div
      className={clsx('forge-hand', tiraDaMao !== null && 'forge-hand--perigo')}
      style={{ width, height }}
      role="group"
      aria-label="Mão"
    >
      {tiraDaMao !== null ? (
        <div className="forge-hand__faixa" role="status" style={{ height: faixa }}>
          <strong className="forge-hand__faixaTexto">{textoDaFaixa(tiraDaMao)}</strong>
          <span className="forge-hand__faixaDica">
            {tiraDaMao.umaSo
              ? marcadaNaMao === null
                ? 'O clique só marca. Nada sai da mão até você confirmar no painel.'
                : 'Confirme no painel, ou clique em outra para trocar.'
              : 'Cada clique marca ou desmarca.'}
          </span>
        </div>
      ) : null}
      <div className="forge-hand__palco" style={{ top: faixa, width, height: height - faixa }}>
      <AnimatePresence initial={false}>
        {placed.map(({ card, rect, order }) => (
          <CartaDaMao
            key={card.id}
            card={card}
            rect={rect}
            order={order}
            hovered={hoveredId === card.id}
            reduceMotion={reduceMotion}
            opcoes={choiceLinks?.get(card.id)}
            pickerAberto={pickerCardId === card.id}
            onEnter={handleEnter}
            onLeave={handleLeave}
            onCardChoice={onCardChoice}
            onFecharPicker={onFecharPicker}
            marca={marcas?.get(card.id)}
            rotulo={
              tiraDaMao !== null && tiraDaMao.opcoes.has(card.id)
                ? minusculaNoInicio(rotuloDaAcaoNaMao(tiraDaMao, card.name ?? 'carta'))
                : undefined
            }
          />
        ))}
      </AnimatePresence>
      </div>
    </div>
  )
})

interface CartaDaMaoProps {
  card: CardView
  rect: Rect
  order: number
  hovered: boolean
  reduceMotion: boolean
  /** As opções que tocam esta carta (`choiceLinks.get(id)`): mesma referência enquanto o mapa não muda. */
  opcoes: ChoiceOption[] | undefined
  pickerAberto: boolean
  onEnter: (card: CardView) => void
  onLeave: () => void
  onCardChoice: ((card: CardView, options: ChoiceOption[]) => void) | undefined
  onFecharPicker: () => void
  marca: number | undefined
  /** O gesto do clique, para leitor de tela ("descartar Swiftfoot Boots"). */
  rotulo: string | undefined
}

/** Uma vaga da mão. Componente próprio para o `handleSelect` ter identidade estável por carta. */
const CartaDaMao = memo(function CartaDaMao({
  card,
  rect,
  order,
  hovered,
  reduceMotion,
  opcoes,
  pickerAberto,
  onEnter,
  onLeave,
  onCardChoice,
  onFecharPicker,
  marca,
  rotulo,
}: CartaDaMaoProps): ReactElement {
  const cartaRef = useRef<HTMLDivElement | null>(null)
  const playable = opcoes !== undefined && opcoes.length > 0
  const showPicker = pickerAberto && opcoes !== undefined && opcoes.length > 1

  const handleSelect = useCallback(() => {
    if (opcoes === undefined || opcoes.length === 0) return
    onCardChoice?.(card, opcoes)
  }, [card, opcoes, onCardChoice])

  const escolherDoMenu = useCallback((opcao: ChoiceOption) => onCardChoice?.(card, [opcao]), [card, onCardChoice])

  // Carta jogada sai da mão com o ponteiro em cima: o `pointerleave` não
  // chega, e o painel de detalhe ficaria preso nela.
  useEffect(() => () => soltarFocoDe(card.id), [card.id])

  // `Card` não expõe `title`/passthrough de `aria-label` (o dela já é fixo,
  // descrevendo a carta em si) — a dica de clique fica no wrapper: hover
  // mostra o rótulo da opção em vez do jogador ter que adivinhar.
  const pickTitle = !playable
    ? undefined
    : opcoes.length === 1
      ? opcoes[0].label
      : `Escolher: ${opcoes.map((option) => option.label).join(' / ')}`

  return (
    <motion.div
      className="forge-hand__slot"
      style={{
        // Âncora em zero: a POSIÇÃO vai por `transform` no `animate`
        // abaixo, não por `left`/`top`.
        //
        // Antes ia pelos dois: `left`/`top` posicionava e `layout` do
        // motion animava a mudança. Mas `layout` é FLIP — ele MEDE cada
        // elemento antes e depois de todo render para descobrir para
        // onde ele foi. Medido: com as animações ligadas o quadro
        // mediano ia a 14ms e 310ms de thread bloqueada; com elas
        // desligadas, 8,4ms e 67ms. O grosso era essa medição.
        //
        // E ela era desnecessária: `handArea.ts` JÁ calcula a posição
        // exata de cada carta. Não é preciso medir para descobrir o que
        // já se sabe — basta animar até lá, como `play/CardPanel.tsx`
        // sempre fez. Mesma animação, sem o custo.
        left: 0,
        top: 0,
        width: rect.w,
        height: rect.h,
        // Cartas mais abaixo na coluna (ou em coluna mais à direita)
        // desenham por cima das anteriores — mesmo sentido do zOrder
        // decrescente de `CardArea.java:161-176`. O hover fura essa
        // ordem para trazer a carta apontada para a frente das vizinhas.
        zIndex: hovered ? 999 : order,
      }}
      // Carta comprada entra deslizando da direita, de onde fica a
      // biblioteca; o `+72` é sobre a posição final dela. Posição e
      // giro numa string `transform` só (acelerada no compositor —
      // ver `movimentoMesa.ts`), nunca `x`/`y`/`rotate` soltos.
      initial={reduceMotion ? false : { opacity: 0, transform: transformDaMao(rect.x + 72, rect.y, 6) }}
      animate={{ opacity: 1, transform: transformDaMao(rect.x, rect.y, 0) }}
      exit={
        reduceMotion
          ? { opacity: 0 }
          : { opacity: 0, transform: transformDaMao(rect.x, rect.y - 56, 0), transition: PLAY_TRANSITION }
      }
      transition={reduceMotion ? INSTANT : SLIDE_TRANSITION}
    >
      <div
        ref={cartaRef}
        className={clsx(
          'forge-hand__card',
          hovered && 'forge-hand__card--hover',
          marca !== undefined && 'forge-hand__card--escolhida',
        )}
        data-card-id={card.id}
        title={pickTitle}
        onPointerEnter={() => onEnter(card)}
        onPointerLeave={onLeave}
      >
        <CardFace
          card={card}
          size="medium"
          fill
          detailOnHover={false}
          className={clsx(playable && 'forgePlayable')}
          interactive={playable}
          onSelect={playable ? handleSelect : undefined}
          marca={marca}
          rotuloAcessivel={rotulo}
          eager
        />
      </div>
      {showPicker ? (
        <MenuDeDesempate
          ancora={cartaRef}
          nome={card.name ?? 'carta'}
          opcoes={opcoes}
          onEscolher={escolherDoMenu}
          onFechar={onFecharPicker}
        />
      ) : null}
    </motion.div>
  )
}, mesmaVaga)

/**
 * `rect` é um objeto novo a cada empacotamento: comparar por referência faria
 * o memo nunca bater. A geometria vai por valor (quatro números), o resto por
 * referência — `card` já chega estável (`matchState.ts::stableCard`) e
 * `opcoes` é a mesma referência do mapa enquanto a pergunta não muda.
 */
function mesmaVaga(a: CartaDaMaoProps, b: CartaDaMaoProps): boolean {
  return (
    a.card === b.card &&
    a.rect.x === b.rect.x &&
    a.rect.y === b.rect.y &&
    a.rect.w === b.rect.w &&
    a.rect.h === b.rect.h &&
    a.order === b.order &&
    a.hovered === b.hovered &&
    a.reduceMotion === b.reduceMotion &&
    a.opcoes === b.opcoes &&
    a.pickerAberto === b.pickerAberto &&
    a.marca === b.marca &&
    a.rotulo === b.rotulo &&
    a.onEnter === b.onEnter &&
    a.onLeave === b.onLeave &&
    a.onCardChoice === b.onCardChoice &&
    a.onFecharPicker === b.onFecharPicker
  )
}
