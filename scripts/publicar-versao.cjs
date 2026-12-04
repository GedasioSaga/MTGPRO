'use strict'
/**
 * PUBLICAR UMA VERSÃO DO APP DE MESA COM ATUALIZAÇÃO AUTOMÁTICA.
 *
 *   node scripts/publicar-versao.cjs                          build assinado + latest.json; NADA é enviado
 *   node scripts/publicar-versao.cjs --sem-jar                idem, com o forge-ponte.jar que já existe (sem mvn)
 *   node scripts/publicar-versao.cjs --rascunho --notas N.md  idem + guarda do repo público + RASCUNHO da release
 *   node scripts/publicar-versao.cjs --publicar               NÃO builda: confere o rascunho v<versão> e o publica
 *
 * O app instalado procura em
 *   https://github.com/GedasioSaga/MTGPRO/releases/latest/download/latest.json
 * Rascunho não conta como "latest": nenhum app vê a versão até o --publicar.
 * Assim o que o usuário baixa é exatamente o arquivo que ficou no rascunho e
 * que foi conferido antes; o --publicar não gera nada novo. O repo é PÚBLICO:
 * os dois passos de envio só rodam com o ok do usuário, versão a versão.
 *
 * Ordem do build: jar da ponte (mvn, JDK 17), recursos (jar, foto do banco,
 * Java mínimo por jlink do Temurin e res mínima do Forge, ver recursos-forge.cjs),
 * `tauri build` com a chave de assinatura (o `beforeBuildCommand` faz o
 * `npm run build` do web), conferência da assinatura do setup contra a pubkey
 * do tauri.conf.json (a mesma conta que o plugin faz no app instalado),
 * `latest.json`.
 *
 * A chave privada mora fora do repo (%USERPROFILE%\.tauri\mtgpro.key, sem
 * senha). Ela só entra no ambiente do processo filho do build, pelo CAMINHO,
 * e nunca é lida nem impressa por este script. Perder a chave = nenhum app
 * instalado aceita mais atualização (seria preciso reinstalar à mão):
 * guarde uma cópia de segurança dela.
 */
const { spawnSync } = require('node:child_process')
const crypto = require('node:crypto')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')

const recursosForge = require('./recursos-forge.cjs')

const RAIZ = path.resolve(__dirname, '..')
const WEB = path.join(RAIZ, 'web')
const CONF = path.join(WEB, 'src-tauri', 'tauri.conf.json')
const REPO_GITHUB = 'GedasioSaga/MTGPRO'
const CHAVE = path.join(os.homedir(), '.tauri', 'mtgpro.key')
const CHAVE_PUBLICA = `${CHAVE}.pub`
const PONTE = path.join(RAIZ, 'tools', 'forge-ponte')
const JAR = path.join(PONTE, 'target', 'forge-ponte.jar')
const BANCO = path.join(RAIZ, 'data', 'catalog.db')
/** Casa com `bundle.resources` do tauri.conf.json (pasta ignorada pelo git, sob `target/`). */
const RECURSOS = path.join(WEB, 'src-tauri', 'target', 'recursos')
const LOCAL = process.env.LOCALAPPDATA || path.join(os.homedir(), 'AppData', 'Local')
const MAVEN = path.join(LOCAL, 'mtgpro', 'tools', 'apache-maven-3.9.16', 'bin', 'mvn.cmd')
/** Clone do Forge de onde sai a res do pacote: `MTG_FORGE_DIR` ou o padrão do app. */
const FORGE = process.env.MTG_FORGE_DIR || path.join(LOCAL, 'mtgpro', 'forge')
const FORGE_VERSION = path.join(PONTE, 'FORGE_VERSION')
/** aplicar.cjs e manifesto.json dos patches de IA: obrigatórios no publicar. */
const FORGE_PATCHES = path.join(PONTE, 'forge-patches')
const JDK_17 =path.join(process.env.ProgramFiles || path.parse(os.homedir()).root + 'Program Files', 'Java', 'jdk-17')
const GITLEAKS = path.join(
  LOCAL,
  'Microsoft',
  'WinGet',
  'Packages',
  'Gitleaks.Gitleaks_Microsoft.Winget.Source_8wekyb3d8bbwe',
  'gitleaks.exe',
)
/** Regras padrão do gitleaks menos os falsos positivos medidos (ver o arquivo). */
const REGRAS_DO_GITLEAKS = path.join(__dirname, 'gitleaks-publicar.toml')
/**
 * Começo, em base64, do arquivo de chave PRIVADA do `tauri signer`. Montado em
 * tempo de execução: com o base64 escrito aqui, o `git grep` da guarda achava
 * este próprio script e barrava toda publicação.
 */
const ASSINATURA_DE_CHAVE_PRIVADA = Buffer.from('untrusted comment: rsign encrypted secret key').toString('base64')
/** Nome de arquivo que nunca pode estar rastreado num repo público. */
const NOME_DE_SEGREDO = /(^|\/)(\.env(\..*)?|.*\.(key|pem|pfx|p12|dpapi))$/i
const PLATAFORMA = 'windows-x86_64'

function falhar(mensagem) {
  console.error(`\n[publicar-versao] ERRO: ${mensagem}`)
  process.exit(1)
}

function lerArgumentos(argv) {
  const args = { rascunho: false, publicar: false, semJar: false, notas: null }
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--rascunho') args.rascunho = true
    else if (argv[i] === '--publicar') args.publicar = true
    else if (argv[i] === '--sem-jar') args.semJar = true
    else if (argv[i] === '--notas') args.notas = argv[++i] ?? falhar('--notas pede um arquivo')
    else falhar(`argumento desconhecido: ${argv[i]}`)
  }
  if (args.publicar && (args.rascunho || args.semJar || args.notas !== null)) {
    falhar('--publicar só publica o rascunho que já existe: não combina com --rascunho, --sem-jar nem --notas')
  }
  return args
}

/** Roda um comando mostrando a saída; aborta se falhar. */
function rodar(cmd, args, opcoes = {}) {
  const r = spawnSync(cmd, args, { cwd: RAIZ, stdio: 'inherit', ...opcoes })
  if (r.error) falhar(`${cmd} não rodou: ${r.error.message}`)
  if (r.status !== 0) falhar(`${cmd} ${args.join(' ')} saiu com código ${r.status}`)
}

function capturar(cmd, args, opcoes = {}) {
  const r = spawnSync(cmd, args, { cwd: RAIZ, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, ...opcoes })
  return r.status === 0 ? r.stdout.trim() : null
}

/**
 * Confere a assinatura minisign (formato do `tauri signer`) contra a chave
 * pública do tauri.conf.json. Mesma conta que o plugin faz no app: se falhar
 * aqui, nenhum app instalado aceitaria a atualização.
 */
function assinaturaConfere(arquivo, sigBase64, pubkeyBase64) {
  const segundaLinha = (b64) => Buffer.from(b64.trim(), 'base64').toString('utf8').split(/\r?\n/)[1]
  const pub = Buffer.from(segundaLinha(pubkeyBase64), 'base64') // 'Ed' + id(8) + chave(32)
  const sig = Buffer.from(segundaLinha(sigBase64), 'base64') // alg(2) + id(8) + assinatura(64)
  if (pub.length !== 42 || sig.length !== 74 || !sig.subarray(2, 10).equals(pub.subarray(2, 10))) return false
  const dados = fs.readFileSync(arquivo)
  // 'ED' = assinatura do hash BLAKE2b-512 do arquivo (o que o tauri gera).
  const mensagem = sig.subarray(0, 2).toString() === 'ED' ? crypto.createHash('blake2b512').update(dados).digest() : dados
  const spki = Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), pub.subarray(10)])
  const chave = crypto.createPublicKey({ key: spki, format: 'der', type: 'spki' })
  return crypto.verify(null, mensagem, chave, sig.subarray(10))
}

/** O artefato desta versão, gerado por ESTE build (não um que sobrou de antes). */
function acharArtefato(pasta, filtro, desde) {
  if (!fs.existsSync(pasta)) falhar(`pasta de saída não existe: ${pasta}`)
  const achados = fs
    .readdirSync(pasta)
    .filter(filtro)
    .map((nome) => path.join(pasta, nome))
    .filter((arquivo) => fs.statSync(arquivo).mtimeMs >= desde)
  if (achados.length !== 1) falhar(`esperava 1 artefato novo em ${pasta}, achei ${achados.length}`)
  return achados[0]
}

function lerConf() {
  const conf = JSON.parse(fs.readFileSync(CONF, 'utf8'))
  if (!/^\d+\.\d+\.\d+$/.test(conf.version ?? '')) falhar(`versão estranha em tauri.conf.json: ${conf.version}`)
  if (!conf.plugins?.updater?.pubkey) falhar('tauri.conf.json sem plugins.updater.pubkey')
  return conf
}

function pastaDoBundle() {
  const target = process.env.CARGO_TARGET_DIR || path.join(WEB, 'src-tauri', 'target')
  return path.join(target, 'release', 'bundle')
}

/** Chave e pubkey batem? Uma pubkey trocada no conf faria todo app recusar a versão. */
function conferirChave(conf) {
  if (!fs.existsSync(CHAVE)) falhar(`chave de assinatura não encontrada em ${CHAVE}`)
  if (!fs.existsSync(CHAVE_PUBLICA)) falhar(`chave pública não encontrada em ${CHAVE_PUBLICA}`)
  if (fs.readFileSync(CHAVE_PUBLICA, 'utf8').trim() !== conf.plugins.updater.pubkey.trim()) {
    falhar(`a pubkey do tauri.conf.json não é a de ${CHAVE_PUBLICA}`)
  }
}

/** `mvn package` da ponte com o JDK 17; o jar novo vai como recurso do instalador. */
function buildarJar() {
  if (!fs.existsSync(MAVEN)) falhar(`Maven não encontrado em ${MAVEN} (ou rode com --sem-jar)`)
  if (!fs.existsSync(path.join(JDK_17, 'bin', 'java.exe'))) falhar(`JDK 17 não encontrado em ${JDK_17}`)
  console.log(`[publicar-versao] jar da ponte: mvn package (JAVA_HOME=${JDK_17})`)
  const inicio = Date.now() - 1000
  // `.cmd` só roda por shell; com shell os argumentos vão sem aspas, então o
  // pom é achado pelo cwd (a raiz do repo tem espaço no nome).
  rodar(MAVEN, ['-q', 'package', '-DskipTests'], {
    cwd: PONTE,
    env: { ...process.env, JAVA_HOME: JDK_17 },
    shell: true,
  })
  if (!fs.existsSync(JAR) || fs.statSync(JAR).mtimeMs < inicio) falhar(`o mvn não gerou ${JAR}`)
}

/**
 * Põe o jar e o banco em `web/src-tauri/target/recursos`, de onde o
 * `bundle.resources` do tauri.conf.json os lê.
 *
 * Por que não apontar o bundle direto para `data/catalog.db`: com o
 * `mtg-server` rodando o banco fica aberto, e o `makensis` não consegue
 * abri-lo ("failed opening file"). E copiar o arquivo não basta: ele é WAL,
 * e as últimas escritas moram no `-wal`. `VACUUM INTO` numa conexão só de
 * leitura tira uma foto CONSISTENTE (o leitor do WAL não bloqueia nem é
 * bloqueado pelo servidor), num arquivo só, compacto e em modo `delete`.
 */
function prepararRecursos(conf) {
  if (!fs.existsSync(JAR)) falhar(`jar da ponte não existe: ${JAR}`)
  if (!fs.existsSync(BANCO)) falhar(`banco do Scryfall não existe: ${BANCO} (rode o mtg-import)`)
  fs.mkdirSync(RECURSOS, { recursive: true })
  const jar = path.join(RECURSOS, path.basename(JAR))
  fs.copyFileSync(JAR, jar)
  const banco = path.join(RECURSOS, path.basename(BANCO))
  fs.rmSync(banco, { force: true })
  fotografarBanco(BANCO, banco)
  for (const arquivo of [jar, banco]) {
    console.log(`[publicar-versao] recurso: ${arquivo} (${mega(fs.statSync(arquivo).size)} MB)`)
  }
  prepararJre()
  prepararForgeRes(conf)
  // A pasta vazia do `--vazias` (dev) nunca pode ir num instalador.
  for (const nome of recursosForge.PASTAS_GERADAS) {
    const pasta = path.join(RECURSOS, nome)
    if (!fs.existsSync(pasta) || fs.readdirSync(pasta).length === 0) falhar(`recurso vazio: ${pasta}`)
  }
}

const mega = (bytes) => (bytes / (1024 * 1024)).toFixed(1)

/** Java 17 mínimo (jlink do Temurin fixo): o app não depende de Java na máquina. */
function prepararJre() {
  const destino = path.join(RECURSOS, 'jre')
  try {
    const jdk = recursosForge.garantirJdk()
    const modulos = recursosForge.gerarJre({ jdk, jar: JAR, destino })
    console.log(`[publicar-versao] recurso: ${destino} (${mega(recursosForge.tamanhoDaPasta(destino))} MB, ${modulos.length} módulos)`)
  } catch (e) {
    falhar(`Java do pacote: ${e.message}`)
  }
}

/**
 * Res mínima do Forge, do clone no FORGE_VERSION e com os patches de IA
 * aplicados: é a base que o app copia para o ambiente na primeira abertura.
 */
function prepararForgeRes(conf) {
  let forgeCodigo
  let forgePatches
  try {
    forgeCodigo = fs.readFileSync(FORGE_VERSION, 'utf8').trim()
    forgePatches = recursosForge.lerForgePatches(FORGE_PATCHES, forgeCodigo)
  } catch (e) {
    falhar(`patches de IA: ${e.message}`)
  }
  // Para aqui se um patch falta, está pela metade ou o original do Forge divergiu.
  rodar(process.execPath, [forgePatches.aplicar, '--verificar', '--forge', FORGE])
  const destino = path.join(RECURSOS, 'forge-res')
  try {
    const { cartas, patches } = recursosForge.gerarForgeRes({
      forge: FORGE,
      destino,
      destinoMeta: path.join(RECURSOS, 'forge-meta'),
      appVersao: conf.version,
      forgeCodigo,
      patchesPermitidos: forgePatches.caminhos,
    })
    console.log(
      `[publicar-versao] recurso: ${destino} (${mega(recursosForge.tamanhoDaPasta(destino))} MB, ` +
        `${cartas} scripts no zip, ${patches} patches de IA)`,
    )
  } catch (e) {
    falhar(`res do Forge: ${e.message}`)
  }
}

/** Foto consistente do SQLite em `destino`, conferida com `integrity_check`. */
function fotografarBanco(origem, destino) {
  // `node:sqlite` (Node 22.13+): sem dependência nova nem sqlite3 no PATH.
  const { DatabaseSync } = require('node:sqlite')
  const fonte = new DatabaseSync(origem, { readOnly: true })
  try {
    fonte.exec(`VACUUM INTO '${destino.replace(/'/g, "''")}'`)
  } finally {
    fonte.close()
  }
  const copia = new DatabaseSync(destino, { readOnly: true })
  try {
    const { integrity_check: estado } = copia.prepare('PRAGMA integrity_check').get()
    if (estado !== 'ok') falhar(`a foto do banco saiu corrompida (${estado}): ${destino}`)
  } finally {
    copia.close()
  }
}

/** Build assinado do app, conferência da assinatura e `latest.json`. */
function buildarApp(args, conf) {
  const versao = conf.version
  const tag = `v${versao}`
  prepararRecursos(conf)
  console.log(`[publicar-versao] build da versão ${versao} (assinado para o updater)`)
  const inicio = Date.now() - 1000
  // Só o filho recebe a chave, pelo caminho; o terminal do usuário fica limpo.
  const env = { ...process.env, TAURI_SIGNING_PRIVATE_KEY: CHAVE, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' }
  rodar('npx', ['tauri', 'build'], { cwd: WEB, env, shell: process.platform === 'win32' })

  const bundle = pastaDoBundle()
  const setup = acharArtefato(path.join(bundle, 'nsis'), (n) => n.endsWith(`_${versao}_x64-setup.exe`), inicio)
  const sigArquivo = `${setup}.sig`
  if (!fs.existsSync(sigArquivo)) falhar(`assinatura não gerada: ${sigArquivo} (createUpdaterArtifacts ligado?)`)
  const assinatura = fs.readFileSync(sigArquivo, 'utf8').trim()
  if (!assinaturaConfere(setup, assinatura, conf.plugins.updater.pubkey)) {
    falhar('a assinatura do setup NÃO confere com a pubkey do tauri.conf.json')
  }
  console.log('[publicar-versao] assinatura do setup confere com a chave pública do app')

  const notas = args.notas ? fs.readFileSync(args.notas, 'utf8').trim() : `Versão ${versao}`
  const latest = {
    version: versao,
    notes: notas,
    pub_date: new Date().toISOString(),
    platforms: {
      [PLATAFORMA]: {
        signature: assinatura,
        url: `https://github.com/${REPO_GITHUB}/releases/download/${tag}/${path.basename(setup)}`,
      },
    },
  }
  const latestArquivo = path.join(bundle, 'latest.json')
  fs.writeFileSync(latestArquivo, `${JSON.stringify(latest, null, 2)}\n`)
  const mb = (fs.statSync(setup).size / (1024 * 1024)).toFixed(1)
  console.log(`[publicar-versao] gerados:\n  ${setup} (${mb} MB)\n  ${sigArquivo}\n  ${latestArquivo}`)
  return { setup, sigArquivo, latestArquivo }
}

/**
 * GUARDA DO REPO PÚBLICO, antes de qualquer envio. Olha o que está
 * RASTREADO pelo git (o que vai para o GitHub), não a pasta inteira:
 *  1. nenhum arquivo com nome de segredo (.env, .key, .pem, .pfx, .p12, .dpapi);
 *  2. nenhum arquivo com o conteúdo de uma chave privada do `tauri signer`;
 *  3. gitleaks nos commits desde a última tag (todos, se ainda não há tag).
 */
function conferirRepoPublico() {
  console.log('[publicar-versao] guarda do repo público')
  const rastreados = (capturar('git', ['ls-files', '-z']) ?? falhar('git ls-files falhou')).split('\0').filter(Boolean)
  const comNomeDeSegredo = rastreados.filter((caminho) => NOME_DE_SEGREDO.test(caminho))
  if (comNomeDeSegredo.length > 0) falhar(`arquivo com nome de segredo rastreado:\n  ${comNomeDeSegredo.join('\n  ')}`)

  const r = spawnSync('git', ['grep', '-l', '-F', '-e', ASSINATURA_DE_CHAVE_PRIVADA], { cwd: RAIZ, encoding: 'utf8' })
  if (r.status === 0) falhar(`chave privada do tauri signer rastreada:\n  ${r.stdout.trim().split('\n').join('\n  ')}`)
  if (r.status !== 1) falhar(`git grep falhou: ${r.stderr}`)

  if (!fs.existsSync(GITLEAKS)) falhar(`gitleaks não encontrado em ${GITLEAKS}`)
  const ultimaTag = capturar('git', ['describe', '--tags', '--abbrev=0'])
  const faixa = ultimaTag ? [`--log-opts=${ultimaTag}..HEAD`] : []
  console.log(`[publicar-versao] gitleaks ${ultimaTag ? `desde ${ultimaTag}` : 'no histórico inteiro'}`)
  rodar(GITLEAKS, ['detect', '--no-banner', '--redact', '--source', RAIZ, '--config', REGRAS_DO_GITLEAKS, ...faixa])
}

/** Para o rascunho: notas, HEAD no GitHub e tag livre, antes do build longo. */
function conferirAntesDoRascunho(args, tag) {
  if (!args.notas || !fs.existsSync(args.notas)) falhar('--rascunho pede --notas <arquivo> existente')
  // O tag nasce no commit que foi buildado; ele precisa já estar no GitHub.
  const head = capturar('git', ['rev-parse', 'HEAD'])
  if (head === null || head !== capturar('git', ['rev-parse', '@{u}'])) {
    falhar('HEAD local diferente do remoto: faça o push antes de criar o rascunho')
  }
  if (capturar('gh', ['release', 'view', tag, '--repo', REPO_GITHUB]) !== null) {
    falhar(`a release ${tag} já existe (rascunho ou publicada): suba a versão ou apague o rascunho antes`)
  }
}

function criarRascunho(app, tag, notas) {
  rodar('gh', [
    'release',
    'create',
    tag,
    app.setup,
    app.sigArquivo,
    app.latestArquivo,
    '--repo',
    REPO_GITHUB,
    '--draft',
    '--target',
    capturar('git', ['rev-parse', 'HEAD']),
    '--title',
    tag,
    '--notes-file',
    notas,
  ])
  console.log(`[publicar-versao] rascunho ${tag} criado. Nenhum app vê a versão até: node scripts/publicar-versao.cjs --publicar`)
}

/**
 * Tira o rascunho do ar como "latest". Antes, confere que ele tem os três
 * arquivos e que o latest.json dele anuncia esta versão, com a URL do setup
 * que está nele mesmo.
 */
function publicarRascunho(conf) {
  const versao = conf.version
  const tag = `v${versao}`
  const bruto = capturar('gh', ['release', 'view', tag, '--repo', REPO_GITHUB, '--json', 'isDraft,assets'])
  if (bruto === null) falhar(`não achei a release ${tag}: crie o rascunho antes (--rascunho)`)
  const release = JSON.parse(bruto)
  if (!release.isDraft) falhar(`${tag} já está publicada`)
  const nomes = release.assets.map((a) => a.name)
  const setup = nomes.find((n) => n.endsWith(`_${versao}_x64-setup.exe`))
  for (const preciso of [setup, setup && `${setup}.sig`, 'latest.json']) {
    if (!preciso || !nomes.includes(preciso)) falhar(`o rascunho ${tag} não tem ${preciso ?? 'o setup'}: ${nomes.join(', ')}`)
  }
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), 'mtgpro-release-'))
  rodar('gh', ['release', 'download', tag, '--repo', REPO_GITHUB, '--pattern', 'latest.json', '--dir', pasta])
  const latest = JSON.parse(fs.readFileSync(path.join(pasta, 'latest.json'), 'utf8'))
  fs.rmSync(pasta, { recursive: true, force: true })
  const esperado = `https://github.com/${REPO_GITHUB}/releases/download/${tag}/${setup}`
  if (latest.version !== versao) falhar(`latest.json do rascunho anuncia ${latest.version}, não ${versao}`)
  if (latest.platforms?.[PLATAFORMA]?.url !== esperado) falhar(`latest.json aponta para ${latest.platforms?.[PLATAFORMA]?.url}, não ${esperado}`)
  rodar('gh', ['release', 'edit', tag, '--repo', REPO_GITHUB, '--draft=false', '--latest'])
  console.log(`[publicar-versao] ${tag} publicada. Os apps instalados a veem na próxima abertura.`)
}

function main() {
  const args = lerArgumentos(process.argv.slice(2))
  const conf = lerConf()
  const tag = `v${conf.version}`
  if (args.publicar) {
    publicarRascunho(conf)
    return
  }
  conferirChave(conf)
  if (args.rascunho) conferirAntesDoRascunho(args, tag)
  if (!args.semJar) buildarJar()
  const app = buildarApp(args, conf)
  if (!args.rascunho) {
    console.log('[publicar-versao] sem --rascunho: nada foi enviado ao GitHub.')
    return
  }
  conferirRepoPublico()
  criarRascunho(app, tag, args.notas)
}

// Importável para conferir a assinatura e rodar a guarda sem buildar nem
// enviar nada (require não dispara o main).
if (require.main === module) main()
module.exports = { assinaturaConfere, conferirRepoPublico }
