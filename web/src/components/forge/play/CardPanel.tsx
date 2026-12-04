/**
 * Uma carta posicionada no campo de batalha — a "carta em jogo" do Forge.
 *
 * Reaproveita `CardFace` (`./CardFace.tsx`) para a imagem impressa + camadas
 * de jogo (a carta MONTADA de `card/Card.tsx` some pra segundo plano, só
 * como fallback enquanto a imagem real não chega); este componente só cuida
 * do POSICIONAMENTO (o `rect` que `playArea.ts` já calculou) e do cromo que
 * é específico de campo e que `CardFace` não tem: o distintivo de contagem
 * de pilha (`CardPanel.java:579-598`).
 *
 * A rotação de carta virada é reescrita em `play.css`, NÃO em `card.css`
 * (fora do meu diretório): o Forge gira a carta INTEIRA 90° sem encolher,
 * reservando a folga na própria geometria da pilha (`playArea.ts`,
 * `cardSpacingX` — ver comentário no topo daquele arquivo). O
 * `--tapped-scale: 0.66` que `card.css` usa por padrão foi feito para caber
 * numa vaga de grade fixa (a mesa de Commander em `TableLayout`), que aqui
 * não existe — a mesa do Forge não tem grade, tem pixel absoluto.
 */

import clsx from 'clsx'
import { motion } from 'motion/react'
import { memo, useEffect, useMemo, useRef } from 'react'
import type { CSSProperties, ReactElement } from 'react'
import { useMovimentoReduzido } from '../../../design/moderno'
import type { CardView, ChoiceOption, ObjectId } from '../../../types/protocol'
import type { EstadoNaMesa } from '../estadoNaMesa'
import { soltarFocoDe } from '../focusStore'
import { textoDosAtacantes, type DefensorEscolhido } from '../input/modoCombate'
import { DURACAO_MESA_S, EASE_MESA, transformDaVaga } from '../movimentoMesa'
import { seloDaIndisponivel } from '../panels/perguntasRicas'
import { CardFace, IconeEspadas } from './CardFace'
import { MenuDeDesempate } from './MenuDeDesempate'
import { desenhaSelos } from './selosDaCarta'
import { desenhaPalavrasChave } from './trilhoDePalavras'
import type { PlacedCard } from '../types'
import './play.css'

export interface CardPanelProps {
  placed: PlacedCard
  /**
   * Opções da pergunta em aberto que tocam ESTA carta (`ChoiceOption.objects`,
   * `protocol.ts:521` — "para destacar as cartas no campo"). `undefined` ou
   * lista vazia: carta comum, sem realce e sem clique.
   */
  choiceOptions?: ChoiceOption[]
  /** Verdadeiro quando o menuzinho de desempate desta carta está aberto —
   *  decidido em `ForgeMatch` (uma carta só pode ter UM menu aberto na mesa). */
  pickerOpen?: boolean
  /** Resposta a um clique nesta carta. `options` tem 1 item (resposta direta)
   *  ou mais (o próprio `ForgeMatch` decide abrir o menu em vez de escolher).
   *  `pilha` só vem com Shift+clique numa pilha de mais de uma carta: os ids
   *  dela inteira, para o ataque valer para todas. */
  onCardChoice?: (card: CardView, options: ChoiceOption[], pilha?: readonly ObjectId[]) => void
  /**
   * Passar o mouse sobre a carta troca a carta em foco da tela (alimenta
   * `CardDetailPanel`/`CardPicturePanel` do dock), null ao sair — mesmo
   * contrato de `Hand.tsx`, que já faz isto para a mão (`HandArea.java:64-67`).
   * Antes desta prop o campo não tinha esse gancho e `CardFace` caía no seu
   * próprio `detailOnHover` padrão (`true`): um popup flutuante por cima da
   * mesa em vez de alimentar o dock. Opcional: sem ele, a carta não acende
   * nenhum painel — quem monta `PlayArea` decide se quer o dock alimentado.
   */
  onFocus?: (card: CardView | null) => void
  /** Fecha o menuzinho de desempate (Esc ou clique fora dele). */
  onFecharPicker?: () => void
  /** Já escolhida na pergunta em aberto: 0 = check, n = ordem (`escolhaMultipla.ts`). */
  marca?: number
  /**
   * Fonte de mana que não paga no pagamento em aberto, com o motivo
   * (`PedidoDeMana.unavailable`): a carta aparece apagada, com o selo "não
   * paga" e o motivo na dica. `undefined` fora disso.
   */
  indisponivel?: string
  /** Nome do dono quando não é ele quem controla a carta: o selo de dono
   *  (`CardFace.tsx`). `undefined` no caso comum. */
  nomeDoDono?: string
  /** Em fase, ou maldição presa a um jogador (`estadoNaMesa.ts`): selo na carta e dica. */
  estado?: EstadoNaMesa | null
  /**
   * Planeswalker/batalha escolhido como defensor no modo de ataque
   * (`modoCombate.ts`, `estadoDoDefensor`): o contorno sai do verde para o
   * laranja da seta, com o selo de quantos atacam. `undefined` fora disso.
   */
  defensorEscolhido?: DefensorEscolhido
  /** A escolha feita ao entrar, curta e por extenso (`selosDaCarta.ts::seloDaEscolha`):
   *  o selo na carta e a dica. `undefined` na carta sem escolha. */
  escolha?: string
  descricaoDaEscolha?: string
}

/** Fecho que não fecha nada: o padrão quando o dono não passa `onFecharPicker`. */
function semFechar(): void {}

/**
 * Movimento da vaga, no ritmo da mesa (`movimentoMesa.ts`): posição e escala
 * numa string `transform` só — acelerada no compositor — com a curva e o
 * teto da mesa. A opacidade chega um pouco antes do movimento terminar.
 */
const TRANSICAO_VAGA = {
  opacity: { duration: 0.15, ease: EASE_MESA },
  transform: { duration: DURACAO_MESA_S, ease: EASE_MESA },
} as const
const SEM_TRANSICAO = { duration: 0 } as const

function CardPanelComponent({
  placed,
  choiceOptions,
  pickerOpen = false,
  onCardChoice,
  onFocus,
  onFecharPicker = semFechar,
  marca,
  indisponivel,
  nomeDoDono,
  estado = null,
  defensorEscolhido,
  escolha,
  descricaoDaEscolha,
}: CardPanelProps): ReactElement {
  // Sistema OU preferência "Movimento: Reduzido" (o hook do motion só via o sistema).
  const reduceMotion = useMovimentoReduzido()
  const { card, rect, stackSize, stackIndex, hidden, camada, hospedeiro } = placed

  // `--cw-nominal` é o gancho que `card.css` já expõe para escalar a carta
  // por um pixel só (`CardBack.tsx` usa o mesmo padrão; `play.css` repete o
  // mesmo nome para `.forgeCardFace`, ver `CardFace.tsx`) — sem ele a carta
  // ficaria presa no tamanho nominal de `CARD_SIZES.board` (150px) em vez da
  // largura que a busca binária de `playArea.ts` escolheu para ESTA mesa.
  //
  // `useMemo` por `rect.w`, não objeto literal solto: `CardFace` é
  // `React.memo` de comparador raso (ver o comentário lá) — um objeto `style`
  // novo a cada render quebraria essa comparação mesmo com `rect.w` igual ao
  // quadro anterior, e a carta voltaria a redesenhar por nada.
  const cardStyle: CSSProperties & { '--cw-nominal'?: string } = useMemo(
    () => ({ '--cw-nominal': `${rect.w}px` }),
    [rect.w],
  )

  const playable = choiceOptions !== undefined && choiceOptions.length > 0
  const showPicker = pickerOpen && playable && choiceOptions.length > 1

  // O menu é desenhado na janela (`MenuDeDesempate`), não dentro da vaga: lá
  // dentro ele ficava preso no z-index desta carta, e a carta de baixo (a
  // pilha de Mountains embaixo do Raging Goblin, medido jogando em
  // 11/10/2026) era pintada por cima dele.
  const slotRef = useRef<HTMLDivElement | null>(null)

  // Carta que sai do campo com o ponteiro em cima (destruída, devolvida): o
  // `pointerleave` não chega, e o painel de detalhe ficava preso nela
  // (revisão R2, `CardPanel.tsx:150`).
  useEffect(() => () => soltarFocoDe(card.id), [card.id])

  function handleSelect(comShift = false): void {
    if (!playable) return
    const pilha = comShift && placed.stackIds.length > 1 ? placed.stackIds : undefined
    onCardChoice?.(card, choiceOptions, pilha)
  }

  // Mesmo par de eventos que `Hand.tsx` usa para alimentar o dock — aqui na
  // vaga inteira (`forgePlaySlot`), não só em `CardFace`, porque o distintivo
  // de pilha e o menuzinho de desempate também fazem parte da "carta" para
  // efeito de foco, e pointerenter/pointerleave não disparam de novo ao
  // cruzar de um filho para outro dentro da mesma vaga.
  function handleFocusEnter(): void {
    onFocus?.(card)
  }

  function handleFocusLeave(): void {
    onFocus?.(null)
  }

  // O cliente NUNCA escolhe por conta própria quando a mesma carta toca mais
  // de uma opção (regra dura da tarefa) — o título já avisa as duas em vez de
  // fingir que só existe uma, para o clique não parecer adivinhação.
  const pickTitle = !playable
    ? undefined
    : choiceOptions.length === 1
      ? choiceOptions[0].label
      : `Escolher: ${choiceOptions.map((option) => option.label).join(' / ')}`

  return (
    <motion.div
      ref={slotRef}
      className={clsx(
        'forgePlaySlot',
        hospedeiro !== null && 'forgePlaySlot--anexo',
        indisponivel !== undefined && 'forgePlaySlot--indisponivel',
        estado?.tipo === 'fase' && 'forgePlaySlot--emFase',
      )}
      data-card-id={card.id}
      // `camada` vem do empacotador: numa pilha comum é a mesma conta de
      // antes (`stackSize - stackIndex`); num hospedeiro, ele pinta acima da
      // escada de anexos. Anexo que acaba de ser preso troca de camada na
      // hora e o `transform` abaixo o leva até a vaga nova — ele desliza
      // POR BAIXO do hospedeiro, que é o encaixe que se vê.
      style={{ width: rect.w, height: rect.h, zIndex: camada }}
      // `Card` (components/card/Card.tsx, fora do meu diretório) não expõe
      // `title`/passthrough de `aria-label` — o `aria-label` dela já é fixo,
      // descrevendo a carta em si (`describe()`). O `title` de dica de
      // clique fica aqui, no wrapper, que é o que a tarefa pede: hover
      // mostra o rótulo da opção em vez do jogador ter que adivinhar.
      title={
        pickTitle ??
        (indisponivel === undefined ? (estado?.descricao ?? descricaoDaEscolha) : `Não paga agora: ${indisponivel}`)
      }
      onPointerEnter={handleFocusEnter}
      onPointerLeave={handleFocusLeave}
      // Chega com escala reduzida e uma leve subida a partir da PRÓPRIA vaga
      // final (rect.y + 8), não de um ponto fixo da tela — senão uma carta
      // que nasce no fundo da mesa "voaria" de cima até lá.
      initial={reduceMotion ? false : { opacity: 0, transform: transformDaVaga(rect.x, rect.y + 8, 0.92) }}
      animate={{ opacity: 1, transform: transformDaVaga(rect.x, rect.y, 1) }}
      exit={
        reduceMotion
          ? { opacity: 0 }
          : { opacity: 0, transform: transformDaVaga(rect.x, rect.y + 10, 0.94) }
      }
      // Reposicionamento (repacking): a MESMA transição serve tanto para a
      // entrada quanto para quando outra carta força um novo `cardWidth` e
      // este `rect` muda entre renders — é o motion detectando a mudança de
      // valor-alvo e interpolando sozinho, sem `layout` (que é para mudança
      // de layout CSS, não para as coordenadas absolutas que já calculamos).
      transition={reduceMotion ? SEM_TRANSICAO : TRANSICAO_VAGA}
      // Carta escondida atrás do teto de `maxStackDepth` não chega aqui:
      // `PlayArea` a desenha como `CartaEscondidaNaPilha`, sem `CardFace`.
      // Fica a guarda para quem montar `CardPanel` direto com `hidden`.
      aria-hidden={hidden}
    >
      <CardFace
        card={card}
        size="board"
        style={cardStyle}
        className={clsx(
          'forgePlayCardFace',
          playable && 'forgePlayable',
          defensorEscolhido !== undefined && 'forgeCardFace--defensor',
          defensorEscolhido?.corrente === true && 'forgeCardFace--defensorCorrente',
        )}
        interactive={playable}
        onSelect={playable ? handleSelect : undefined}
        anexoDe={hospedeiro?.name ?? undefined}
        larguraNaMesa={rect.w}
        marca={marca}
        nomeDoDono={nomeDoDono}
        // Só a carta da frente: numa pilha de cem fichas iguais, uma coluna.
        mostrarPalavrasChave={desenhaPalavrasChave(placed)}
        mostrarSelos={desenhaSelos(placed)}
        escolha={escolha}
        descricaoDaEscolha={descricaoDaEscolha}
        eager
        // O popup de zoom migrou para o dock (`CardPicturePanel`, via
        // `onFocus` acima) — mesma razão de `Hand.tsx`: dois gatilhos de
        // hover no mesmo ponteiro (o popup por dentro do `CardFace` e o
        // `onFocus` por fora) abririam popup E acenderiam painel ao mesmo
        // tempo, com a mesma informação duplicada em dois lugares.
        detailOnHover={false}
      />
      {defensorEscolhido !== undefined && defensorEscolhido.atacantes > 0 ? (
        <span
          className="forge-seloAtaque forgePlaySlot__seloAtaque"
          role="img"
          aria-label={textoDosAtacantes(defensorEscolhido.atacantes, card.name ?? 'esta carta')}
        >
          <IconeEspadas />
          {defensorEscolhido.atacantes}
        </span>
      ) : null}
      {stackSize > 1 && stackIndex === 0 ? (
        <span
          className="forgePlayGroupBadge"
          style={{ fontSize: Math.max(10, rect.w / 5) }}
          aria-hidden="true"
        >
          ×{stackSize}
        </span>
      ) : null}
      {indisponivel !== undefined ? (
        // Mesma régua do selo de pilha: a letra acompanha a largura da carta.
        <span className="forgePlaySlot__indisponivel" style={{ fontSize: Math.min(11, Math.max(8, rect.w / 5.5)) }}>
          {seloDaIndisponivel(indisponivel)}
        </span>
      ) : estado !== null ? (
        // Mesmo lugar do selo "não paga": os dois juntos são raros (carta em
        // fase não paga nada), e o "não paga" é o que a pergunta em aberto quer.
        <span
          className={clsx('forgePlaySlot__indisponivel', 'forgePlaySlot__estado', `forgePlaySlot__estado--${estado.tipo}`)}
          style={{ fontSize: Math.min(11, Math.max(8, rect.w / 5.5)) }}
          aria-label={estado.descricao}
        >
          {estado.rotulo}
        </span>
      ) : null}
      {showPicker ? (
        <MenuDeDesempate
          ancora={slotRef}
          nome={card.name ?? 'carta'}
          opcoes={choiceOptions}
          onEscolher={(option) => onCardChoice?.(card, [option])}
          onFechar={onFecharPicker}
        />
      ) : null}
    </motion.div>
  )
}

/**
 * Comparador PRÓPRIO, não igualdade profunda — o que a tarefa pede quando o
 * simples não basta: `placed` é um objeto novo a cada chamada de
 * `packPlayArea` (`empacotarCampo.ts`, fora do meu diretório; não posso
 * garantir que ele reaproveite `PlacedCard`), então comparar `placed` por
 * referência faria este memo NUNCA bater mesmo com a carta parada. A saída
 * não é `JSON.stringify`/igualdade profunda de `placed` inteiro — isso
 * pagaria o custo por carta a cada quadro, o mesmo custo que o memo existe
 * para evitar. Em vez disso, compara só os campos que `CardPanel`/`CardFace`
 * REALMENTE desenham: `card` por REFERÊNCIA (já estável via `matchState.ts::
 * stableCard` — comparação de conteúdo já aconteceu lá, uma vez, não aqui,
 * por carta, a cada quadro), a geometria (`rect`, `stackIndex`, `stackSize`,
 * `hidden`) por valor (poucos números, barato), e o resto dos props por
 * referência — `choiceOptions` vem de `choiceLinks.get(id)` (`ForgeMatch.
 * tsx`), que devolve a MESMA referência de array enquanto o `Map` não muda.
 */
function mesmaCartaPosicionada(anterior: CardPanelProps, proximo: CardPanelProps): boolean {
  const a = anterior.placed
  const b = proximo.placed
  return (
    a.card === b.card &&
    a.rect.x === b.rect.x &&
    a.rect.y === b.rect.y &&
    a.rect.w === b.rect.w &&
    a.rect.h === b.rect.h &&
    a.stackIndex === b.stackIndex &&
    a.stackSize === b.stackSize &&
    // Por valor: o array é novo a cada empacotamento, e uma pilha pode trocar
    // de membros sem mudar de tamanho — o Shift+clique leria ids velhos.
    // Só as até 4 cartas visíveis passam aqui (as escondidas são
    // `CartaEscondidaNaPilha`), então é O(pilha) por carta visível, não por ficha.
    (a.stackIds === b.stackIds ||
      (a.stackIds.length === b.stackIds.length && a.stackIds.every((id, i) => id === b.stackIds[i]))) &&
    a.hidden === b.hidden &&
    a.camada === b.camada &&
    // Por referência, como `card`: o hospedeiro também sai de `stableCard`.
    a.hospedeiro === b.hospedeiro &&
    anterior.choiceOptions === proximo.choiceOptions &&
    anterior.pickerOpen === proximo.pickerOpen &&
    anterior.marca === proximo.marca &&
    anterior.indisponivel === proximo.indisponivel &&
    anterior.nomeDoDono === proximo.nomeDoDono &&
    // Por valor: o objeto é novo a cada render de `PlayArea`.
    anterior.estado?.descricao === proximo.estado?.descricao &&
    anterior.estado?.rotulo === proximo.estado?.rotulo &&
    // Por valor: o mapa de defensores é refeito a cada clique do ataque.
    anterior.defensorEscolhido?.atacantes === proximo.defensorEscolhido?.atacantes &&
    anterior.defensorEscolhido?.corrente === proximo.defensorEscolhido?.corrente &&
    anterior.escolha === proximo.escolha &&
    anterior.descricaoDaEscolha === proximo.descricaoDaEscolha &&
    anterior.onCardChoice === proximo.onCardChoice &&
    anterior.onFocus === proximo.onFocus &&
    anterior.onFecharPicker === proximo.onFecharPicker
  )
}

export const CardPanel = memo(CardPanelComponent, mesmaCartaPosicionada)

export interface CartaEscondidaNaPilhaProps {
  placed: PlacedCard
}

/**
 * Carta de pilha além de `maxStackDepth` (`PlacedCard.hidden`): fica atrás da
 * última carta visível e nunca aparece, então não monta `CardFace` nem
 * `motion.div`. Sobra uma caixa vazia no ponto da pilha, só para a seta de
 * alvo e de combate (`TargetArrows.tsx` ancora em `[data-card-id]`) ainda
 * achar a carta: atacar com 150 fichas desenha 150 setas.
 *
 * Medido com a pilha de Krenko (`?fixture=palavrasChave`, build de produção):
 * cada carta escondida custava um `CardFace` inteiro e uma animação de
 * entrada, e era isso que pesava ao entrar ou virar cem fichas de uma vez.
 */
function CartaEscondidaNaPilhaComponent({ placed }: CartaEscondidaNaPilhaProps): ReactElement {
  const { card, rect } = placed
  // Sem `zIndex`: a caixa é vazia e não pega o ponteiro (`play.css`), então a
  // camada não muda nada na tela. Com ela, cada ficha nova (que muda a
  // `camada` da pilha inteira) redesenharia todas as escondidas.
  return (
    <div
      className="forgePlaySlot forgePlaySlot--escondida"
      data-card-id={card.id}
      style={{ width: rect.w, height: rect.h, transform: transformDaVaga(rect.x, rect.y, 1) }}
      aria-hidden
    />
  )
}

/** Só id e geometria: virar, mudar ou empilhar mais fichas não redesenha a escondida. */
function mesmaEscondida(anterior: CartaEscondidaNaPilhaProps, proximo: CartaEscondidaNaPilhaProps): boolean {
  const a = anterior.placed
  const b = proximo.placed
  return (
    a.card.id === b.card.id &&
    a.rect.x === b.rect.x &&
    a.rect.y === b.rect.y &&
    a.rect.w === b.rect.w &&
    a.rect.h === b.rect.h
  )
}

export const CartaEscondidaNaPilha = memo(CartaEscondidaNaPilhaComponent, mesmaEscondida)
