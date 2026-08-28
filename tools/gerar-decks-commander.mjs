// Gerador de baralhos de Commander (1x1/1x3), a partir do catalogo local
// (data/catalog.db, espelho do Scryfall importado por mtg-import) e da API
// publica do Scryfall.
//
// Por que Scryfall e nao Moxfield/EDHREC: os dois devolvem 403 para cliente
// nao aprovado; Scryfall e documentado e devolve 200. Decisao explicita do
// dono do projeto.
//
// O comandante sai de duas fontes que se confirmam: o catalogo local decide
// QUEM E ELEGIVEL (criatura lendaria, playable=1, "commander" nao-banido), e a
// busca ao vivo do Scryfall (`is:commander f:commander`, a mesma query que a
// documentacao deles descreve) decide QUAL PAGINA da lista real de comandantes
// this run vai sortear — sem isso o sorteio seria só sobre o que o catalogo
// local ja sabia, e a tarefa pede "a partir da API publica do Scryfall".
//
// O corpo do deck (99 cartas) vem inteiro do catalogo local: os dados de
// oracle_text/type_line/color_identity ali já são os do Scryfall (importados
// por mtg-import), e usá-los evita martelar a API com uma busca por categoria
// por baralho gerado — a mesma informação, sem repetir a chamada de rede.
//
// O CRIVO QUE IMPORTA: só entra carta que existe em data/catalog.db com
// playable=1 E legal (ou restricted) em Commander no campo `legalities` — um
// baralho que o motor não sabe jogar, ou que a mesa recusaria por banimento,
// não serve para testar jogabilidade nenhuma.
//
//   node tools/gerar-decks-commander.mjs [--seed=1] [--count=1]
//     [--db=data/catalog.db] [--out=data/decks-gerados] [--offline]
//
// --offline pula as duas chamadas de rede (pool de comandantes + confirmação)
// e sorteia só dentro do catalogo local — util quando a rede cai, e é o modo
// totalmente reprodutível: sem rede, o mesmo --seed sobre o mesmo catalog.db
// sempre gera o mesmo baralho. Com rede, a ESCOLHA continua determinística
// pela semente, mas o universo de comandantes que o Scryfall devolve muda com
// o tempo (sets novos, banimento) — reprodutibilidade honesta, não absoluta.

import { DatabaseSync } from 'node:sqlite'
import { existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const USER_AGENT = 'MTGPRO-GeradorDeBaralhosCommander/1.0 (+uso interno, projeto Jogo Magic)'
const ESPACAMENTO_MS = 120 // Scryfall pede >=50-100ms entre chamadas; usamos folga.
const ORDEM_WUBRG = ['W', 'U', 'B', 'R', 'G']
const NOME_DO_BASICO = { W: 'Plains', U: 'Island', B: 'Swamp', R: 'Mountain', G: 'Forest' }

// ---------------------------------------------------------------------------
// PRNG determinístico (mulberry32) — nada de Math.random: o mesmo --seed tem
// que produzir o mesmo baralho.
// ---------------------------------------------------------------------------

function mulberry32(semente) {
  let t = semente >>> 0
  return function rng() {
    t += 0x6d2b79f5
    let r = Math.imul(t ^ (t >>> 15), 1 | t)
    r ^= r + Math.imul(r ^ (r >>> 7), 61 | r)
    return ((r ^ (r >>> 14)) >>> 0) / 4294967296
  }
}

/** Semente do baralho `indice` dentro de uma execução — mesma ideia de
 * `seat_seed` em `crates/mtg-server/src/sim.rs`: função pura da semente base,
 * diferente por índice, para gerar N baralhos numa corrida sem repetir. */
function sementeDoBaralho(base, indice) {
  return (base ^ Math.imul(indice + 1, 0x9e3779b1)) >>> 0
}

function embaralhar(rng, lista) {
  const copia = lista.slice()
  for (let i = copia.length - 1; i > 0; i -= 1) {
    const j = Math.floor(rng() * (i + 1))
    ;[copia[i], copia[j]] = [copia[j], copia[i]]
  }
  return copia
}

/** Amostra sem reposição, determinística dado `rng`. */
function sortear(rng, lista, quantidade) {
  return embaralhar(rng, lista).slice(0, Math.max(0, quantidade))
}

/** Divide `total` em partes inteiras segundo `proporcoes` (mapa chave→peso),
 * pelo método do maior resto — a soma das partes bate `total` exatamente. */
function distribuirProporcoes(total, proporcoes) {
  const chaves = Object.keys(proporcoes)
  const brutos = chaves.map((k) => total * proporcoes[k])
  const base = brutos.map(Math.floor)
  const jaAlocado = base.reduce((a, b) => a + b, 0)
  let resto = total - jaAlocado
  const porFracao = chaves
    .map((k, i) => ({ k, fracao: brutos[i] - base[i] }))
    .sort((a, b) => b.fracao - a.fracao)
  const saida = Object.fromEntries(chaves.map((k, i) => [k, base[i]]))
  for (let i = 0; resto > 0; i += 1, resto -= 1) {
    saida[porFracao[i % chaves.length].k] += 1
  }
  return saida
}

// ---------------------------------------------------------------------------
// Scryfall — só duas chamadas por baralho: a página da busca de comandante, e
// a confirmação por nome exato. Tudo espaçado por `ESPACAMENTO_MS`.
// ---------------------------------------------------------------------------

let ultimaChamada = 0

async function dormeSeRecente() {
  const espera = ultimaChamada + ESPACAMENTO_MS - Date.now()
  if (espera > 0) await new Promise((r) => setTimeout(r, espera))
  ultimaChamada = Date.now()
}

async function scryfallFetch(url) {
  await dormeSeRecente()
  const resposta = await fetch(url, {
    headers: { 'User-Agent': USER_AGENT, Accept: 'application/json;q=0.9,*/*;q=0.1' },
  })
  if (!resposta.ok) {
    throw new Error(`Scryfall respondeu ${resposta.status} para ${url}`)
  }
  return resposta.json()
}

const QUERY_COMANDANTE = 'is:commander f:commander'

/** Busca UMA página da lista real de comandantes do Scryfall e devolve os
 * nomes nela — a página é escolhida pela semente, então o número de chamadas
 * não cresce com o tamanho da lista (milhares de cartas, uma paginação só). */
async function buscarPaginaDeComandantes(rng) {
  const primeira = await scryfallFetch(
    `https://api.scryfall.com/cards/search?q=${encodeURIComponent(QUERY_COMANDANTE)}&order=name`,
  )
  const tamanhoDaPagina = primeira.data.length
  if (tamanhoDaPagina === 0) return []
  const totalDePaginas = Math.max(1, Math.ceil(primeira.total_cards / tamanhoDaPagina))
  const paginaAlvo = 1 + Math.floor(rng() * totalDePaginas)
  const pagina =
    paginaAlvo === 1
      ? primeira
      : await scryfallFetch(
          `https://api.scryfall.com/cards/search?q=${encodeURIComponent(QUERY_COMANDANTE)}&order=name&page=${paginaAlvo}`,
        )
  return pagina.data.map((c) => c.name)
}

/** Confirma um comandante por nome exato — pega a identidade de cor canônica
 * e reconfirma que "commander" está legal. `null` em qualquer falha (rede,
 * carta não encontrada por nome composto de face dupla, etc): quem chama cai
 * de volta nos dados do catálogo local, que já passaram pelo mesmo crivo. */
async function confirmarComandante(nome) {
  try {
    const carta = await scryfallFetch(
      `https://api.scryfall.com/cards/named?exact=${encodeURIComponent(nome)}`,
    )
    const legal = carta.legalities?.commander
    if (legal !== 'legal' && legal !== 'restricted') return null
    const identidade = Array.isArray(carta.color_identity) ? carta.color_identity.join('') : null
    if (identidade === null) return null
    return { identidade }
  } catch {
    return null
  }
}

// ---------------------------------------------------------------------------
// Catálogo local (data/catalog.db) — fonte de verdade do que o motor sabe
// jogar. Ver crates/mtg-db (coluna `playable`) e crates/mtg-format/src/
// scryfall_legality.rs (mesmo formato de `legalities`).
// ---------------------------------------------------------------------------

function legalEmCommander(legalitiesJson) {
  if (!legalitiesJson) return false
  let obj
  try {
    obj = JSON.parse(legalitiesJson)
  } catch {
    return false
  }
  const veredito = obj.commander
  return veredito === 'legal' || veredito === 'restricted'
}

const CAMPOS_CARTA =
  'name, type_line_text, oracle_text, color_identity, legalities, mana_value'

/** Criaturas lendárias jogáveis e legais como comandante. Fica de fora a
 * cláusula "ou carta com 'can be your commander'" do enunciado — cobrir
 * planeswalker-comandante exigiria uma segunda regra de identidade e de
 * checagem de tipo que este gerador não implementa; ver relatório. */
function carregarCandidatosAComandante(db) {
  const linhas = db
    .prepare(
      `SELECT ${CAMPOS_CARTA} FROM cards
       WHERE playable = 1
         AND type_line_text LIKE '%Legendary%'
         AND type_line_text LIKE '%Creature%'
       ORDER BY name`,
    )
    .all()
  return linhas
    .filter((c) => legalEmCommander(c.legalities))
    // Comandante sem cor (ex.: Kozilek, the Great Distortion) deixaria a base
    // de terrenos do corpo do deck num caso à parte (só incolor produz mana
    // incolor); este gerador não cobre esse caso.
    .filter((c) => typeof c.color_identity === 'string' && c.color_identity.length > 0)
}

/** Todo o resto do catálogo jogável e legal em Commander — o pool de onde o
 * corpo de 99 cartas é sorteado. */
function carregarPoolJogavel(db) {
  return db
    .prepare(`SELECT ${CAMPOS_CARTA} FROM cards WHERE playable = 1 ORDER BY name`)
    .all()
    .filter((c) => legalEmCommander(c.legalities))
}

// ---------------------------------------------------------------------------
// Categorização de carta — heurística sobre type_line/oracle_text, o
// suficiente para separar terreno, rampa, remoção e compra do resto.
// ---------------------------------------------------------------------------

const RE_TERRENO = /\bLand\b/
const RE_BASICO = /\bBasic\b/
const RE_CRIATURA = /\bCreature\b/
const RE_ARTEFATO_OU_CRIATURA = /\b(Artifact|Creature)\b/
const RE_PRODUZ_MANA = /add \{/i
const RE_BUSCA_TERRENO = /search your library for a[^.]*\bland\b/i
const RE_REMOCAO = /(destroy target|exile target|deals? \d+ damage to (target|each|any))/i
const RE_COMPRA = /draw (a card|two cards|three cards|[0-9]+ cards?)/i

function ehTerreno(carta) {
  return RE_TERRENO.test(carta.type_line_text)
}

function ehBasico(carta) {
  return RE_BASICO.test(carta.type_line_text)
}

function ehCriatura(carta) {
  return RE_CRIATURA.test(carta.type_line_text)
}

function ehRampa(carta) {
  const texto = carta.oracle_text || ''
  if (RE_BUSCA_TERRENO.test(texto)) return true
  return (carta.mana_value ?? 99) <= 3 && RE_ARTEFATO_OU_CRIATURA.test(carta.type_line_text) && RE_PRODUZ_MANA.test(texto)
}

function ehRemocao(carta) {
  return RE_REMOCAO.test(carta.oracle_text || '')
}

function ehCompra(carta) {
  return RE_COMPRA.test(carta.oracle_text || '')
}

/** `true` se a identidade da carta (string WUBRG) cabe inteira na identidade
 * do comandante (CR 903.5c). */
function identidadeCabe(identidadeCarta, comandanteSet) {
  for (const cor of identidadeCarta) {
    if (!comandanteSet.has(cor)) return false
  }
  return true
}

// ---------------------------------------------------------------------------
// Montagem do corpo do deck (99 cartas): terrenos, rampa, e o resto dividido
// entre remoção, compra e criatura — na proporção pedida pelo enunciado.
// ---------------------------------------------------------------------------

function distribuirBasicos(quantidade, cores) {
  if (cores.length === 0 || quantidade <= 0) return []
  const pesos = Object.fromEntries(cores.map((c) => [c, 1 / cores.length]))
  const contagem = distribuirProporcoes(quantidade, pesos)
  return cores
    .filter((c) => contagem[c] > 0)
    .map((c) => [NOME_DO_BASICO[c], contagem[c]])
}

/** Monta as 99 cartas da biblioteca (sem o comandante). Lança erro — nunca
 * escreve um deck curto em silêncio — se o catálogo não tiver pool suficiente
 * para a identidade sorteada. */
function montarCorpo(rng, comandante, identidade, poolJogavel) {
  const idSet = new Set(identidade.split(''))
  const naIdentidade = (carta) =>
    carta.name !== comandante && identidadeCabe(carta.color_identity || '', idSet)

  const candidatos = poolJogavel.filter(naIdentidade)

  const terrenosNaoBasicos = candidatos.filter((c) => ehTerreno(c) && !ehBasico(c))
  const semTerreno = candidatos.filter((c) => !ehTerreno(c))
  const rampaPool = semTerreno.filter(ehRampa)
  const resto = semTerreno.filter((c) => !ehRampa(c))
  const removalPool = resto.filter(ehRemocao)
  const compraPool = resto.filter((c) => ehCompra(c) && !ehRemocao(c))
  const criaturaPool = resto.filter((c) => ehCriatura(c) && !ehRemocao(c) && !ehCompra(c))
  const outroPool = resto.filter((c) => !ehCriatura(c) && !ehRemocao(c) && !ehCompra(c))

  // Alvos do enunciado: 36-38 terrenos, 10-12 rampa, resto dividido.
  const totalTerrenos = 36 + Math.floor(rng() * 3)
  const totalRampa = 10 + Math.floor(rng() * 3)

  const qtdNaoBasicos = Math.min(terrenosNaoBasicos.length, 2 + Math.floor(rng() * 4))
  const escolhidosNaoBasicos = sortear(rng, terrenosNaoBasicos, qtdNaoBasicos)
  const usados = new Set(escolhidosNaoBasicos.map((c) => c.name))

  const qtdBasicos = totalTerrenos - escolhidosNaoBasicos.length
  const cadaBasico = distribuirBasicos(qtdBasicos, [...idSet].filter((c) => ORDEM_WUBRG.includes(c)))

  const escolhidosRampa = sortear(
    rng,
    rampaPool.filter((c) => !usados.has(c.name)),
    Math.min(totalRampa, rampaPool.length),
  )
  escolhidosRampa.forEach((c) => usados.add(c.name))

  const faltam = 99 - qtdBasicos - escolhidosNaoBasicos.length - escolhidosRampa.length
  const alvoResto = distribuirProporcoes(faltam, {
    remocao: 0.2,
    compra: 0.15,
    criatura: 0.55,
    outro: 0.1,
  })

  const pools = { remocao: removalPool, compra: compraPool, criatura: criaturaPool, outro: outroPool }
  const escolhidosResto = []
  for (const chave of ['remocao', 'compra', 'criatura', 'outro']) {
    const disponiveis = pools[chave].filter((c) => !usados.has(c.name))
    const pego = sortear(rng, disponiveis, Math.min(alvoResto[chave], disponiveis.length))
    pego.forEach((c) => usados.add(c.name))
    escolhidosResto.push(...pego)
  }
  // Déficit de uma categoria (ex.: pouca compra na identidade) é preenchido
  // pelas outras, em vez de entregar um deck com menos de 99 cartas.
  for (const chave of ['criatura', 'outro', 'remocao', 'compra']) {
    if (escolhidosResto.length >= faltam) break
    const pool = pools[chave] ?? []
    const disponiveis = pool.filter((c) => !usados.has(c.name))
    const need = faltam - escolhidosResto.length
    const pego = sortear(rng, disponiveis, Math.min(need, disponiveis.length))
    pego.forEach((c) => usados.add(c.name))
    escolhidosResto.push(...pego)
  }

  const cartas = [
    ...cadaBasico,
    ...escolhidosNaoBasicos.map((c) => [c.name, 1]),
    ...escolhidosRampa.map((c) => [c.name, 1]),
    ...escolhidosResto.map((c) => [c.name, 1]),
  ]
  const total = cartas.reduce((soma, [, qtd]) => soma + qtd, 0)
  if (total !== 99) {
    throw new Error(
      `identidade ${identidade}: catálogo local não tem cartas suficientes para 99 ` +
        `(montei ${total}; faltaram ${99 - total}). Comandante: ${comandante}`,
    )
  }
  return cartas
}

// ---------------------------------------------------------------------------
// Um baralho inteiro
// ---------------------------------------------------------------------------

async function gerarBaralho({ rng, comandantesLocais, poolJogavel, offline }) {
  let poolDeNomes = []
  if (!offline) {
    try {
      const nomesDaPagina = await buscarPaginaDeComandantes(rng)
      const localPorNome = new Map(comandantesLocais.map((c) => [c.name.toLowerCase(), c]))
      poolDeNomes = nomesDaPagina
        .map((n) => localPorNome.get(n.toLowerCase()))
        .filter((c) => c !== undefined)
    } catch (err) {
      console.error(`aviso: busca de comandante no Scryfall falhou (${err.message}) — caindo no catálogo local`)
    }
  }
  const lista = poolDeNomes.length > 0 ? poolDeNomes : comandantesLocais
  if (lista.length === 0) {
    throw new Error('nenhum comandante candidato no catálogo local (playable=1, legendary creature, commander legal)')
  }
  const escolhido = lista[Math.floor(rng() * lista.length)]

  let identidade = escolhido.color_identity
  let fonteDaIdentidade = 'catálogo local'
  if (!offline) {
    const confirmado = await confirmarComandante(escolhido.name)
    if (confirmado !== null) {
      identidade = confirmado.identidade
      fonteDaIdentidade = 'Scryfall (confirmado por nome exato)'
    } else {
      console.error(`aviso: não confirmei "${escolhido.name}" no Scryfall — usando identidade do catálogo local`)
    }
  }

  const cartas = montarCorpo(rng, escolhido.name, identidade, poolJogavel)
  return { comandante: escolhido.name, identidade, fonteDaIdentidade, cartas }
}

// ---------------------------------------------------------------------------
// Saída em texto — mesmo formato que `web/src/components/editor/deckText.ts`
// já sabe importar: comentário `//`, seções `Commander` e `Deck`, uma carta
// por linha como "<quantidade> <nome>".
// ---------------------------------------------------------------------------

function montarTexto(baralho) {
  const linhas = [`// Commander gerado — ${baralho.comandante} (${baralho.identidade || 'C'})`, '']
  linhas.push('Commander', `1 ${baralho.comandante}`, '')
  linhas.push('Deck')
  const ordenado = [...baralho.cartas].sort((a, b) => a[0].localeCompare(b[0], 'en'))
  for (const [nome, quantidade] of ordenado) linhas.push(`${quantidade} ${nome}`)
  return `${linhas.join('\n')}\n`
}

function slug(nome) {
  return nome
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

function parseArgs(argv) {
  const args = {
    seed: 1,
    count: 1,
    db: process.env.MTG_DB_PATH || 'data/catalog.db',
    out: 'data/decks-gerados',
    offline: false,
  }
  for (const bruto of argv) {
    if (!bruto.startsWith('--')) throw new Error(`argumento inesperado: ${bruto}`)
    const [chave, valor] = bruto.slice(2).split('=')
    if (chave === 'seed') args.seed = Number(valor)
    else if (chave === 'count') args.count = Number(valor)
    else if (chave === 'db') args.db = valor
    else if (chave === 'out') args.out = valor
    else if (chave === 'offline') args.offline = true
    else throw new Error(`opção desconhecida: --${chave}`)
  }
  if (!Number.isInteger(args.seed)) throw new Error('--seed precisa ser inteiro')
  if (!Number.isInteger(args.count) || args.count < 1) throw new Error('--count precisa ser inteiro >= 1')
  return args
}

async function main() {
  const args = parseArgs(process.argv.slice(2))
  if (!existsSync(args.db)) {
    throw new Error(
      `catálogo não encontrado em "${args.db}" — use --db=<caminho> ou a variável MTG_DB_PATH`,
    )
  }

  const db = new DatabaseSync(args.db, { readOnly: true })
  try {
    const comandantesLocais = carregarCandidatosAComandante(db)
    const poolJogavel = carregarPoolJogavel(db)
    console.error(
      `catálogo: ${poolJogavel.length} cartas jogáveis e legais em commander, ` +
        `${comandantesLocais.length} candidatas a comandante`,
    )

    mkdirSync(args.out, { recursive: true })

    for (let i = 0; i < args.count; i += 1) {
      const rng = mulberry32(sementeDoBaralho(args.seed, i))
      const baralho = await gerarBaralho({
        rng,
        comandantesLocais,
        poolJogavel,
        offline: args.offline,
      })
      const nomeArquivo = `${String(i + 1).padStart(2, '0')}-${slug(baralho.comandante)}.txt`
      const caminho = join(args.out, nomeArquivo)
      writeFileSync(caminho, montarTexto(baralho))
      console.log(
        `[${i + 1}/${args.count}] ${baralho.comandante} (${baralho.identidade || 'C'}, ` +
          `${baralho.fonteDaIdentidade}) -> ${caminho}`,
      )
    }
  } finally {
    db.close()
  }
}

main().catch((err) => {
  console.error(`erro: ${err.message}`)
  process.exitCode = 1
})
