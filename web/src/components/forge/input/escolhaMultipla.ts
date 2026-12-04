/**
 * Seleção de várias coisas numa pergunta do motor do Forge: o que já está
 * escolhido, quantas de quantas, e em que janela de zona as cartas estão.
 *
 * Relatos jogando (01/12/2026): "quando eu tenho que selecionar várias coisas
 * não aparece uma indicação visual bonitinha" e, no Reanimate, a escolha de
 * carta no cemitério só existia como lista de texto no painel Prompt.
 *
 * A ponte não manda o conjunto escolhido como campo: ela pergunta de novo a
 * cada clique, e o item já marcado volta com outro rótulo — "Desmarcar X"
 * (`GuiPonte.escolherVarios`, `Entradas.selecao`), "Remover alvo: X"
 * (`Entradas.alvos`), "Manter X na mão" (mulligan de Londres). É esse rótulo,
 * com os `objects` da opção, que diz o que está marcado. O total ("de 3") vem
 * no `max` do frame quando a ponte sabe a faixa (`ChoiceFrame.min`/`max`,
 * desde 02/12/2026); sem ele, sai do texto quando o texto traz um número.
 *
 * Funções puras, sem React: entra pergunta e mesa, sai dado.
 */

import type { CardView, ChoiceFrame, ChoiceOption, ObjectId, PlayerId } from '../../../types/protocol.ts'

/** Por carta: 0 = marcada sem ordem (check), n >= 1 = a ordem da escolha. */
export type MarcasDeEscolha = Map<ObjectId, number>

const PREFIXO_DE_ALVO_MARCADO = /^remover alvo\s*:/i
const PREFIXO_DE_ITEM_MARCADO = /^(desmarcar|manter)\s/i
const BOTAO_DE_CONCLUIR = /^concluir\b/i
const BOTAO_DE_CANCELAR = /^cancel(ar)?\b/i

/** Inteiro >= 0 do frame, ou `null` (ausente, ou lixo que não é contagem). */
function contagemDoFrame(n: number | undefined): number | null {
  return n !== undefined && Number.isInteger(n) && n >= 0 ? n : null
}

/** A faixa que o frame traz (`ChoiceFrame.min`/`max`); cada ponta pode faltar. */
export function faixaDaPergunta(choice: ChoiceFrame): { min: number | null; max: number | null } {
  return { min: contagemDoFrame(choice.min), max: contagemDoFrame(choice.max) }
}

function alvoMarcado(opcao: ChoiceOption): boolean {
  return PREFIXO_DE_ALVO_MARCADO.test(opcao.label.trim())
}

function itemMarcado(opcao: ChoiceOption): boolean {
  return PREFIXO_DE_ITEM_MARCADO.test(opcao.label.trim())
}

/**
 * O que a pergunta diz que já está escolhido. Alvo leva número de ordem (a
 * ordem dos alvos conta: dividir dano, "o primeiro alvo..."); item de lista
 * leva check.
 */
export function marcasDaPergunta(choice: ChoiceFrame | null): MarcasDeEscolha {
  const marcas: MarcasDeEscolha = new Map()
  if (choice === null) return marcas
  let ordem = 0
  for (const opcao of choice.options) {
    if (alvoMarcado(opcao)) {
      ordem += 1
      for (const id of opcao.objects) if (!marcas.has(id)) marcas.set(id, ordem)
    } else if (itemMarcado(opcao)) {
      for (const id of opcao.objects) if (!marcas.has(id)) marcas.set(id, 0)
    }
  }
  return marcas
}

/**
 * Pergunta de várias escolhas: o frame traz a faixa, já tem algo marcado, ou
 * oferece "Concluir". Com a faixa ela é de várias desde o primeiro quadro —
 * antes do mínimo a ponte nem oferece "Concluir", e nada está marcado ainda.
 */
export function perguntaDeVarias(choice: ChoiceFrame | null): boolean {
  if (choice === null) return false
  // A pergunta de número usa a mesma faixa para o campo do X (`pedidoDeNumero`).
  if (choice.kind === 'number') return false
  const { min, max } = faixaDaPergunta(choice)
  if (min !== null || max !== null) return true
  return choice.options.some(
    (opcao) => alvoMarcado(opcao) || itemMarcado(opcao) || BOTAO_DE_CONCLUIR.test(opcao.label.trim()),
  )
}

/**
 * O total pedido, quando o texto diz: "até 3", "up to 3", "(1 de 3)",
 * "Descartar 2 carta(s)", "choose 2 target creatures". `null` quando não diz.
 */
export function totalDoTexto(textos: readonly string[]): number | null {
  const padroes = [
    /\(\s*\d+\s+de\s+(\d+)\s*\)/i,
    /\b(?:até|up to)\s+(\d+)\b/i,
    /\b(?:escolha|escolher|choose|select|descarte|descartar|discard|sacrifique|sacrificar|sacrifice|exile|exilar)\s+(\d+)\b/i,
    /\b(\d+)\s+(?:cartas?|carta\(s\)|cards?|alvos?|targets?|criaturas?|creatures?)\b/i,
  ]
  for (const padrao of padroes) {
    for (const texto of textos) {
      const achado = padrao.exec(texto)
      if (achado !== null) {
        const total = Number(achado[1])
        if (Number.isInteger(total) && total > 0) return total
      }
    }
  }
  return null
}

export interface ContagemDaEscolha {
  escolhidas: number
  total: number | null
  /** O mínimo do frame, quando ele traz (`ChoiceFrame.min`). */
  minimo: number | null
}

/** "Concluir (2 selecionados)": o número que a ponte já contou, quando o rótulo traz. */
const CONTAGEM_DO_CONCLUIR = /^concluir\s*\(\s*(\d+)\s+selecionad/i

/**
 * Quantas estão escolhidas. O número do "Concluir" vence: a ponte junta itens
 * de mesmo rótulo numa opção só ("Manter Forest na mão" com duas Forests), e
 * aí contar opções marcadas — ou cartas, que podem trazer a fonte junto do
 * alvo — erraria para menos.
 */
function quantasEscolhidas(choice: ChoiceFrame): number {
  for (const opcao of choice.options) {
    const achado = CONTAGEM_DO_CONCLUIR.exec(opcao.label.trim())
    if (achado !== null) return Number(achado[1])
  }
  return choice.options.filter((opcao) => alvoMarcado(opcao) || itemMarcado(opcao)).length
}

/**
 * "Escolhidas 2 de 3" — ou `null` fora de pergunta de várias escolhas. O total
 * é o `max` do frame quando vem; o texto ("até 3") é só o recuo de quando não vem.
 */
export function contagemDaEscolha(choice: ChoiceFrame | null): ContagemDaEscolha | null {
  if (choice === null || !perguntaDeVarias(choice)) return null
  const escolhidas = quantasEscolhidas(choice)
  const { min, max } = faixaDaPergunta(choice)
  if (max !== null) return { escolhidas, total: max, minimo: min }
  const total = totalDoTexto([choice.prompt, ...choice.options.map((opcao) => opcao.label)])
  return { escolhidas, total: total !== null && total >= escolhidas ? total : null, minimo: min }
}

export function textoDaContagem({ escolhidas, total, minimo }: ContagemDaEscolha): string {
  const base =
    total !== null ? `Escolhidas ${escolhidas} de ${total}` : escolhidas === 1 ? '1 escolhida' : `${escolhidas} escolhidas`
  // Faixa de verdade (mínimo abaixo do total): o piso aparece enquanto não foi alcançado.
  if (minimo !== null && minimo > escolhidas && minimo !== total) return `${base} · mínimo ${minimo}`
  return base
}

/**
 * Os botões do Prompt numa pergunta de várias escolhas: o grande confirma
 * ("Concluir (2 selecionados)") e só acende com o mínimo alcançado; "Cancelar"
 * vai para o da direita; o resto das opções sem carta fica na lista.
 */
export interface BotoesDaEscolha {
  /** A opção que o botão grande responde, ou `null` com ele desligado. */
  ok: ChoiceOption | null
  rotulo: string
  /** Por que o botão grande está desligado; `null` com ele ligado. */
  motivo: string | null
  cancelar: ChoiceOption | null
  lista: ChoiceOption[]
}

/**
 * `semCarta`: as opções sem carta que o Prompt já separou (sem passar, empate
 * nem conceder). `null` fora de pergunta de várias, e também quando nem a faixa
 * nem um "Concluir" existem — aí não há o que confirmar, e o Prompt segue como
 * sempre seguiu.
 */
export function botoesDaEscolha(choice: ChoiceFrame | null, semCarta: readonly ChoiceOption[]): BotoesDaEscolha | null {
  const contagem = contagemDaEscolha(choice)
  if (choice === null || contagem === null) return null
  const concluir = choice.options.find((opcao) => BOTAO_DE_CONCLUIR.test(opcao.label.trim())) ?? null
  const { min } = faixaDaPergunta(choice)
  if (concluir === null && min === null) return null
  const cancelar = semCarta.find((opcao) => BOTAO_DE_CANCELAR.test(opcao.label.trim())) ?? null
  const lista = semCarta.filter((opcao) => opcao.index !== concluir?.index && opcao.index !== cancelar?.index)
  const falta = min === null ? 0 : min - contagem.escolhidas
  if (falta > 0) {
    return { ok: null, rotulo: `Escolha mais ${falta}`, motivo: `Escolha pelo menos ${min ?? falta}`, cancelar, lista }
  }
  if (concluir === null) return { ok: null, rotulo: 'Concluir', motivo: 'Nada para concluir ainda', cancelar, lista }
  return { ok: concluir, rotulo: concluir.label, motivo: null, cancelar, lista }
}

// ---------------------------------------------------------------------------
// Qual janela de zona abrir
// ---------------------------------------------------------------------------

/** As zonas sem lugar fixo na mesa: só o ícone no painel do jogador. */
export type ZonaDaJanela = 'graveyard' | 'exile' | 'command' | 'hand' | 'outra'

export interface MesaDaEscolha {
  seats: readonly { id: PlayerId; name: string; hand: readonly CardView[] }[]
  view: {
    graveyards: readonly (readonly ObjectId[])[]
    exiles: readonly (readonly ObjectId[])[]
    command: readonly (readonly ObjectId[])[]
  }
  byId: Readonly<Record<ObjectId, CardView>>
  localSeat: PlayerId
}

export interface GrupoDaJanela {
  /** Estável entre perguntas: `seat:zona`. */
  chave: string
  seat: PlayerId | null
  zona: ZonaDaJanela
  titulo: string
  /** A zona inteira, escolhíveis primeiro; as outras aparecem apagadas. */
  cartas: CardView[]
  escolhiveis: ReadonlySet<ObjectId>
}

const NOME_DA_ZONA: Record<Exclude<ZonaDaJanela, 'outra'>, string> = {
  graveyard: 'Cemitério',
  exile: 'Exílio',
  command: 'Zona de comando',
  hand: 'Mão',
}

const NOME_DA_ZONA_DO_MOTOR: Record<string, string> = {
  Library: 'Grimório',
  Sideboard: 'Sideboard',
  Ante: 'Aposta',
}

/** `ChoiceFrame.kind` das perguntas de escolher carta (`Entradas.java`, `GuiPonte.java`). */
const KINDS_DE_ESCOLHA = new Set(['targets', 'pickOne', 'pickMany'])

/** Zonas que a mesa já desenha: carta nelas acende no lugar, sem janela. */
const ZONAS_COM_LUGAR = new Set(['Battlefield', 'Stack'])

/**
 * Os grupos da janela de zona para esta pergunta: um por (dono, zona) que
 * guarda carta escolhível fora do campo e da sua mão. Vazio quando todas as
 * escolhíveis já têm lugar na mesa — aí nenhuma janela abre.
 */
export function gruposDaPergunta(choice: ChoiceFrame | null, mesa: MesaDaEscolha): GrupoDaJanela[] {
  // Só pergunta de ESCOLHER. A de prioridade também aponta carta no
  // cemitério (flashback) e na zona de comando (comandante), e abrir janela a
  // cada prioridade seria um modal no meio de todo turno.
  if (choice === null || choice.kind === undefined || !KINDS_DE_ESCOLHA.has(choice.kind)) return []
  const escolhiveis = new Set<ObjectId>()
  for (const opcao of choice.options) for (const id of opcao.objects) escolhiveis.add(id)
  if (escolhiveis.size === 0) return []

  const nomeDe = (seat: PlayerId): string => mesa.seats.find((s) => s.id === seat)?.name ?? `Jogador ${seat + 1}`
  const grupos: GrupoDaJanela[] = []
  const vistos = new Set<ObjectId>()

  const acrescentar = (seat: PlayerId | null, zona: ZonaDaJanela, titulo: string, cartas: readonly CardView[]): void => {
    const daqui = new Set(cartas.filter((c) => escolhiveis.has(c.id)).map((c) => c.id))
    if (daqui.size === 0) return
    for (const id of daqui) vistos.add(id)
    const ordenadas = [...cartas.filter((c) => daqui.has(c.id)), ...cartas.filter((c) => !daqui.has(c.id))]
    grupos.push({ chave: `${seat ?? '-'}:${zona}`, seat, zona, titulo, cartas: ordenadas, escolhiveis: daqui })
  }

  // A carta que a pergunta trouxe (`choice.cards`: grimório, mão alheia
  // mostrada) vale mais que a do `view`, onde ela falta ou vem redigida.
  const daPergunta = new Map((choice.cards ?? []).map((c) => [c.id, c]))
  const cartaDe = (id: ObjectId): CardView | undefined => daPergunta.get(id) ?? mesa.byId[id]
  const cartasDe = (ids: readonly ObjectId[] | undefined): CardView[] =>
    (ids ?? []).map(cartaDe).filter((c): c is CardView => c !== undefined)

  for (const assento of mesa.seats) {
    const seat = assento.id
    const nome = nomeDe(seat)
    acrescentar(seat, 'graveyard', `${NOME_DA_ZONA.graveyard} de ${nome}`, cartasDe(mesa.view.graveyards[seat]))
    acrescentar(seat, 'exile', `${NOME_DA_ZONA.exile} de ${nome}`, cartasDe(mesa.view.exiles[seat]))
    acrescentar(seat, 'command', `${NOME_DA_ZONA.command} de ${nome}`, cartasDe(mesa.view.command[seat]))
    // A sua mão já está na tela; a de outro jogador só aparece revelada.
    if (seat !== mesa.localSeat) {
      const mao = assento.hand.map((c) => daPergunta.get(c.id) ?? c)
      acrescentar(seat, 'hand', `${NOME_DA_ZONA.hand} de ${nome}`, mao)
    }
  }

  // Grimório e outras zonas que o `view` não lista: as escolhíveis e, da
  // revelação adiada (Commune with Nature), as olhadas que não são opção,
  // agrupadas por dono e zona do motor.
  const outras = new Map<string, { seat: PlayerId; zona: string; cartas: CardView[] }>()
  const olhadas = (choice.cards ?? []).map((c) => c.id).filter((id) => !escolhiveis.has(id))
  for (const id of [...escolhiveis, ...olhadas]) {
    if (vistos.has(id)) continue
    const carta = cartaDe(id)
    if (carta === undefined || ZONAS_COM_LUGAR.has(carta.zone)) continue
    if (carta.zone === 'Hand' && carta.owner === mesa.localSeat) continue
    const chave = `${carta.owner}:${carta.zone}`
    const grupo = outras.get(chave) ?? { seat: carta.owner, zona: carta.zone, cartas: [] }
    grupo.cartas.push(carta)
    outras.set(chave, grupo)
  }
  for (const { seat, zona, cartas } of outras.values()) {
    acrescentar(seat, 'outra', `${NOME_DA_ZONA_DO_MOTOR[zona] ?? zona} de ${nomeDe(seat)}`, cartas)
  }
  return grupos
}

/** Opções sem carta nem jogador: "Concluir (2 selecionados)", "Cancelar", "OK". */
export function opcoesDoRodape(choice: ChoiceFrame | null): ChoiceOption[] {
  if (choice === null) return []
  return choice.options.filter((opcao) => opcao.objects.length === 0 && (opcao.players ?? []).length === 0)
}

// ---------------------------------------------------------------------------
// Pergunta que tira carta da sua mão
// ---------------------------------------------------------------------------
//
// Relato jogando (01/12/2026): clicou nas Boots achando que conjurava, e
// descartou. Era o descarte de limpeza aberto, e na ponte uma pergunta de UMA
// carta fecha no primeiro clique (`InputSelectManyBase`: chegou no máximo,
// aperta OK sozinho). A mão parecia a de sempre, com as cartas acesas de
// "pode jogar". Aqui sai o que a tela precisa para dizer outra coisa.

/** O que a pergunta faz com a carta escolhida. */
export type VerboDaMao = 'descartar' | 'exilar' | 'devolver'

export interface PerguntaDaMao {
  verbo: VerboDaMao
  /** Para onde vai quando é `devolver` ("ao fundo do grimório"); vazio nos outros. */
  destino: string
  /** Quantas cartas a pergunta pede, quando o texto diz (pickOne é sempre 1). */
  total: number | null
  /** Pede uma carta só: o clique marca e o botão do Prompt confirma. */
  umaSo: boolean
  /** Por carta da mão, a opção que a escolhe (ou a desmarca, se já marcada). */
  opcoes: ReadonlyMap<ObjectId, ChoiceOption>
}

const KINDS_DA_MAO = new Set(['pickOne', 'pickMany'])
const TEXTO_QUE_TIRA_DA_MAO = /discard|descart|exile.*hand|exil.*mão|library|grimório|fundo/i

function verboDoTexto(texto: string): { verbo: VerboDaMao; destino: string } {
  if (/discard|descart/i.test(texto)) return { verbo: 'descartar', destino: '' }
  if (/exil/i.test(texto)) return { verbo: 'exilar', destino: '' }
  return { verbo: 'devolver', destino: /fundo|bottom/i.test(texto) ? 'ao fundo do grimório' : 'ao grimório' }
}

/**
 * A pergunta em aberto tira carta da SUA mão (descartar, exilar da mão, pôr
 * no grimório)? Só pickOne/pickMany, só quando toda opção de carta aponta para
 * a sua mão, e só quando o texto diz que a carta sai dela. `null` fora disso.
 */
export function perguntaTiraDaMao(choice: ChoiceFrame | null, maoLocal: readonly ObjectId[]): PerguntaDaMao | null {
  if (choice === null || choice.kind === undefined || !KINDS_DA_MAO.has(choice.kind)) return null
  if (!TEXTO_QUE_TIRA_DA_MAO.test(choice.prompt)) return null
  const mao = new Set(maoLocal)
  const opcoes = new Map<ObjectId, ChoiceOption>()
  for (const opcao of choice.options) {
    if (opcao.objects.length === 0) continue
    if (!opcao.objects.every((id) => mao.has(id))) return null
    if (!opcoes.has(opcao.objects[0])) opcoes.set(opcao.objects[0], opcao)
  }
  if (opcoes.size === 0) return null
  const total =
    choice.kind === 'pickOne'
      ? 1
      : (faixaDaPergunta(choice).max ?? totalDoTexto([choice.prompt, ...choice.options.map((o) => o.label)]))
  return { ...verboDoTexto(choice.prompt), total, umaSo: total === 1, opcoes }
}

/** A faixa no topo da mão: "Escolha 1 carta para DESCARTAR". */
export function textoDaFaixa(p: PerguntaDaMao): string {
  const quantas = p.total === null ? 'cartas' : p.total === 1 ? '1 carta' : `${p.total} cartas`
  const acao = p.destino === '' ? p.verbo : `${p.verbo} ${p.destino}`
  return `Escolha ${quantas} para ${acao.toUpperCase()}`
}

/** O nome do gesto sobre uma carta: "Descartar Swiftfoot Boots". */
export function rotuloDaAcaoNaMao(p: PerguntaDaMao, nome: string): string {
  const verbo = p.verbo.charAt(0).toUpperCase() + p.verbo.slice(1)
  return p.destino === '' ? `${verbo} ${nome}` : `${verbo} ${nome} ${p.destino}`
}
