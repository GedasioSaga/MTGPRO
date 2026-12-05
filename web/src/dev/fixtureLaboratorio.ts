/**
 * O Laboratório sem servidor: `?fixture=laboratorio` abre a tela com baralhos
 * de mentira e um servidor falso que termina partidas ao longo do tempo.
 *
 *   ?fixture=laboratorio           nada rodado ainda (estado vazio)
 *   ?fixture=laboratorio-pronto    versões 1 a 3 e a 4 com 20 partidas, uma refeita
 *   ?fixture=laboratorio-rodando   rodada da versão 4 em andamento, com uma falha
 *   ?fixture=laboratorio-perdida   rodada que o servidor esqueceu (estado de erro)
 *   &ritmo=lento                   partidas de 20 a 40 s em vez de 5 a 11 s
 *
 * Nada toca o `localStorage` do jogador: o histórico da fixture mora no
 * `sessionStorage` (chave própria), e o servidor falso também — recarregar a
 * aba retoma a rodada de onde estava, como o servidor de verdade faria.
 * O servidor falso é determinístico: o estado de cada partida sai do relógio
 * e da semente da rodada, não de um timer.
 */
import type { Baralho, CartaCatalogo, EntradaDeck } from '../components/editor/deckModel'
import type { Armazenamento } from '../components/editor/deckStorage'
import type { ClienteDoLab } from '../components/laboratorio/labApi'
import type {
  AssentoDoResumo,
  MotivoDaDerrota,
  PartidaDaRodadaApi,
  PedidoDeRodada,
  ResumoDaPartida,
  RodadaApi,
} from '../components/laboratorio/labTipos'
import type { FonteDoLab } from '../components/laboratorio/useLaboratorio'
import type { DadosDoLab } from '../components/laboratorio/historicoLab'
import {
  CHAVE_DO_LAB,
  LAB_VAZIO,
  gravarLab,
  incorporarResposta,
  registrarInicio,
} from '../components/laboratorio/historicoLab'
import { JOGADORES_NA_MESA, mulberry32, sortearMesas } from '../components/laboratorio/sorteio'
import { hashDaVersao, linhasDaVersao } from '../components/laboratorio/versaoDoBaralho'

export type CenarioDoLab = 'vazio' | 'pronto' | 'rodando' | 'perdida'

const CENARIOS: Record<string, CenarioDoLab> = {
  laboratorio: 'vazio',
  'laboratorio-pronto': 'pronto',
  'laboratorio-rodando': 'rodando',
  'laboratorio-perdida': 'perdida',
}

/** O cenário pedido na URL, ou `null`. */
export const FIXTURE_LAB: CenarioDoLab | null = typeof window === 'undefined'
  ? null
  : CENARIOS[new URLSearchParams(window.location.search).get('fixture') ?? ''] ?? null

// ---------------------------------------------------------------------------
// Baralhos de mentira
// ---------------------------------------------------------------------------

interface Especie {
  id: string
  nome: string
  comandante: [string, number]
  cores: string[]
  /** "Nome:mv" separados por ";". */
  magicas: string
  terrenos: string
  basico: string
}

const ESPECIES: readonly Especie[] = [
  {
    id: 'fx-krenko', nome: 'Krenko, Mob Boss', comandante: ['Krenko, Mob Boss', 4], cores: ['R'], basico: 'Mountain',
    magicas: 'Sol Ring:1;Goblin Sledder:1;Pyretic Ritual:2;Springleaf Drum:1;Thornbite Staff:2;Imperial Recruiter:3;Magus of the Moon:3;Splinter Twin:4;Twinflame:2;Kiki-Jiki, Mirror Breaker:5;Zealous Conscripts:5;Goblin Bombardment:2;Phyrexian Altar:3;Dualcaster Mage:3;Goblin Recruiter:2;Goblin Matron:3;Pyre of Heroes:2;Skirk Prospector:1;Goblin Warchief:3;Siege-Gang Commander:5;Beetleback Chief:4;Purphoros, God of the Forge:4;Impact Tremors:2;Red Elemental Blast:1;Redirect Lightning:1;Grafdigger\'s Cage:1;Pinnacle Monk // Mystic Peak:5;Ricochet Trap:4;Lightning Greaves:2;Skullclamp:1;Faithless Looting:1',
    terrenos: 'Castle Embereth;Den of the Bugbear;Valakut, the Molten Pinnacle;Command Tower',
  },
  {
    id: 'fx-nazgul', nome: 'Lord Of The Nazgûl', comandante: ['Lord of the Nazgûl', 5], cores: ['U', 'B'], basico: 'Swamp',
    magicas: 'Sol Ring:1;Arcane Signet:2;Counterspell:2;Demonic Tutor:2;Rhystic Study:3;Black Market Connections:3;Dimir Signet:2;Fact or Fiction:4;Toxic Deluge:3;Cyclonic Rift:2;Brainstorm:1;Ponder:1;Dark Ritual:1;Snapcaster Mage:2;Opt:1;Thoughtseize:1;Fatal Push:1;Mystic Remora:1;Notion Thief:4;Archmage Emeritus:4;Lier, Disciple of the Drowned:5',
    terrenos: 'Watery Grave;Polluted Delta;Command Tower;Island',
  },
  {
    id: 'fx-urdragon', nome: 'The Ur-Dragon', comandante: ['The Ur-Dragon', 9], cores: ['W', 'U', 'B', 'R', 'G'], basico: 'Forest',
    magicas: 'Sol Ring:1;Cultivate:3;Kodama\'s Reach:3;Dragonlord Ojutai:5;Scourge of Valkas:5;Dragon Tempest:2;Utvara Hellkite:8;Sarkhan, Fireblood:3;Farseek:2;Three Visits:2;Rampant Growth:2;Birds of Paradise:1;Llanowar Elves:1;Swords to Plowshares:1;Beast Within:3;Crux of Fate:5;Old Gnawbone:7;Atarka, World Render:7',
    terrenos: 'Command Tower;Exotic Orchard;Path of Ancestry;Mana Confluence;Plains;Island;Swamp;Mountain',
  },
  {
    id: 'fx-sauron', nome: 'Sauron, The Lord of Rings', comandante: ['Sauron, the Lord of the Rings', 8], cores: ['U', 'B', 'R'], basico: 'Island',
    magicas: 'Sol Ring:1;Arcane Signet:2;Talisman of Indulgence:2;Lightning Bolt:1;Counterspell:2;The One Ring:4;Treasure Cruise:8;Dig Through Time:8;Thought Scour:1;Bloodchief\'s Thirst:1;Kolaghan\'s Command:3;Mission Briefing:2;Faithless Looting:1;Dragon\'s Rage Channeler:1',
    terrenos: 'Command Tower;Crumbling Necropolis;Swamp;Mountain',
  },
  {
    id: 'fx-yurlok', nome: 'Yurlok of Scorch', comandante: ['Yurlok of Scorch Thrash', 4], cores: ['B', 'R', 'G'], basico: 'Mountain',
    magicas: 'Sol Ring:1;Rakdos Signet:2;Gruul Signet:2;Kederekt Parasite:3;Painful Quandary:5;Ruby Medallion:2;Nyxbloom Ancient:7;Mana Reflection:6;Zhur-Taa Ancient:5;Heartbeat of Spring:3;Vorinclex, Voice of Hunger:8',
    terrenos: 'Command Tower;Jungle Shrine;Savage Lands;Forest;Swamp',
  },
  {
    id: 'fx-azula', nome: 'Azula', comandante: ['Azula, Cunning Usurper', 4], cores: ['U', 'B', 'R'], basico: 'Swamp',
    magicas: 'Sol Ring:1;Arcane Signet:2;Fire Covenant:3;Bedevil:3;Notion Thief:4;Wheel of Fortune:3;Windfall:3;Underworld Breach:2;Thoughtcast:5;Dark Confidant:2',
    terrenos: 'Command Tower;Crumbling Necropolis;Island;Mountain',
  },
  {
    id: 'fx-belakor', nome: "Be'lakor", comandante: ["Be'lakor, the Dark Master", 6], cores: ['U', 'B', 'R'], basico: 'Swamp',
    magicas: 'Sol Ring:1;Arcane Signet:2;Bloodline Pretender:3;Shadowborn Apostle:1;Demon of Catastrophes:4;Kokusho, the Evening Star:6;Rune-Scarred Demon:7;Archfiend of Despair:8;Rakdos, Lord of Riots:4;Kardur, Doomscourge:4',
    terrenos: 'Command Tower;Sulfurous Springs;Island;Mountain',
  },
]

function carta(nome: string, manaValue: number, typeLine: string, cores: string[]): CartaCatalogo {
  return {
    chave: `fixture:${nome.toLowerCase()}`,
    oracleId: null,
    nome,
    manaCost: '',
    manaValue,
    colors: cores,
    colorIdentity: cores,
    typeLine,
    rarity: '',
    setCode: '',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: null,
    oracleText: '',
    legalities: { commander: 'legal' },
  }
}

function entrada(c: CartaCatalogo, quantidade = 1): EntradaDeck {
  return { carta: c, quantidade, printingId: null, imagemEscolhida: null }
}

const NOVEMBRO = Date.UTC(2026, 10, 28, 13)

function baralhoDe(e: Especie, trocar: { sai: string[]; entra: [string, number][] } = { sai: [], entra: [] }): Baralho {
  const magicas = e.magicas.split(';').map((s) => {
    const corte = s.lastIndexOf(':')
    return [s.slice(0, corte), Number(s.slice(corte + 1))] as [string, number]
  })
  const lista = [...magicas.filter(([n]) => !trocar.sai.includes(n)), ...trocar.entra]
  const principal: EntradaDeck[] = lista.map(([n, mv]) => entrada(carta(n, mv, 'Creature', [])))
  for (const t of e.terrenos.split(';')) principal.push(entrada(carta(t, 0, 'Land', [])))
  const faltam = 99 - principal.length
  principal.push(entrada(carta(e.basico, 0, 'Basic Land', []), faltam))
  return {
    id: e.id,
    nome: e.nome,
    formato: 'commander',
    principal,
    reserva: [],
    comandante: entrada(carta(e.comandante[0], e.comandante[1], 'Legendary Creature', e.cores)),
    atualizadoEm: new Date(NOVEMBRO).toISOString(),
    favorito: e.id === 'fx-krenko',
  }
}

export const BARALHOS_DA_FIXTURE: readonly Baralho[] = ESPECIES.map((e) => baralhoDe(e))

/** As versões anteriores do Krenko: o que saiu e entrou em cada uma. */
const VERSOES_DO_KRENKO: { sai: string[]; entra: [string, number][] }[] = [
  { sai: ['Splinter Twin', 'Twinflame', 'Imperial Recruiter', 'Kiki-Jiki, Mirror Breaker'], entra: [['Goblin King', 3], ['Shared Animosity', 4], ['Goblin Piledriver', 2], ['Legion Warboss', 3]] },
  { sai: ['Splinter Twin', 'Twinflame', 'Imperial Recruiter', 'Kiki-Jiki, Mirror Breaker'], entra: [['Goblin Rabblemaster', 3], ['Hellrider', 4], ['Goblin Piledriver', 2], ['Legion Warboss', 3]] },
  { sai: ['Splinter Twin', 'Twinflame'], entra: [['Goblin Piledriver', 2], ['Legion Warboss', 3]] },
]

// ---------------------------------------------------------------------------
// Servidor falso
// ---------------------------------------------------------------------------

const TERRENO = /Mountain|Island|Swamp|Forest|Plains|Tower|Castle|Den of|Valakut|Grave|Delta|Orchard|Path of|Confluence|Necropolis|Shrine|Lands|Springs/

interface RodadaFalsa {
  id: string
  criadaEm: number
  canceladaEm: number | null
  semente: number
  pedido: {
    deck: { nome: string; cartas: string[] }
    mesas: { oponentes: string[]; posicao: number }[]
  }
  /** Índice da partida que falha no prazo, ou `null`. */
  falha: number | null
}

interface Agenda {
  indice: number
  inicio: number
  fim: number
  falha: boolean
  substitutaDe: number | null
  mesa: number
}

const CHAVE_DO_SERVIDOR = 'mtgpro.laboratorio.fixture.servidor'

function hash(texto: string): number {
  let h = 2166136261
  for (let i = 0; i < texto.length; i++) {
    h ^= texto.charCodeAt(i)
    h = Math.imul(h, 16777619)
  }
  return h >>> 0
}

function agendar(r: RodadaFalsa, faixaMs: [number, number]): Agenda[] {
  const aleatorio = mulberry32(r.semente)
  const vagas = [r.criadaEm, r.criadaEm, r.criadaEm]
  const agenda: Agenda[] = []
  const marcar = (indice: number, mesa: number, substitutaDe: number | null): void => {
    const j = vagas.indexOf(Math.min(...vagas))
    const dur = faixaMs[0] + aleatorio() * (faixaMs[1] - faixaMs[0])
    const falha = substitutaDe === null && indice === r.falha
    const fim = vagas[j] + (falha ? dur * 0.6 : dur)
    agenda.push({ indice, inicio: vagas[j], fim, falha, substitutaDe, mesa })
    vagas[j] = fim
  }
  r.pedido.mesas.forEach((_, i) => marcar(i, i, null))
  // A que falhou é refeita no fim, com a mesma mesa.
  if (r.falha !== null && r.falha < r.pedido.mesas.length) marcar(r.pedido.mesas.length, r.falha, r.falha)
  return agenda
}

function pesoDoMotivo(x: number): MotivoDaDerrota {
  if (x < 0.68) return 'life'
  if (x < 0.84) return 'commanderDamage'
  if (x < 0.92) return 'other'
  if (x < 0.96) return 'poison'
  return 'emptyLibrary'
}

function contar(nomes: readonly string[]): Record<string, number> {
  const saida: Record<string, number> = {}
  for (const n of nomes) saida[n] = (saida[n] ?? 0) + 1
  return saida
}

/**
 * Cartas que a fixture puxa para um lado, para a recomendação da tela ter
 * os quatro grupos. As que a IA não joga são exemplos de verdade
 * (`AI:RemoveDeck:All` no script do Forge); as outras três são encenação.
 */
const IA_NAO_JOGA: ReadonlySet<string> = new Set(['Faithless Looting', 'Vampiric Tutor', 'Beast Within', 'Windfall'])
/** Vem muito para a mão e nunca é conjurada: "presa na mão". */
const PRESA_NA_MAO = "Grafdigger's Cage"
/** Na mão inicial em toda vitória: "ajuda". */
const AJUDA_CEDO = 'Goblin Bombardment'
/** Na mão inicial em toda derrota: "pesa contra". */
const PESA_CEDO = 'Ricochet Trap'

/** Põe a carta numa das 7 primeiras posições (a mão inicial), se ela está mais para baixo. */
function puxarParaAMao(ordem: string[], nome: string, aleatorio: () => number): void {
  const i = ordem.indexOf(nome)
  if (i < 7) return
  const j = Math.floor(aleatorio() * 7)
  ;[ordem[i], ordem[j]] = [ordem[j], ordem[i]]
}

/** O turno próprio em que cada carta chegou à mão: 0 a mão, compra k no turno k + 2 (o primeiro turno não compra). */
function turnoVisto(mao: readonly string[], compradas: readonly string[], ultimoTurno: number): Record<string, number> {
  const visto: Record<string, number> = {}
  for (const n of mao) visto[n] = 0
  compradas.forEach((n, k) => {
    if (!(n in visto)) visto[n] = Math.min(k + 2, ultimoTurno)
  })
  return visto
}

/** Um resumo plausível: mesmo formato da ponte, números de mesa de Commander de quatro. */
function resumoFalso(r: RodadaFalsa, a: Agenda): ResumoDaPartida {
  const aleatorio = mulberry32(hash(`${r.id}:${a.indice}`))
  const mesa = r.pedido.mesas[a.mesa]
  const posicao = mesa.posicao
  const deck = r.pedido.deck.cartas
  const sorte = aleatorio()
  const vencedor = sorte < 0.04 ? null : sorte < 0.37 ? posicao : (posicao + 1 + Math.floor(aleatorio() * 3)) % JOGADORES_NA_MESA
  const rounds = vencedor === posicao ? 6 + Math.floor(aleatorio() * 7) : 7 + Math.floor(aleatorio() * 8)
  const saida = vencedor === posicao || vencedor === null ? rounds : Math.max(3, rounds - Math.floor(aleatorio() * 4))

  const ordem = deck.slice()
  for (let i = ordem.length - 1; i > 0; i--) {
    const j = Math.floor(aleatorio() * (i + 1))
    ;[ordem[i], ordem[j]] = [ordem[j], ordem[i]]
  }
  const venceu = vencedor === posicao
  if (venceu) puxarParaAMao(ordem, AJUDA_CEDO, aleatorio)
  else puxarParaAMao(ordem, PESA_CEDO, aleatorio)
  if (aleatorio() < 0.5) puxarParaAMao(ordem, PRESA_NA_MAO, aleatorio)
  const mulligans = aleatorio() < 0.75 ? 0 : aleatorio() < 0.8 ? 1 : 2
  const mao = ordem.slice(0, 7)
  const compradas = ordem.slice(7, 7 + saida - 1 + Math.floor(aleatorio() * 3))
  const mortas = new Set(deck.filter((n) => !TERRENO.test(n) && (hash(n) % 23 === 0 || IA_NAO_JOGA.has(n) || n === PRESA_NA_MAO)))
  const conjuradas = [...mao, ...compradas].filter((n) => !TERRENO.test(n) && !mortas.has(n) && aleatorio() < (vencedor === posicao ? 0.78 : 0.6))
  let campo = 0
  let naMao = mao.filter((n) => TERRENO.test(n)).length
  const porTurno: number[] = []
  for (let t = 0; t < saida; t++) {
    if (t > 0 && compradas[t - 1] !== undefined && TERRENO.test(compradas[t - 1])) naMao += 1
    if (naMao > 0) {
      campo += 1
      naMao -= 1
    }
    porTurno.push(campo)
  }
  const voltaDoComandante = porTurno.findIndex((n) => n >= 4)
  const meu: AssentoDoResumo = {
    seat: posicao,
    name: r.pedido.deck.nome,
    won: vencedor === posicao,
    lossReason: vencedor === posicao || vencedor === null ? null : pesoDoMotivo(aleatorio()),
    finalLife: vencedor === posicao ? 10 + Math.floor(aleatorio() * 25) : 0,
    mulligans,
    openingHand: mao,
    landsInOpeningHand: mao.filter((n) => TERRENO.test(n)).length,
    landsByTurn: porTurno,
    commanderCastTurns: voltaDoComandante < 0 ? [] : [voltaDoComandante * JOGADORES_NA_MESA + posicao + 1],
    drawn: contar(compradas),
    cast: contar(conjuradas),
    landsPlayed: {},
    damageDealt: Math.floor(aleatorio() * 60),
    aiUnplayable: [...new Set(deck.filter((n) => IA_NAO_JOGA.has(n)))],
    firstSeen: turnoVisto(mao, compradas, saida),
  }
  const seats: AssentoDoResumo[] = []
  for (let s = 0; s < JOGADORES_NA_MESA; s++) {
    if (s === posicao) {
      seats.push(meu)
      continue
    }
    const nome = mesa.oponentes[s < posicao ? s : s - 1]
    seats.push({
      ...meu,
      seat: s,
      name: nome,
      won: s === vencedor,
      lossReason: s === vencedor || vencedor === null ? null : 'life',
      openingHand: [],
      drawn: {},
      cast: {},
      commanderCastTurns: [],
      aiUnplayable: [],
      firstSeen: {},
    })
  }
  return { winnerSeat: vencedor, turns: rounds * JOGADORES_NA_MESA, rounds, seats }
}

function rodadaNoInstante(r: RodadaFalsa, agora: number, faixaMs: [number, number]): RodadaApi {
  const parada = r.canceladaEm ?? Infinity
  const partidas: PartidaDaRodadaApi[] = []
  for (const a of agendar(r, faixaMs)) {
    // A substituta só existe depois que a original falhou.
    if (a.substitutaDe !== null) {
      const original = partidas.find((p) => p.indice === a.substitutaDe)
      if (original === undefined || original.estado !== 'falhou') continue
    }
    const mesa = r.pedido.mesas[a.mesa]
    const base = { indice: a.indice, oponentes: mesa.oponentes, posicao: mesa.posicao, substitutaDe: a.substitutaDe, erro: null, resumo: null }
    const corte = Math.min(agora, parada)
    if (corte < a.inicio || (parada < a.fim && agora >= parada)) {
      partidas.push({ ...base, estado: 'esperando', turno: null, duracaoMs: null })
    } else if (corte < a.fim) {
      const progresso = (corte - a.inicio) / (a.fim - a.inicio)
      partidas.push({ ...base, estado: 'rodando', turno: 1 + Math.floor(progresso * 36), duracaoMs: Math.round(corte - a.inicio) })
    } else if (a.falha) {
      partidas.push({
        ...base,
        estado: 'falhou',
        turno: 43,
        duracaoMs: Math.round(a.fim - a.inicio),
        erro: 'o Forge passou do tempo limite de 3 min sem terminar o turno',
      })
    } else {
      // A duração mostrada é a de uma partida de verdade (4 a 5 min), qualquer
      // que seja o ritmo acelerado da fixture.
      const fracao = (a.fim - a.inicio - faixaMs[0]) / Math.max(1, faixaMs[1] - faixaMs[0])
      partidas.push({ ...base, estado: 'pronta', turno: null, duracaoMs: Math.round(240_000 + fracao * 60_000), resumo: resumoFalso(r, a) })
    }
  }
  const prontas = partidas.filter((p) => p.estado === 'pronta').length
  const acabou = prontas >= r.pedido.mesas.length || partidas.every((p) => p.estado === 'pronta' || p.estado === 'falhou')
  return {
    id: r.id,
    estado: r.canceladaEm !== null ? 'cancelada' : acabou ? 'pronta' : 'rodando',
    total: r.pedido.mesas.length,
    partidas,
  }
}

/** Para a fixture: `sessionStorage`, ou um mapa em memória onde ele não existe. */
function armazenamentoDaSessao(): Armazenamento {
  try {
    if (typeof window !== 'undefined' && window.sessionStorage) return window.sessionStorage
  } catch {
    // cai no mapa
  }
  const mapa = new Map<string, string>()
  return { getItem: (k) => mapa.get(k) ?? null, setItem: (k, v) => void mapa.set(k, v) }
}

export interface OpcoesDoServidorFalso {
  armazenamento: Armazenamento
  faixaMs: [number, number]
  /** A partida que falha em cada rodada nova (a 9ª, como no protótipo). */
  falha: number | null
  agora?: () => number
}

export function servidorFalso(o: OpcoesDoServidorFalso): ClienteDoLab & { semear: (r: RodadaFalsa) => void } {
  const agora = o.agora ?? (() => Date.now())
  const ler = (): Record<string, RodadaFalsa> => {
    try {
      return JSON.parse(o.armazenamento.getItem(CHAVE_DO_SERVIDOR) ?? '{}') as Record<string, RodadaFalsa>
    } catch {
      return {}
    }
  }
  const gravar = (todas: Record<string, RodadaFalsa>): void => o.armazenamento.setItem(CHAVE_DO_SERVIDOR, JSON.stringify(todas))
  const esperar = (): Promise<void> => new Promise((resolver) => window.setTimeout(resolver, 120))

  return {
    semear(r) {
      gravar({ ...ler(), [r.id]: r })
    },
    async criar(pedido: PedidoDeRodada) {
      await esperar()
      const id = `fx-${agora().toString(36)}`
      const r: RodadaFalsa = {
        id,
        criadaEm: agora(),
        canceladaEm: null,
        semente: hash(id),
        falha: o.falha,
        pedido: {
          deck: { nome: pedido.deck.deckName ?? 'Baralho', cartas: (pedido.deck.deckList ?? []).flatMap((c) => Array.from({ length: c.count }, () => c.name)) },
          mesas: pedido.mesas.map((m) => ({ oponentes: m.oponentes.map((a) => a.deckName ?? 'Oponente'), posicao: m.posicao })),
        },
      }
      gravar({ ...ler(), [id]: r })
      return id
    },
    async consultar(id) {
      await esperar()
      const r = ler()[id]
      return r === undefined ? null : rodadaNoInstante(r, agora(), o.faixaMs)
    },
    async cancelar(id) {
      await esperar()
      const todas = ler()
      const r = todas[id]
      if (r !== undefined && r.canceladaEm === null) gravar({ ...todas, [id]: { ...r, canceladaEm: agora() } })
    },
  }
}

// ---------------------------------------------------------------------------
// Cenários
// ---------------------------------------------------------------------------

function rodadaFalsa(id: string, b: Baralho, criadaEm: number, falha: number | null, ids: string[]): RodadaFalsa {
  const mesas = sortearMesas(hash(id), ids)
  const nomes = new Map(BARALHOS_DA_FIXTURE.map((x) => [x.id, x.nome]))
  return {
    id,
    criadaEm,
    canceladaEm: null,
    semente: hash(id),
    falha,
    pedido: {
      deck: { nome: b.nome, cartas: b.principal.flatMap((e) => Array.from({ length: e.quantidade }, () => e.carta.nome)) },
      mesas: mesas.map((m) => ({ oponentes: m.oponentes.map((x) => nomes.get(x) ?? x), posicao: m.posicao })),
    },
  }
}

const HORA = 3_600_000
const DIA = 24 * HORA

/** Roda uma rodada inteira (ou até `agora`) no servidor falso e guarda como a tela guardaria. */
function semearRodada(
  dados: DadosDoLab,
  servidor: ReturnType<typeof servidorFalso>,
  b: Baralho,
  id: string,
  criadaEm: number,
  agora: number,
  falha: number | null,
  faixaMs: [number, number],
): DadosDoLab {
  const ids = BARALHOS_DA_FIXTURE.filter((x) => x.id !== b.id).map((x) => x.id)
  const r = rodadaFalsa(id, b, criadaEm, falha, ids)
  servidor.semear(r)
  const nomes: Record<string, string> = {}
  for (const x of BARALHOS_DA_FIXTURE) nomes[x.id] = x.nome
  const ativa = { id, deckId: b.id, hash: hashDaVersao(b), iniciadaEm: new Date(criadaEm).toISOString(), mesas: sortearMesas(hash(id), ids), nomes }
  let d = registrarInicio(dados, { ativa, linhas: linhasDaVersao(b), editadaEm: new Date(criadaEm - DIA).toISOString(), total: 20 })
  d = incorporarResposta(d, rodadaNoInstante(r, agora, faixaMs), new Date(Math.min(agora, criadaEm + 33 * 60_000)).toISOString()).dados
  return d
}

/** A fonte da tela na fixture: baralhos de mentira, histórico na sessão, servidor falso. */
export function fonteDaFixtureDoLab(cenario: CenarioDoLab): FonteDoLab {
  const sessao = armazenamentoDaSessao()
  const lento = new URLSearchParams(window.location.search).get('ritmo') === 'lento'
  const faixaMs: [number, number] = lento ? [20_000, 40_000] : [5_000, 11_000]
  const servidor = servidorFalso({ armazenamento: sessao, faixaMs, falha: 8 })
  const armazenamento: Armazenamento = {
    getItem: (k) => sessao.getItem(k === CHAVE_DO_LAB ? `${CHAVE_DO_LAB}.fixture` : k),
    setItem: (k, v) => sessao.setItem(k === CHAVE_DO_LAB ? `${CHAVE_DO_LAB}.fixture` : k, v),
  }

  if (armazenamento.getItem(CHAVE_DO_LAB) === null) {
    const agora = Date.now()
    const krenko = BARALHOS_DA_FIXTURE[0]
    let d: DadosDoLab = { ...LAB_VAZIO, baralhoEmTeste: krenko.id }
    if (cenario !== 'vazio') {
      VERSOES_DO_KRENKO.forEach((troca, i) => {
        const antigo = baralhoDe(ESPECIES[0], troca)
        const quando = agora - (20 - i * 6) * DIA
        d = semearRodada(d, servidor, antigo, `fx-antiga-${i + 1}`, quando, quando + HORA, null, [240_000, 300_000])
      })
    }
    if (cenario === 'pronto') d = semearRodada(d, servidor, krenko, 'fx-pronta', agora - 2 * HORA, agora, 8, [240_000, 300_000])
    if (cenario === 'rodando') {
      const ids = BARALHOS_DA_FIXTURE.filter((x) => x.id !== krenko.id).map((x) => x.id)
      d = semearRodada(d, servidor, krenko, 'fx-rodando', agora - 26_000, agora, 8, faixaMs)
      d = { ...d, ativa: { id: 'fx-rodando', deckId: krenko.id, hash: hashDaVersao(krenko), iniciadaEm: new Date(agora - 26_000).toISOString(), mesas: sortearMesas(hash('fx-rodando'), ids), nomes: Object.fromEntries(BARALHOS_DA_FIXTURE.map((x) => [x.id, x.nome])) } }
    }
    if (cenario === 'perdida') {
      const ids = BARALHOS_DA_FIXTURE.filter((x) => x.id !== krenko.id).map((x) => x.id)
      d = registrarInicio(d, {
        ativa: { id: 'fx-sumiu', deckId: krenko.id, hash: hashDaVersao(krenko), iniciadaEm: new Date(agora - 600_000).toISOString(), mesas: sortearMesas(1, ids), nomes: {} },
        linhas: linhasDaVersao(krenko),
        editadaEm: krenko.atualizadoEm,
        total: 20,
      })
    }
    gravarLab(d, armazenamento)
  }

  return {
    cliente: servidor,
    armazenamento,
    lerBaralhos: () => BARALHOS_DA_FIXTURE.slice(),
    semente: () => hash(String(Date.now())),
  }
}
