'use strict'
/**
 * O QUE O INSTALADOR LEVA PARA O APP NÃO DEPENDER DE NADA NA MÁQUINA:
 * um Java 17 mínimo (jlink do Temurin) e a res mínima do Forge.
 *
 *   target/recursos/jre/        -> <app>/jre/            (bundle.resources)
 *   target/recursos/forge-res/  -> <app>/forge/res-base/
 *     cardsfolder/cardsfolder.zip   todo .txt do cardsfolder num zip só (onde o CardStorageReader do Forge o procura)
 *     editions/ tokenscripts/ formats/ blockdata/ defaults/ ai/ lists/ setlookup/
 *     languages/*.properties        (sem cardnames-*: não faz falta em en-US)
 *     MARCA.json                    de onde esta res veio (o app a copia para a raiz do ambiente, não para res/)
 *   target/recursos/forge-meta/ -> <app>/forge/meta/
 *     res-manifest.json             sha1 do git de cada arquivo, para a diferença com o Forge oficial
 *
 * Usado pelo publicar-versao.cjs; as funções lançam Error e quem chama decide
 * como parar. Testes em recursos-forge.test.cjs.
 */
const { spawnSync } = require('node:child_process')
const crypto = require('node:crypto')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const zlib = require('node:zlib')

const LOCAL = process.env.LOCALAPPDATA || path.join(os.homedir(), 'AppData', 'Local')
const SISTEMA = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32')
/** curl e bsdtar do próprio Windows: nada para instalar. */
const CURL = path.join(SISTEMA, 'curl.exe')
const BSDTAR = path.join(SISTEMA, 'tar.exe')

/**
 * Versão FIXA: build reprodutível e sem surpresa. O sha256 é o do
 * `.sha256.txt` da release e o da API do Adoptium (conferidos iguais em 04/12/2026).
 * Para subir de versão: troque os três campos juntos.
 */
const TEMURIN = {
  versao: '17.0.21.1+2',
  url: 'https://github.com/adoptium/temurin17-binaries/releases/download/jdk-17.0.21.1%2B2/OpenJDK17U-jdk_x64_windows_hotspot_17.0.21.1_2.zip',
  sha256: 'eafba0944f777abdc74d5aad16049c9b5a1275b6ce99e2939ba9f7f3e6f08c87',
}
/** Cache do JDK, fora do repo e do git: o download de 190 MB acontece uma vez só. */
const CACHE_DO_JDK = path.join(LOCAL, 'mtgpro', 'tools', 'temurin-17')

/**
 * O que o jdeps do forge-ponte.jar pediu (medido no plano de 04/12), mais
 * jdk.crypto.ec (TLS com curva elíptica) e jdk.zipfs, que o jdeps não vê
 * porque entram por ServiceLoader. O que o jdeps pedir a mais entra junto.
 */
const MODULOS_DO_PLANO = [
  'java.base',
  'java.compiler',
  'java.desktop',
  'java.management',
  'java.naming',
  'java.net.http',
  'java.scripting',
  'java.security.jgss',
  'java.sql',
  'jdk.crypto.ec',
  'jdk.httpserver',
  'jdk.sctp',
  'jdk.unsupported',
  'jdk.zipfs',
]

/**
 * Res mínima (data/ponte-forge/fase0-ponte.md, seção 2): o que a IA x IA
 * precisou. cardsfolder vai à parte (zip) e languages só com os .properties.
 */
const PASTAS_DA_RES = ['editions', 'tokenscripts', 'formats', 'blockdata', 'defaults', 'ai', 'lists', 'setlookup']

/** As pastas que o publicar gera em target/recursos (cada uma é um bundle.resources). */
const PASTAS_GERADAS = ['jre', 'forge-res', 'forge-meta']
/** Onde o bundle.resources do tauri.conf.json lê (relativo a web/src-tauri). */
const RECURSOS_DO_BUNDLE = path.join(__dirname, '..', 'web', 'src-tauri', 'target', 'recursos')

/** Data DOS fixa (01/01/1980): o zip sai com os mesmos bytes a cada build. */
const DATA_DOS = (1 << 5) | 1
const HORA_DOS = 0
/** Bit 11: nome em UTF-8. */
const FLAG_UTF8 = 0x0800

function rodar(cmd, args, opcoes = {}) {
  const r = spawnSync(cmd, args, { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024, ...opcoes })
  if (r.error) throw new Error(`${cmd} não rodou: ${r.error.message}`)
  if (r.status !== 0) throw new Error(`${path.basename(cmd)} ${args.join(' ')} saiu com código ${r.status}\n${r.stderr ?? ''}`)
  return r.stdout ?? ''
}

function git(forge, ...args) {
  return rodar('git', ['-C', forge, ...args])
}

/** Caminho relativo à res com barra normal (o formato do git e do zip). */
function relativo(base, arquivo) {
  return path.relative(base, arquivo).split(path.sep).join('/')
}

/** Todo .txt sob `pasta`, ordenado; pula pasta oculta (como o CardStorageReader do Forge). */
function cartasDaPasta(pasta, base = pasta, achados = []) {
  for (const item of fs.readdirSync(pasta, { withFileTypes: true })) {
    const completo = path.join(pasta, item.name)
    if (item.isDirectory()) {
      if (!item.name.startsWith('.')) cartasDaPasta(completo, base, achados)
    } else if (item.isFile() && item.name.endsWith('.txt')) {
      achados.push(relativo(base, completo))
    }
  }
  return achados.sort()
}

/**
 * Zip de todo .txt do cardsfolder (o que o mkzip.sh do Forge faz), com
 * rebalanced/ e upcoming/: o Forge lê o zip inteiro, e a contagem tem de bater
 * com a do clone. Escrito à mão para sair reprodutível (ordem e data fixas) e
 * sem dependência nova. Devolve o número de cartas.
 */
function zipDoCardsfolder(cardsfolder, arquivoZip) {
  const nomes = cartasDaPasta(cardsfolder)
  if (nomes.length === 0) throw new Error(`nenhum .txt em ${cardsfolder}`)
  fs.mkdirSync(path.dirname(arquivoZip), { recursive: true })
  const fd = fs.openSync(arquivoZip, 'w')
  const central = []
  let posicao = 0
  const gravar = (buf) => {
    fs.writeSync(fd, buf)
    posicao += buf.length
  }
  try {
    for (const nome of nomes) {
      const dados = fs.readFileSync(path.join(cardsfolder, ...nome.split('/')))
      const comprimido = zlib.deflateRawSync(dados, { level: 9 })
      const metodo = comprimido.length < dados.length ? 8 : 0
      const corpo = metodo === 8 ? comprimido : dados
      const nomeBuf = Buffer.from(nome, 'utf8')
      const crc = zlib.crc32(dados)
      const local = Buffer.alloc(30)
      local.writeUInt32LE(0x04034b50, 0)
      local.writeUInt16LE(20, 4)
      local.writeUInt16LE(FLAG_UTF8, 6)
      local.writeUInt16LE(metodo, 8)
      local.writeUInt16LE(HORA_DOS, 10)
      local.writeUInt16LE(DATA_DOS, 12)
      local.writeUInt32LE(crc, 14)
      local.writeUInt32LE(corpo.length, 18)
      local.writeUInt32LE(dados.length, 22)
      local.writeUInt16LE(nomeBuf.length, 26)
      local.writeUInt16LE(0, 28)
      const deslocamento = posicao
      gravar(local)
      gravar(nomeBuf)
      gravar(corpo)
      const entrada = Buffer.alloc(46)
      entrada.writeUInt32LE(0x02014b50, 0)
      entrada.writeUInt16LE(20, 4)
      entrada.writeUInt16LE(20, 6)
      entrada.writeUInt16LE(FLAG_UTF8, 8)
      entrada.writeUInt16LE(metodo, 10)
      entrada.writeUInt16LE(HORA_DOS, 12)
      entrada.writeUInt16LE(DATA_DOS, 14)
      entrada.writeUInt32LE(crc, 16)
      entrada.writeUInt32LE(corpo.length, 20)
      entrada.writeUInt32LE(dados.length, 24)
      entrada.writeUInt16LE(nomeBuf.length, 28)
      // extra, comentário, disco e atributos ficam em zero
      entrada.writeUInt32LE(deslocamento, 42)
      central.push(entrada, nomeBuf)
    }
    const inicioCentral = posicao
    for (const parte of central) gravar(parte)
    const fim = Buffer.alloc(22)
    fim.writeUInt32LE(0x06054b50, 0)
    fim.writeUInt16LE(nomes.length, 8)
    fim.writeUInt16LE(nomes.length, 10)
    fim.writeUInt32LE(posicao - inicioCentral, 12)
    fim.writeUInt32LE(inicioCentral, 16)
    if (nomes.length > 0xffff || posicao > 0xffffffff) throw new Error('cardsfolder passou do limite do zip sem zip64')
    gravar(fim)
  } finally {
    fs.closeSync(fd)
  }
  return nomes.length
}

/** O caminho (relativo à res) entra no pacote? Mesmo critério para cópia, MARCA e manifesto. */
function vaiNoPacote(rel) {
  const [pasta] = rel.split('/')
  if (pasta === 'cardsfolder') return rel.endsWith('.txt') && !rel.split('/').some((p) => p.startsWith('.'))
  if (pasta === 'languages') return /^languages\/[^/]+\.properties$/.test(rel)
  return PASTAS_DA_RES.includes(pasta)
}

function sha256(arquivo) {
  const hash = crypto.createHash('sha256')
  const fd = fs.openSync(arquivo, 'r')
  const bloco = Buffer.alloc(1024 * 1024)
  try {
    let lidos
    while ((lidos = fs.readSync(fd, bloco, 0, bloco.length, null)) > 0) hash.update(bloco.subarray(0, lidos))
  } finally {
    fs.closeSync(fd)
  }
  return hash.digest('hex')
}

function conferirSha256(arquivo, esperado) {
  const achado = sha256(arquivo)
  if (achado !== esperado) throw new Error(`sha256 de ${arquivo} não confere: esperava ${esperado}, veio ${achado}`)
}

/** Lista -z do git em caminhos relativos à res. */
function caminhosDoGit(saida) {
  return saida
    .split('\0')
    .filter(Boolean)
    .map((c) => c.replace(/^forge-gui\/res\//, ''))
}

/**
 * Os patches de IA que estão no clone, com o sha256 do que vai no pacote.
 * O zip e a cópia levam o que está no disco, então qualquer diferença do
 * commit no que vai no pacote (mudado, novo, ignorado ou apagado) que não
 * esteja em `permitidos` (o forge-patches/manifesto.json) para o build: seria
 * uma edição sem revisão dentro do instalador assinado.
 */
function patchesDoClone(forge, res, permitidos) {
  const mudados = git(forge, 'diff', '--name-only', '-z', '--diff-filter=d', 'HEAD', '--', 'forge-gui/res')
  const apagados = git(forge, 'diff', '--name-only', '-z', '--diff-filter=D', 'HEAD', '--', 'forge-gui/res')
  // Sem --exclude-standard: um .txt ignorado pelo .gitignore também entraria no zip.
  const novos = git(forge, 'ls-files', '-z', '--others', '--', 'forge-gui/res')
  const presentes = [...caminhosDoGit(mudados), ...caminhosDoGit(novos)].filter(vaiNoPacote).sort()
  const avulsos = [
    ...presentes.filter((rel) => !permitidos.includes(rel)),
    ...caminhosDoGit(apagados)
      .filter(vaiNoPacote)
      .map((rel) => `${rel} (apagado)`),
  ]
  if (avulsos.length > 0) {
    throw new Error(
      `o clone do Forge tem mudança fora do forge-patches/manifesto.json, que iria no instalador:\n  ${avulsos.join('\n  ')}`,
    )
  }
  const patches = {}
  for (const rel of presentes) patches[rel] = sha256(path.join(res, ...rel.split('/')))
  return patches
}

/**
 * O forge-patches da ponte: o aplicar.cjs (para o `--verificar`) e os caminhos
 * do manifesto.json, os únicos que podem diferir do commit do Forge no pacote.
 * Sem eles o build levaria o clone como estiver, sem trava nenhuma.
 */
function lerForgePatches(pasta, forgeCodigo) {
  const aplicar = path.join(pasta, 'aplicar.cjs')
  const arquivoManifesto = path.join(pasta, 'manifesto.json')
  if (!fs.existsSync(aplicar)) throw new Error(`falta ${aplicar} (o forge-patches está commitado neste checkout?)`)
  if (!fs.existsSync(arquivoManifesto)) throw new Error(`falta ${arquivoManifesto}`)
  const manifesto = JSON.parse(fs.readFileSync(arquivoManifesto, 'utf8'))
  if (manifesto.forgeCommit !== forgeCodigo) {
    throw new Error(`o forge-patches é do Forge ${manifesto.forgeCommit}, não do FORGE_VERSION ${forgeCodigo}: refaça os patches`)
  }
  if (!Array.isArray(manifesto.arquivos)) throw new Error(`${arquivoManifesto} sem a lista arquivos`)
  return { aplicar, caminhos: manifesto.arquivos.map((a) => a.caminho) }
}

/**
 * `{v:1, commit, blobs:{caminho:sha1}, subarvores:{caminho:sha1}}` do commit
 * do clone. São os hashes do git, os mesmos que a API do GitHub devolve: a
 * checagem de cartas novas desce só pelas subárvores que mudaram.
 */
function manifestoDaRes(forge, commit) {
  const alvos = ['cardsfolder', 'languages', ...PASTAS_DA_RES].map((p) => `forge-gui/res/${p}`)
  const saida = git(forge, 'ls-tree', '-r', '-t', '-z', '--full-tree', commit, '--', ...alvos)
  const blobs = {}
  const subarvores = { '.': git(forge, 'rev-parse', `${commit}:forge-gui/res`).trim() }
  for (const linha of saida.split('\0').filter(Boolean)) {
    const [info, caminho] = linha.split('\t')
    const [, tipo, sha] = info.split(' ')
    // O -t lista também as árvores-mãe (forge-gui, forge-gui/res), que não são caminhos da res.
    if (!caminho.startsWith('forge-gui/res/')) continue
    const rel = caminho.slice('forge-gui/res/'.length)
    if (tipo === 'tree') subarvores[rel] = sha
    else if (tipo === 'blob' && vaiNoPacote(rel)) blobs[rel] = sha
  }
  return { v: 1, commit, blobs, subarvores }
}

/**
 * Gera `destino` (o forge-res) a partir do clone do Forge. O clone tem de
 * estar no commit em que a ponte foi compilada (FORGE_VERSION): res de outro
 * commit com a ponte deste daria cartas que o motor não entende.
 * `patchesPermitidos`: caminhos do forge-patches (ver `lerForgePatches`).
 * O res-manifest.json vai para `destinoMeta`, fora da res-base: ela vira o
 * `res` do ambiente e o manifesto é do app, não do Forge.
 */
function gerarForgeRes({ forge, destino, destinoMeta, appVersao, forgeCodigo, patchesPermitidos }) {
  if (!Array.isArray(patchesPermitidos)) throw new Error('gerarForgeRes pede patchesPermitidos (forge-patches/manifesto.json)')
  if (!destinoMeta) throw new Error('gerarForgeRes pede destinoMeta (a pasta do res-manifest.json)')
  const res = path.join(forge, 'forge-gui', 'res')
  if (!fs.existsSync(path.join(res, 'cardsfolder'))) throw new Error(`clone do Forge sem forge-gui/res/cardsfolder: ${forge}`)
  const head = git(forge, 'rev-parse', 'HEAD').trim()
  if (head !== forgeCodigo) throw new Error(`o clone do Forge está em ${head}, não no FORGE_VERSION ${forgeCodigo}`)
  // Antes de gerar qualquer coisa: edição avulsa no clone para aqui.
  const patches = patchesDoClone(forge, res, patchesPermitidos)

  fs.rmSync(destino, { recursive: true, force: true })
  fs.mkdirSync(destino, { recursive: true })
  const cartas = zipDoCardsfolder(path.join(res, 'cardsfolder'), path.join(destino, 'cardsfolder', 'cardsfolder.zip'))
  for (const pasta of PASTAS_DA_RES) {
    const origem = path.join(res, pasta)
    if (!fs.existsSync(origem)) throw new Error(`falta ${origem} (o sparse-checkout do clone tem a res mínima?)`)
    fs.cpSync(origem, path.join(destino, pasta), { recursive: true })
  }
  const linguas = path.join(destino, 'languages')
  fs.mkdirSync(linguas)
  for (const nome of fs.readdirSync(path.join(res, 'languages'))) {
    if (vaiNoPacote(`languages/${nome}`)) fs.copyFileSync(path.join(res, 'languages', nome), path.join(linguas, nome))
  }

  const marca = {
    v: 1,
    appVersao,
    forgeCodigo,
    scriptsAte: head,
    patches,
    aceitas: [],
    recusadas: [],
  }
  fs.writeFileSync(path.join(destino, 'MARCA.json'), `${JSON.stringify(marca, null, 2)}\n`)
  fs.rmSync(destinoMeta, { recursive: true, force: true })
  fs.mkdirSync(destinoMeta, { recursive: true })
  fs.writeFileSync(path.join(destinoMeta, 'res-manifest.json'), JSON.stringify(manifestoDaRes(forge, head)))
  return { cartas, patches: Object.keys(marca.patches).length }
}

function modulosDoJre(saidaDoJdeps) {
  const pedidos = saidaDoJdeps
    .split(',')
    .map((m) => m.trim())
    .filter(Boolean)
  return [...new Set([...MODULOS_DO_PLANO, ...pedidos])].sort()
}

/**
 * O JDK Temurin fixo, do cache ou baixado agora. O zip só é aberto depois do
 * sha256 conferir, numa pasta nova, e é apagado em seguida.
 */
function garantirJdk() {
  const home = path.join(CACHE_DO_JDK, `jdk-${TEMURIN.versao}`)
  const selo = path.join(CACHE_DO_JDK, `jdk-${TEMURIN.versao}.sha256`)
  const pronto = () =>
    fs.existsSync(path.join(home, 'bin', 'jlink.exe')) &&
    fs.existsSync(path.join(home, 'jmods', 'java.base.jmod')) &&
    fs.existsSync(selo) &&
    fs.readFileSync(selo, 'utf8').trim() === TEMURIN.sha256
  if (pronto()) return home

  fs.mkdirSync(CACHE_DO_JDK, { recursive: true })
  const zip = path.join(CACHE_DO_JDK, `baixando-${process.pid}.zip`)
  const extraindo = path.join(CACHE_DO_JDK, `extraindo-${process.pid}`)
  try {
    console.log(`[recursos] baixando o Temurin ${TEMURIN.versao} (uma vez só; fica em ${CACHE_DO_JDK})`)
    rodar(CURL, ['-fsSL', '--retry', '3', '-o', zip, TEMURIN.url], { stdio: ['ignore', 'inherit', 'inherit'] })
    conferirSha256(zip, TEMURIN.sha256)
    fs.mkdirSync(extraindo)
    rodar(BSDTAR, ['-xf', zip, '-C', extraindo])
    const raiz = path.join(extraindo, `jdk-${TEMURIN.versao}`)
    if (!fs.existsSync(path.join(raiz, 'bin', 'jlink.exe'))) throw new Error(`o zip do Temurin não tem jdk-${TEMURIN.versao}/bin/jlink.exe`)
    fs.rmSync(home, { recursive: true, force: true })
    fs.renameSync(raiz, home)
    fs.writeFileSync(selo, `${TEMURIN.sha256}\n`)
  } finally {
    fs.rmSync(zip, { force: true })
    fs.rmSync(extraindo, { recursive: true, force: true })
  }
  if (!pronto()) throw new Error(`JDK não ficou pronto em ${home}`)
  return home
}

/**
 * Runtime mínimo para a ponte, com jlink. A pasta legal/ (licenças, GPLv2
 * com Classpath Exception) sai do próprio jlink e tem de ir junto.
 */
function gerarJre({ jdk, jar, destino }) {
  const jdeps = rodar(path.join(jdk, 'bin', 'jdeps.exe'), [
    '--ignore-missing-deps',
    '--print-module-deps',
    '--multi-release',
    '17',
    jar,
  ])
  const modulos = modulosDoJre(jdeps)
  fs.rmSync(destino, { recursive: true, force: true })
  rodar(path.join(jdk, 'bin', 'jlink.exe'), [
    '--add-modules',
    modulos.join(','),
    '--strip-debug',
    '--no-header-files',
    '--no-man-pages',
    '--compress=2',
    '--output',
    destino,
  ])
  for (const preciso of [path.join('bin', 'java.exe'), path.join('legal', 'java.base')]) {
    if (!fs.existsSync(path.join(destino, preciso))) throw new Error(`o jlink não gerou ${preciso} em ${destino}`)
  }
  const versao = spawnSync(path.join(destino, 'bin', 'java.exe'), ['-version'], { encoding: 'utf8' })
  if (versao.status !== 0 || !versao.stderr.includes(TEMURIN.versao.split('+')[0])) {
    throw new Error(`o java do jre não respondeu como Temurin ${TEMURIN.versao}: ${versao.stderr}`)
  }
  return modulos
}

/** Tamanho de uma pasta inteira, em bytes. */
function tamanhoDaPasta(pasta) {
  let total = 0
  for (const item of fs.readdirSync(pasta, { withFileTypes: true, recursive: true })) {
    if (item.isFile()) total += fs.statSync(path.join(item.parentPath, item.name)).size
  }
  return total
}

/**
 * Pastas vazias no lugar das que só o publicar gera: o build.rs do tauri-build
 * para com "resource path doesn't exist" em `tauri dev`, `cargo build/test/clippy`
 * se faltar uma pasta do bundle.resources, e pasta vazia ele aceita. A que já
 * existe fica como está. O publicar apaga e refaz as três antes do build.
 */
function criarPastasVazias(recursos = RECURSOS_DO_BUNDLE) {
  const criadas = []
  for (const nome of PASTAS_GERADAS) {
    const pasta = path.join(recursos, nome)
    if (fs.existsSync(pasta)) continue
    fs.mkdirSync(pasta, { recursive: true })
    criadas.push(pasta)
  }
  return criadas
}

/** `node scripts/recursos-forge.cjs --vazias [pasta]`: só o que o dev precisa para compilar. */
function principal(argv) {
  if (argv[0] !== '--vazias' || argv.length > 2) {
    console.error('uso: node scripts/recursos-forge.cjs --vazias [pasta de recursos]')
    process.exit(2)
  }
  const criadas = criarPastasVazias(argv[1] ?? RECURSOS_DO_BUNDLE)
  console.log(criadas.length > 0 ? `[recursos] criadas vazias:\n  ${criadas.join('\n  ')}` : '[recursos] nada a criar')
}

if (require.main === module) principal(process.argv.slice(2))

module.exports = {
  TEMURIN,
  MODULOS_DO_PLANO,
  PASTAS_DA_RES,
  PASTAS_GERADAS,
  criarPastasVazias,
  conferirSha256,
  garantirJdk,
  gerarForgeRes,
  gerarJre,
  lerForgePatches,
  manifestoDaRes,
  modulosDoJre,
  tamanhoDaPasta,
  zipDoCardsfolder,
}
