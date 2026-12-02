/**
 * O EDHREC e os decks prontos sem servidor e sem internet:
 *
 *   ?fixture=edhrec          respostas falsas no formato do contrato
 *   ?fixture=edhrec-cache    as mesmas, vindas de um cache de 20 dias atrás
 *   ?fixture=edhrec-falha    toda rota responde 503, como sem rede e sem cache
 *
 * Com a fixture ligada, a resolução das cartas também é falsa: nenhuma carta é
 * achada no catálogo, então todas entram pelo nome (fora do catálogo). Serve
 * para ver a tela e o fluxo, não o catálogo.
 */
import type { CardSummary } from '../net/api'
import type { DependenciasDeResolucao } from '../components/editor/resolverImportacao'

export type ModoDaFixtureEdhrec = 'normal' | 'cache' | 'falha'

const MODOS: Record<string, ModoDaFixtureEdhrec> = {
  edhrec: 'normal',
  'edhrec-cache': 'cache',
  'edhrec-falha': 'falha',
}

export const FIXTURE_EDHREC: ModoDaFixtureEdhrec | null =
  typeof window === 'undefined' ? null : MODOS[new URLSearchParams(window.location.search).get('fixture') ?? ''] ?? null

const ATRASO_MS = 350
const DIA_MS = 86_400_000

function esperar<T>(valor: () => T): Promise<T> {
  return new Promise((resolver, rejeitar) => {
    window.setTimeout(() => {
      try {
        resolver(valor())
      } catch (erro: unknown) {
        rejeitar(erro)
      }
    }, ATRASO_MS)
  })
}

/** Como o servidor: `daCache` em toda resposta lida do disco, fresca ou velha; a idade está na data. */
function carimbo(): { atualizadoEm: string; daCache: boolean } {
  if (FIXTURE_EDHREC === 'cache') return { atualizadoEm: new Date(Date.now() - 20 * DIA_MS).toISOString(), daCache: true }
  return { atualizadoEm: new Date(Date.now() - DIA_MS).toISOString(), daCache: true }
}

/** O corpo de `rota` na fixture, já como JSON cru (o cliente lê igual ao de verdade). */
export function respostaDaFixture(rota: string, nome: string): Promise<unknown> {
  return esperar(() => {
    if (FIXTURE_EDHREC === 'falha') {
      throw new Error('Sem internet e sem cópia guardada do EDHREC. Tente de novo quando a rede voltar.')
    }
    if (rota === 'comandante') return { comandante: nome, slug: nome.toLowerCase().replace(/[^a-z0-9]+/g, '-'), decks: 18342, cartas: CARTAS_DO_COMANDANTE, ...carimbo() }
    if (rota === 'deck-medio') return { comandante: nome, cartas: DECK_MEDIO, ...carimbo() }
    if (rota === 'precons') return { decks: PRECONS, ...carimbo() }
    const precon = PRECONS.find((p) => p.arquivo === nome)
    if (precon === undefined) throw new Error(`Deck pronto ${nome} não existe.`)
    return { nome: precon.nome, comandantes: [precon.comandante], cartas: DECK_MEDIO }
  })
}

/** Nenhuma carta no catálogo: tudo entra pelo nome. */
export const DEPENDENCIAS_DA_FIXTURE: DependenciasDeResolucao = {
  buscarPorNomes: (nomes) => Promise.resolve({ cartas: [], ausentes: [...nomes] }),
  buscarImpressao: () => Promise.resolve(null),
}

export function comandantesDaFixture(texto: string): Promise<CardSummary[]> {
  const t = texto.toLowerCase()
  return esperar(() =>
    COMANDANTES.filter((n) => n.toLowerCase().includes(t))
      .slice(0, 8)
      .map((name) => ({
        oracleId: null,
        name,
        manaCost: '',
        manaValue: 0,
        colors: [],
        typeLine: 'Legendary Creature',
        rarity: 'mythic',
        setCode: '',
        playable: true,
        unsupportedReason: null,
        imageArtCrop: null,
        imageNormal: null,
        oracleText: '',
        power: null,
        toughness: null,
      })),
  )
}

const COMANDANTES = [
  'Krenko, Mob Boss',
  'Atraxa, Praetors’ Voice',
  'Edgar Markov',
  'The Ur-Dragon',
  'Yuriko, the Tiger’s Shadow',
  'Kenrith, the Returned King',
  'Lathril, Blade of the Elves',
  'Meren of Clan Nel Toth',
  'Prosper, Tome-Bound',
  'Muldrotha, the Gravetide',
  'Isshin, Two Heavens as One',
  'Miirym, Sentinel Wyrm',
]

const PRECONS = [
  { arquivo: 'Bloomburrow Animated Army.json', nome: 'Animated Army', colecao: 'Bloomburrow Commander', data: '2024-08-02', comandante: 'Bello, Bard of the Brambles' },
  { arquivo: 'Duskmourn Death Toll.json', nome: 'Death Toll', colecao: 'Duskmourn Commander', data: '2024-09-27', comandante: 'Winter, Cynical Opportunist' },
  { arquivo: 'Duskmourn Endless Punishment.json', nome: 'Endless Punishment', colecao: 'Duskmourn Commander', data: '2024-09-27', comandante: 'Valgavoth, Harrower of Souls' },
  { arquivo: 'Foundations Jumpstart Goblins.json', nome: 'Goblin Tribe Extraordinarily Long Name For Layout Stress', colecao: 'Foundations', data: '2024-11-15', comandante: 'Krenko, Mob Boss' },
  { arquivo: 'Aetherdrift Living Energy.json', nome: 'Living Energy', colecao: 'Aetherdrift Commander', data: '2025-02-14', comandante: 'Saheeli, Radiant Creator' },
  { arquivo: 'Tarkir Dragonstorm Abzan Armor.json', nome: 'Abzan Armor', colecao: 'Tarkir: Dragonstorm Commander', data: '2025-04-11', comandante: 'Felothar the Steadfast' },
]

const CARTAS_DO_COMANDANTE = [
  { nome: 'Sol Ring', inclusao: 0.92, sinergia: 0.01, categoria: 'Artefatos' },
  { nome: 'Arcane Signet', inclusao: 0.86, sinergia: 0.02, categoria: 'Artefatos' },
  { nome: 'Skullclamp', inclusao: 0.54, sinergia: 0.31, categoria: 'Artefatos' },
  { nome: 'Goblin Chieftain', inclusao: 0.66, sinergia: 0.52, categoria: 'Criaturas' },
  { nome: 'Goblin Warchief', inclusao: 0.61, sinergia: 0.49, categoria: 'Criaturas' },
  { nome: 'Skirk Prospector', inclusao: 0.58, sinergia: 0.47, categoria: 'Criaturas' },
  { nome: 'Legion Loyalist', inclusao: 0.33, sinergia: 0.21, categoria: 'Criaturas' },
  { nome: 'Impact Tremors', inclusao: 0.71, sinergia: 0.55, categoria: 'Encantamentos' },
  { nome: 'Purphoros, God of the Forge', inclusao: 0.48, sinergia: 0.37, categoria: 'Encantamentos' },
  { nome: 'Goblin Bombardment', inclusao: 0.64, sinergia: 0.44, categoria: 'Encantamentos' },
  { nome: 'Command Tower', inclusao: 0.42, sinergia: 0, categoria: 'Terrenos' },
  { nome: 'Mountain', inclusao: 0.99, sinergia: 0, categoria: 'Terrenos' },
  { nome: 'Lightning Bolt', inclusao: 0.29, sinergia: 0.05, categoria: 'Mágicas instantâneas' },
  { nome: 'Shock', inclusao: 0.04, sinergia: -0.1, categoria: 'Mágicas instantâneas' },
  // O servidor manda "New Cards" junto; fica fora de "faltam".
  { nome: 'Carta Recém-Lançada', inclusao: 0.31, sinergia: 0.12, categoria: 'New Cards' },
]

const DECK_MEDIO = [
  { nome: 'Krenko, Mob Boss', quantidade: 1 },
  { nome: 'Sol Ring', quantidade: 1 },
  { nome: 'Arcane Signet', quantidade: 1 },
  { nome: 'Skullclamp', quantidade: 1 },
  { nome: 'Goblin Chieftain', quantidade: 1 },
  { nome: 'Goblin Warchief', quantidade: 1 },
  { nome: 'Skirk Prospector', quantidade: 1 },
  { nome: 'Impact Tremors', quantidade: 1 },
  { nome: 'Goblin Bombardment', quantidade: 1 },
  { nome: 'Command Tower', quantidade: 1 },
  { nome: 'Mountain', quantidade: 34 },
  { nome: 'Goblin Instigator', quantidade: 1 },
  { nome: 'Beetleback Chief', quantidade: 1 },
  { nome: 'Mogg War Marshal', quantidade: 1 },
  { nome: 'Siege-Gang Commander', quantidade: 1 },
  { nome: 'Goblin Matron', quantidade: 1 },
  { nome: 'Goblin Recruiter', quantidade: 1 },
  { nome: 'Conspicuous Snoop', quantidade: 1 },
  { nome: 'Goblin King', quantidade: 1 },
  { nome: 'Pashalik Mons', quantidade: 1 },
  { nome: 'Brightstone Ritual', quantidade: 1 },
  { nome: 'Battle Hymn', quantidade: 1 },
  { nome: 'Chaos Warp', quantidade: 1 },
  { nome: 'Blasphemous Act', quantidade: 1 },
  { nome: 'Thought Vessel', quantidade: 1 },
  { nome: 'Mind Stone', quantidade: 1 },
  { nome: 'Fire Diamond', quantidade: 1 },
  { nome: 'Wheel of Misfortune', quantidade: 1 },
  { nome: 'Goblin Rabblemaster', quantidade: 1 },
  { nome: 'Krenko, Tin Street Kingpin', quantidade: 1 },
  { nome: 'Goblin Piledriver', quantidade: 1 },
  { nome: 'Goblin Lackey', quantidade: 1 },
  { nome: 'Muxus, Goblin Grandee', quantidade: 1 },
  { nome: 'Goblin Ringleader', quantidade: 1 },
  { nome: 'Legion Warboss', quantidade: 1 },
  { nome: 'Hellrider', quantidade: 1 },
  { nome: 'Purphoros, God of the Forge', quantidade: 1 },
  { nome: 'Shared Animosity', quantidade: 1 },
  { nome: 'Coat of Arms', quantidade: 1 },
  { nome: 'Throne of the God-Pharaoh', quantidade: 1 },
  { nome: 'Goblin Warchief', quantidade: 1 },
  { nome: 'Sling-Gang Lieutenant', quantidade: 1 },
  { nome: 'Mogg Fanatic', quantidade: 1 },
  { nome: 'Boggart Shenanigans', quantidade: 1 },
  { nome: 'Sticky Fingers', quantidade: 1 },
  { nome: 'Jeska’s Will', quantidade: 1 },
  { nome: 'Deflecting Swat', quantidade: 1 },
  { nome: 'Ruby Medallion', quantidade: 1 },
  { nome: 'Thousand-Year Elixir', quantidade: 1 },
  { nome: 'Lightning Greaves', quantidade: 1 },
  { nome: 'Swiftfoot Boots', quantidade: 1 },
  { nome: 'Rogue’s Passage', quantidade: 1 },
  { nome: 'War Room', quantidade: 1 },
  { nome: 'Castle Embereth', quantidade: 1 },
  { nome: 'Den of the Bugbear', quantidade: 1 },
  { nome: 'Valakut Exploration', quantidade: 1 },
  { nome: 'Commander’s Sphere', quantidade: 1 },
  { nome: 'Gamble', quantidade: 1 },
  { nome: 'Underworld Breach', quantidade: 1 },
  { nome: 'Faithless Looting', quantidade: 1 },
  { nome: 'Vandalblast', quantidade: 1 },
  { nome: 'Embercleave', quantidade: 1 },
  { nome: 'Goblin Sharpshooter', quantidade: 1 },
  { nome: 'Krenko’s Command', quantidade: 1 },
  { nome: 'Dragon Fodder', quantidade: 1 },
]
