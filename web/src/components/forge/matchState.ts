/**
 * Do `GameView` cru para o `MatchState` que a tela lê.
 *
 * O motor manda tudo em listas paralelas indexadas por assento
 * (`battlefield: ObjectId[][]`, `hands`, `graveyards`, `exiles`, `command`) mais
 * uma lista achatada de `cards`. Isso é ótimo para serializar e péssimo para
 * desenhar: cada painel que precisasse do cemitério do assento 2 teria que
 * refazer a mesma indexação, e bastaria um deles indexar por posição na lista
 * enquanto outro indexa por `PlayerId` para a tela mostrar o cemitério do
 * vizinho — um bug que só aparece quando alguém perde o jogo e sai da mesa.
 *
 * Então a indexação acontece UMA vez, aqui, e é função pura: mesmo `GameView`,
 * mesmo resultado — no VALOR. Desde a memoização abaixo (`stableCard`/
 * `stableList`), "mesmo resultado" deixou de significar "mesmo objeto": duas
 * chamadas com conteúdo idêntico podem devolver `CardView`/`Seat` com
 * IDENTIDADE de referência diferente da primeira vez que o conteúdo apareceu,
 * porque a função lembra o que devolveu da última vez (cache de módulo, não
 * argumento) para reaproveitar a referência quando nada mudou. Continua
 * testável e sem React — só não é mais hermética a chamadas anteriores.
 *
 * Isso é deliberado, não um vazamento: `matchStore.ts::viewPatch` (linhas
 * 516-521) manda um `CardView` NOVO por objeto a cada quadro do WebSocket —
 * 25 vezes por segundo, mesmo parado — e sem devolver a MESMA referência para
 * conteúdo idêntico, nenhum `React.memo` rio abaixo (`CardFace`, `CardPanel`,
 * `PlayArea`, `Hand`, `Field`) teria como saber que não precisa redesenhar.
 */

import type { CardView, Defender, GameView, ObjectId, PlayerId } from '../../types/protocol'
import type { MatchState, Seat } from './types'
import { mesmaFace } from '../card/duasFaces.ts'
import { maldicoesSobre } from './estadoNaMesa.ts'
import { marcadoresDoJogador, mesmosMarcadores } from './infoDaCarta.ts'
import { lerZonaDeComando, mesmosSelos } from './zonaDeComando.ts'

/** Índice `id -> carta`. O `GameView.cards` é lista; quase todo consumo é lookup. */
export function indexCards(cards: readonly CardView[]): Record<ObjectId, CardView> {
  const byId: Record<ObjectId, CardView> = {}
  for (const card of cards) byId[card.id] = card
  return byId
}

/**
 * Resolve uma lista de identificadores em cartas, descartando o que não existe.
 *
 * Descartar em silêncio é deliberado: entre o motor mandar um `cardMoved` e
 * mandar o `GameView` novo há uma janela em que uma zona cita uma carta que
 * ainda não chegou. Estourar aí derrubaria a tela por causa de um quadro.
 *
 * Exportada: `ForgeMatch.tsx` reusa exatamente esta função para resolver
 * `view.graveyards`/`exiles`/`command` ao abrir uma zona (defeito 10) — a
 * alternativa era duplicar a mesma lógica de "descarta o que não existe" ali,
 * e duas cópias divergem na primeira mudança.
 */
export function resolve(ids: readonly ObjectId[] | undefined, byId: Record<ObjectId, CardView>): CardView[] {
  if (ids === undefined) return []
  const out: CardView[] = []
  for (const id of ids) {
    const card = byId[id]
    if (card !== undefined) out.push(card)
  }
  return out
}

/**
 * O campo de batalha de um assento.
 *
 * Vem de `view.battlefield[seat]`, mas com uma correção que o Forge também faz:
 * o que importa é quem CONTROLA a permanente, não quem é dono dela. Uma criatura
 * roubada por `Mind Control` aparece no campo de quem roubou. O motor já emite
 * `controller` em cada carta, então a lista por assento é conferida contra ele.
 */
function battlefieldOf(view: GameView, seat: PlayerId, byId: Record<ObjectId, CardView>): CardView[] {
  return resolve(view.battlefield[seat], byId).filter((c) => c.controller === seat)
}

// ---------------------------------------------------------------------------
// Estabilidade de referência entre quadros
// ---------------------------------------------------------------------------
//
// O motor manda um `GameView` inteiro novo por quadro (25/s, `MIN_FRAME_MS`
// em `matchStore.ts`), e `viewPatch` (linhas 516-521 do mesmo arquivo) monta
// `cards` do zero a cada vez — todo `CardView` da mesa é um objeto novo,
// mesmo quando NADA nele mudou. Sem tratamento, isso empurra objeto novo para
// dentro de `Seat.battlefield`/`Seat.hand` 25 vezes por segundo, e todo
// `React.memo` de `CardFace`/`CardPanel`/`PlayArea`/`Hand`/`Field` vê "props
// novas" a cada quadro e redesenha mesmo com a mesa parada.
//
// A correção é comparar CONTEÚDO e devolver a referência ANTIGA quando bate:
// devolver o objeto de ontem no lugar de um objeto novo com os MESMOS valores
// é seguro por definição — quem lê qualquer campo lê o mesmo valor de um
// jeito ou de outro, e só a identidade de referência muda. É exatamente essa
// identidade que os `React.memo` comparam.

/**
 * Compara duas listas campo a campo (por `Object.is`, elemento a elemento),
 * não a lista em si. Serve tanto para os arrays escalares de `CardView`
 * (`blocking`, `blockedBy`, `keywords`, `attachments`) quanto para as listas
 * de cartas já estabilizadas de `Seat` (`battlefield`/`hand`), onde comparar
 * por referência já é suficiente — os elementos passaram por `stableCard`.
 */
/** Lista de texto ausente (servidor antigo) vale o mesmo que vazia. */
const SEM_TEXTO: readonly string[] = []

function sameArray<T>(a: readonly T[], b: readonly T[]): boolean {
  if (a === b) return true
  if (a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false
  }
  return true
}

/** `counters: [string, number][]` — par por par, não a referência do par. */
function sameCounters(a: CardView['counters'], b: CardView['counters']): boolean {
  if (a === b) return true
  if (a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) {
    if (a[i][0] !== b[i][0] || a[i][1] !== b[i][1]) return false
  }
  return true
}

/**
 * `Defender` é um enum de payload — `{ Player: id }`, `{ Planeswalker: id }`
 * ou `{ Battle: id }` (`protocol.ts:129-132`). Comparar só o id destacado
 * confundiria um planeswalker com uma batalha de mesmo id; compara a FORMA
 * inteira.
 */
function sameDefender(a: Defender | null, b: Defender | null): boolean {
  if (a === b) return true
  if (a === null || b === null) return false
  if ('Player' in a) return 'Player' in b && a.Player === b.Player
  if ('Planeswalker' in a) return 'Planeswalker' in b && a.Planeswalker === b.Planeswalker
  return 'Battle' in b && a.Battle === b.Battle
}

/**
 * Verdadeiro quando `a` e `b` desenhariam EXATAMENTE a mesma carta — toda a
 * superfície de `CardView` (`protocol.ts:236-275`), campo a campo. Precisa
 * ser exaustivo: `stableCard` descarta `b` e devolve `a` no lugar dele quando
 * isto der `true`, então um campo esquecido aqui viraria um campo PRESO no
 * valor antigo — a mesa mostraria um contador ou um dano marcado de dois
 * quadros atrás sem que o `CardView` novo (que o motor de fato mandou) jamais
 * chegasse a aparecer.
 */
/**
 * SENTINELA DE EXAUSTIVIDADE — não apague, e leia antes de mexer em `CardView`.
 *
 * O perigo de `sameCard` não é errar: é ficar DESATUALIZADO. Acrescentar um
 * campo a `CardView` sem acrescentar a comparação aqui faz `stableCard`
 * devolver a referência antiga para uma carta que de fato mudou, e o campo
 * novo congela no valor de dois quadros atrás. Não quebra teste, não quebra
 * tipo, não aparece em revisão — só a mesa para de contar a verdade.
 *
 * Este objeto força o compilador a ser o vigia: `Record<keyof CardView, true>`
 * exige UMA entrada por campo de `CardView`. Campo novo lá, erro de tipo aqui,
 * na mesma mudança em que o esquecimento aconteceria.
 *
 * Ao adicionar uma linha, adicione TAMBÉM a comparação correspondente em
 * `sameCard` — o compilador cobra a chave, não a comparação.
 */
const CAMPOS_DE_CARTA_COMPARADOS = {
  id: true, name: true, manaCost: true, manaValue: true, typeLine: true,
  oracleText: true, flavorText: true, colors: true, power: true, toughness: true,
  basePower: true, baseToughness: true, loyalty: true, damage: true, tapped: true,
  faceDown: true, summoningSick: true, attacking: true, blocking: true, blockedBy: true,
  counters: true, keywords: true, attachedTo: true, attachments: true, isToken: true,
  controller: true, owner: true, zone: true, artKey: true, rarity: true,
  setCode: true, isLegalTarget: true, isActionable: true, isCommander: true,
  commanderTax: true, phasedOut: true, enchantedPlayer: true,
  otherFace: true, transformed: true, realFace: true,
  exiledWith: true, chosenType: true, chosenColors: true, namedCards: true, chosenPlayer: true,
} satisfies Record<keyof CardView, true>

function sameCard(a: CardView, b: CardView): boolean {
  if (a === b) return true
  void CAMPOS_DE_CARTA_COMPARADOS
  return (
    a.id === b.id &&
    a.name === b.name &&
    a.manaCost === b.manaCost &&
    a.manaValue === b.manaValue &&
    a.typeLine === b.typeLine &&
    a.oracleText === b.oracleText &&
    a.flavorText === b.flavorText &&
    a.colors === b.colors &&
    a.power === b.power &&
    a.toughness === b.toughness &&
    a.basePower === b.basePower &&
    a.baseToughness === b.baseToughness &&
    a.loyalty === b.loyalty &&
    a.damage === b.damage &&
    a.tapped === b.tapped &&
    a.faceDown === b.faceDown &&
    a.summoningSick === b.summoningSick &&
    sameDefender(a.attacking, b.attacking) &&
    sameArray(a.blocking, b.blocking) &&
    sameArray(a.blockedBy, b.blockedBy) &&
    sameCounters(a.counters, b.counters) &&
    sameArray(a.keywords, b.keywords) &&
    a.attachedTo === b.attachedTo &&
    sameArray(a.attachments, b.attachments) &&
    a.isToken === b.isToken &&
    a.controller === b.controller &&
    a.owner === b.owner &&
    a.zone === b.zone &&
    a.artKey === b.artKey &&
    a.rarity === b.rarity &&
    a.setCode === b.setCode &&
    a.isLegalTarget === b.isLegalTarget &&
    a.isActionable === b.isActionable &&
    a.isCommander === b.isCommander &&
    a.commanderTax === b.commanderTax &&
    // Opcionais (servidor antigo não manda): ausente vale o mesmo que o padrão.
    (a.phasedOut ?? false) === (b.phasedOut ?? false) &&
    (a.enchantedPlayer ?? null) === (b.enchantedPlayer ?? null) &&
    (a.transformed ?? false) === (b.transformed ?? false) &&
    mesmaFace(a.otherFace, b.otherFace) &&
    mesmaFace(a.realFace, b.realFace) &&
    (a.exiledWith ?? null) === (b.exiledWith ?? null) &&
    (a.chosenType ?? null) === (b.chosenType ?? null) &&
    sameArray(a.chosenColors ?? SEM_TEXTO, b.chosenColors ?? SEM_TEXTO) &&
    sameArray(a.namedCards ?? SEM_TEXTO, b.namedCards ?? SEM_TEXTO) &&
    (a.chosenPlayer ?? null) === (b.chosenPlayer ?? null)
  )
}

/** Os seis compartimentos do `manaPool` — tupla curta, comparação direta. */
function sameManaPool(a: Seat['manaPool'], b: Seat['manaPool']): boolean {
  if (a === b) return true
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false
  }
  return true
}

/**
 * Verdadeiro quando `a` e `b` desenhariam o mesmo assento — toda a superfície
 * de `Seat` (`types.ts:96-115`). `battlefield`/`hand` comparam por
 * REFERÊNCIA, não por conteúdo: quando a comparação chega aqui os dois já
 * passaram por `stableList`, que só troca de referência quando o conteúdo de
 * fato mudou — recomparar por valor aqui seria refazer o mesmo trabalho.
 */
function sameSeat(a: Seat, b: Seat): boolean {
  if (a === b) return true
  return (
    a.id === b.id &&
    a.name === b.name &&
    a.life === b.life &&
    a.poison === b.poison &&
    a.isActive === b.isActive &&
    a.hasPriority === b.hasPriority &&
    a.hasLost === b.hasLost &&
    a.isLocal === b.isLocal &&
    a.handCount === b.handCount &&
    a.libraryCount === b.libraryCount &&
    a.graveyardCount === b.graveyardCount &&
    a.exileCount === b.exileCount &&
    a.commandCount === b.commandCount &&
    a.comandantesNoComando === b.comandantesNoComando &&
    a.comandante === b.comandante &&
    mesmosSelos(a.selosDeComando, b.selosDeComando) &&
    sameManaPool(a.manaPool, b.manaPool) &&
    a.battlefield === b.battlefield &&
    a.hand === b.hand &&
    a.maldicoes === b.maldicoes &&
    sameDanoDeComandante(a.commanderDamage, b.commanderDamage) &&
    mesmosMarcadores(a.marcadores, b.marcadores)
  )
}

function sameDanoDeComandante(a: Seat['commanderDamage'], b: Seat['commanderDamage']): boolean {
  if (a === b) return true
  if (a.length !== b.length) return false
  return a.every((x, i) => {
    const y = b[i]
    return y !== undefined && x.fonte === y.fonte && x.dano === y.dano && x.nome === y.nome && x.dono === y.dono
  })
}

/**
 * O nome e o dono de cada comandante, guardados da primeira vez que a carta
 * apareceu no `view`. O comandante nasce na zona de comando (pública), mas
 * pode voltar para a mão de um oponente — ali a ponte o esconde, e o dano dele
 * continua contando: sem esta memória a faixa diria "comandante" sem nome.
 * O retrato do jogador sem retrato salvo também sai daqui (`comandanteVistoDe`).
 * Zerado com a mesa (`esquecerMesa`).
 */
const comandantesVistos = new Map<ObjectId, { nome: string; dono: PlayerId }>()

/** Anota a carta se ela é comandante com nome à vista e ainda não estava anotada. */
function lembrarComandante(carta: CardView): void {
  if (!carta.isCommander || carta.name === null || comandantesVistos.has(carta.id)) return
  comandantesVistos.set(carta.id, { nome: carta.name, dono: carta.owner })
}

/**
 * O primeiro comandante que a mesa viu deste jogador, ou `null` (Duelo, ou a
 * ponte ainda não mostrou). O primeiro e não o atual: com dois comandantes
 * (parceiros), o retrato não troca de arte a cada um que sai da zona.
 */
export function comandanteVistoDe(dono: PlayerId): string | null {
  for (const visto of comandantesVistos.values()) {
    if (visto.dono === dono) return visto.nome
  }
  return null
}

/**
 * `PlayerView.commanderDamage` (pares `[comandante, dano]`) na forma que a
 * faixa do assento desenha: só o que passou de zero, do maior para o menor.
 * Exportada para teste.
 */
export function danoDeComandante(
  pares: readonly (readonly [ObjectId, number])[] | undefined,
  byId: Record<ObjectId, CardView>,
): Seat['commanderDamage'] {
  if (pares === undefined || pares.length === 0) return SEM_DANO_DE_COMANDANTE
  const saida: { fonte: ObjectId; nome: string | null; dono: PlayerId | null; dano: number }[] = []
  for (const [fonte, dano] of pares) {
    if (!(dano > 0)) continue
    const carta = byId[fonte]
    if (carta !== undefined && carta.name !== null) comandantesVistos.set(fonte, { nome: carta.name, dono: carta.owner })
    const visto = comandantesVistos.get(fonte)
    saida.push({ fonte, nome: visto?.nome ?? null, dono: visto?.dono ?? carta?.owner ?? null, dano })
  }
  if (saida.length === 0) return SEM_DANO_DE_COMANDANTE
  return saida.sort((x, y) => y.dano - x.dano || x.fonte - y.fonte)
}

const SEM_DANO_DE_COMANDANTE: Seat['commanderDamage'] = []

/**
 * Cache de identidade entre chamadas de `buildMatchState`.
 *
 * Módulo, não `useRef`: esta função não é um hook (é chamada de fora de
 * componente nenhum, em `ForgeMatch.tsx:714`, com só três argumentos fixos —
 * não é meu arquivo para acrescentar um quarto parâmetro de cache). O estado
 * vive no fechamento do módulo, e isso é seguro quanto ao VALOR devolvido:
 * `stableCard`/`stableList`/`sameSeat` só reaproveitam um objeto antigo
 * quando o novo teria conteúdo EXATAMENTE igual (comparações exaustivas
 * acima) — reusar é indistinguível de recriar, para quem só lê os campos.
 *
 * Sem reset entre partidas de propósito: se uma partida nova reusar um `id`
 * de uma partida anterior por coincidência, a carta só é tratada como "a
 * mesma" se `sameCard` dissesse que sim de qualquer forma — ou seja, se o
 * conteúdo já é idêntico. Não há janela para um campo antigo vazar por trás
 * de uma carta que na verdade mudou.
 */
const cardCache = new Map<ObjectId, CardView>()
const listCache = new Map<string, CardView[]>()
const seatCache = new Map<PlayerId, Seat>()

/**
 * Esvazia os três caches. Chamado por `matchStore::teardown`, no fim de cada
 * partida.
 *
 * O comentário acima explica por que reter é seguro quanto ao VALOR, e isso
 * continua verdade — `sameCard` é exaustivo (ver `CAMPOS_DE_CARTA_COMPARADOS`),
 * então nunca se devolve referência errada. O problema é outro: **memória**.
 * Sem reset, todo `ObjectId` que já passou pela mesa fica preso no `Map` até a
 * aba ser recarregada, e cresce a cada partida.
 *
 * Isso não era alcançável até 27/08/2026 — reiniciar partida exigia recarregar
 * a página, porque `teardown` não zerava `connection` e o lobby nunca voltava.
 * Consertar aquele defeito **criou** este: agora dá para encadear partida atrás
 * de partida na mesma aba, que é exatamente o caso que faz o `Map` crescer sem
 * teto. Os dois andam juntos, e por isso a limpeza mora no mesmo `teardown`.
 */
export function esquecerMesa(): void {
  cardCache.clear()
  listCache.clear()
  seatCache.clear()
  comandantesVistos.clear()
}

/** Devolve a MESMA referência do quadro anterior quando o conteúdo da carta não mudou. */
function stableCard(card: CardView): CardView {
  const previous = cardCache.get(card.id)
  const stable = previous !== undefined && sameCard(previous, card) ? previous : card
  cardCache.set(card.id, stable)
  return stable
}

/**
 * Mesma ideia de `stableCard`, para as listas de cartas de um assento
 * (`battlefield`/`hand`). `key` distingue assento E zona — `"2:hand"` não é
 * `"2:battlefield"` — para o cache de uma zona não pisar no da outra.
 */
function stableList(key: string, next: CardView[]): CardView[] {
  const previous = listCache.get(key)
  const stable = previous !== undefined && sameArray(previous, next) ? previous : next
  listCache.set(key, stable)
  return stable
}

/**
 * Monta os assentos na ordem em que eles sentam à mesa.
 *
 * `localSeat` é o assento do jogador deste cliente. Ele vem primeiro na lista
 * porque o layout inteiro é escrito do ponto de vista dele: o `FIELD_0` do
 * `match.xml` é a célula de baixo, e a célula de baixo é sempre a sua.
 */
export function buildMatchState(
  view: GameView,
  cards: Record<ObjectId, CardView>,
  localSeat: PlayerId,
): MatchState {
  // O store já mantém um índice; se ele vier vazio, reconstrói do próprio view.
  const byId = Object.keys(cards).length > 0 ? cards : indexCards(view.cards)

  // Passa cada carta pela cache de identidade ANTES de indexar por assento —
  // é o que faz `battlefieldOf`/`resolve` logo abaixo devolverem listas com
  // as MESMAS referências de carta do quadro anterior quando nada mudou (ver
  // o bloco "Estabilidade de referência entre quadros", acima).
  const stableById: Record<ObjectId, CardView> = {}
  for (const card of Object.values(byId)) {
    const estavel = stableCard(card)
    stableById[estavel.id] = estavel
    lembrarComandante(estavel)
  }

  const seats: Seat[] = view.players.map((player) => {
    const id = player.id
    const battlefield = stableList(`${id}:battlefield`, battlefieldOf(view, id, stableById))
    const hand = stableList(`${id}:hand`, resolve(view.hands[id], stableById))
    // A zona de comando do Forge mistura carta e efeito (Monarca, emblemas...):
    // só carta conta, e o efeito que importa à mesa vira selo.
    const comando = lerZonaDeComando(resolve(view.command[id], stableById))
    const built: Seat = {
      id,
      name: player.name,
      life: player.life,
      poison: player.poison,
      isActive: player.isActive,
      hasPriority: player.hasPriority,
      hasLost: player.hasLost,
      isLocal: id === localSeat,
      handCount: player.handCount,
      libraryCount: player.libraryCount,
      graveyardCount: player.graveyardCount,
      exileCount: player.exileCount,
      commandCount: comando.cartas,
      comandantesNoComando: stableList(`${id}:command`, comando.comandantes),
      comandante: comandanteVistoDe(id),
      selosDeComando: comando.selos,
      manaPool: [
        player.manaPool.colored[0],
        player.manaPool.colored[1],
        player.manaPool.colored[2],
        player.manaPool.colored[3],
        player.manaPool.colored[4],
        player.manaPool.colorless,
      ] as const,
      battlefield,
      hand,
      maldicoes: stableList(`${id}:maldicoes`, maldicoesSobre(view, id, stableById)),
      commanderDamage: danoDeComandante(player.commanderDamage, stableById),
      marcadores: marcadoresDoJogador(player.counters),
    }
    // Mesmo truque de `stableCard`, um nível acima: se nada no assento mudou
    // (nem vida, nem mana, nem as listas — já estáveis pelas duas linhas
    // acima), o `Seat` inteiro reaproveita a referência antiga. É essa
    // referência que chega como prop `seat` em `Field.tsx` e por trás de
    // `cards` em `PlayArea.tsx`/`Hand.tsx`.
    const previous = seatCache.get(id)
    const stable = previous !== undefined && sameSeat(previous, built) ? previous : built
    seatCache.set(id, stable)
    return stable
  })

  return { view, seats, byId: stableById, localSeat }
}

/**
 * Os assentos na ordem de exibição: o local primeiro, depois os oponentes na
 * ordem de turno a partir dele.
 *
 * O Forge reordena assim em multiplayer (`CMatchUI.sortPlayersForMultiplayer`,
 * chamado em `CMatchUI.java:1223`) e a razão é prática: com os oponentes em
 * ordem de turno, a aba vizinha à sua é sempre a de quem joga em seguida.
 */
export function seatsInDisplayOrder(state: MatchState): Seat[] {
  const ordem = seatOrderFrom(state.seats.map((s) => s.id), state.localSeat)
  const porId = new Map(state.seats.map((s) => [s.id, s]))
  const out: Seat[] = []
  for (const id of ordem) {
    const assento = porId.get(id)
    if (assento !== undefined) out.push(assento)
  }
  return out
}

/**
 * A mesma rotação, sobre identificadores crus.
 *
 * Existe separada porque o dock precisa da ordem ANTES de o `MatchState`
 * existir: quem monta as abas de campo roda antes de os assentos serem
 * resolvidos, e passar o estado inteiro só para tirar dele uma lista de números
 * inverteria a dependência à toa.
 */
export function seatOrderFrom(
  ids: readonly PlayerId[],
  localSeat: PlayerId,
): PlayerId[] {
  const n = ids.length
  if (n === 0) return []
  const start = ids.indexOf(localSeat)
  const from = start < 0 ? 0 : start
  const out: PlayerId[] = []
  for (let i = 0; i < n; i++) out.push(ids[(from + i) % n])
  return out
}

/**
 * O que os painéis de detalhe e de imagem mostram quando o cursor não está
 * sobre nada.
 *
 * O Forge deixa esses dois painéis VAZIOS até alguém passar o mouse numa carta
 * — eles guardam a última carta apontada e mais nada. Isso funciona para quem
 * está com a mão no mouse o tempo todo, e desperdiça um quinto da tela para
 * quem acabou de olhar. Vinte por cento da área dizendo "nada em foco" é área
 * que não paga aluguel.
 *
 * Aqui eles têm um padrão, e a ordem não é arbitrária — é a ordem em que a
 * pergunta "o que está acontecendo agora?" se responde:
 *
 *   1. o topo da pilha, se houver — é o que vai resolver primeiro e é a única
 *      coisa da mesa que ainda pode ser respondida;
 *   2. um atacante declarado, se houver — no passo de combate é o que decide
 *      vida;
 *   3. nada, se a mesa estiver realmente parada.
 *
 * Esta é uma diferença deliberada em relação ao original, não um descuido de
 * porte.
 */
export function defaultFocus(
  view: GameView,
  byId: Record<ObjectId, CardView>,
): CardView | null {
  const topo = view.stack.at(-1)
  if (topo !== undefined) {
    const fonte = byId[topo.sourceCard]
    if (fonte !== undefined) return fonte
  }
  for (const card of view.cards) {
    if (card.attacking !== null) return card
  }
  return null
}

/**
 * Quantas cartas mudaram no campo de um assento desde a última vez que o
 * jogador olhou para ele.
 *
 * É o `(3 new)` que a aba de campo de oponente mostra. Com três oponentes em
 * abas, sem esse contador o jogador não teria como saber que algo aconteceu na
 * mesa que ele não está vendo — e "não saber que algo aconteceu" é a única
 * desvantagem real de abas contra painéis lado a lado. O contador é o que paga
 * essa dívida.
 *
 * Guarda os identificadores vistos por assento; a diferença é quantos são novos.
 */
export class UnseenTracker {
  private seen = new Map<PlayerId, Set<ObjectId>>()

  /** Chame quando o jogador passar a ver o campo do assento. */
  markSeen(seat: PlayerId, cards: readonly CardView[]): void {
    this.seen.set(seat, new Set(cards.map((c) => c.id)))
  }

  /** Quantas permanentes do assento ainda não foram vistas. */
  count(seat: PlayerId, cards: readonly CardView[]): number {
    const seen = this.seen.get(seat)
    // Primeiro olhar não é novidade: a mesa inicial não deve piscar "12 new".
    if (seen === undefined) {
      this.markSeen(seat, cards)
      return 0
    }
    let n = 0
    for (const card of cards) if (!seen.has(card.id)) n++
    return n
  }

  forget(seat: PlayerId): void {
    this.seen.delete(seat)
  }
}
