'use strict'
/**
 * Testes do que o publicar gera para o app autossuficiente (Java e res do Forge).
 *
 *   node --test "scripts/*.test.cjs"
 *
 * O clone do Forge aqui é de mentira (git init numa pasta temporária): o teste
 * não depende do clone de verdade nem de rede. O zip é lido de volta pelo
 * bsdtar do Windows, um leitor que não é o nosso.
 */
const assert = require('node:assert/strict')
const { spawnSync } = require('node:child_process')
const crypto = require('node:crypto')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const test = require('node:test')

const recursos = require('./recursos-forge.cjs')

const BSDTAR = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'tar.exe')

const temporarias = []
function temporaria(prefixo) {
  const pasta = fs.mkdtempSync(path.join(os.tmpdir(), prefixo))
  temporarias.push(pasta)
  return pasta
}
test.after(() => {
  for (const pasta of temporarias) fs.rmSync(pasta, { recursive: true, force: true })
})

function git(pasta, ...args) {
  const r = spawnSync('git', ['-C', pasta, ...args], { encoding: 'utf8' })
  assert.equal(r.status, 0, `git ${args.join(' ')}: ${r.stderr}`)
  return r.stdout.trim()
}

function escrever(raiz, rel, conteudo) {
  const arquivo = path.join(raiz, ...rel.split('/'))
  fs.mkdirSync(path.dirname(arquivo), { recursive: true })
  fs.writeFileSync(arquivo, conteudo)
}

/** Clone de mentira com a forma do Forge: res mínima, pastas que não vão e um patch de IA. */
function cloneDeMentira() {
  const forge = temporaria('mtgpro-forge-teste-')
  git(forge, 'init', '-q')
  git(forge, 'config', 'user.email', 'teste@exemplo.invalid')
  git(forge, 'config', 'user.name', 'teste')
  const res = 'forge-gui/res'
  escrever(forge, `${res}/cardsfolder/a/abc.txt`, 'Name:Abc\n')
  escrever(forge, `${res}/cardsfolder/s/swan_song.txt`, 'Name:Swan Song\n')
  escrever(forge, `${res}/cardsfolder/rebalanced/a_abc.txt`, 'Name:A-Abc\n')
  escrever(forge, `${res}/cardsfolder/upcoming/nova.txt`, 'Name:Nova\n')
  escrever(forge, `${res}/cardsfolder/mkzip.sh`, '#!/bin/sh\n')
  escrever(forge, `${res}/editions/Alpha.txt`, '[metadata]\nCode=LEA\n')
  escrever(forge, `${res}/tokenscripts/w_1_1_soldier.txt`, 'Name:Soldier\n')
  for (const pasta of ['formats', 'blockdata', 'defaults', 'ai', 'lists', 'setlookup']) {
    escrever(forge, `${res}/${pasta}/x.txt`, `${pasta}\n`)
  }
  escrever(forge, `${res}/languages/en-US.properties`, 'a=b\n')
  escrever(forge, `${res}/languages/cardnames-pt-BR.txt`, 'Abc|Abc\n')
  escrever(forge, `${res}/skins/default/fundo.png`, 'png')
  escrever(forge, `${res}/sound/clique.wav`, 'wav')
  git(forge, 'add', '-A')
  git(forge, 'commit', '-q', '-m', 'forge')
  // Patch de IA: arquivo rastreado mudado no working tree, como o aplicar.cjs deixa.
  escrever(forge, `${res}/cardsfolder/s/swan_song.txt`, 'Name:Swan Song\nAI:RemoveDeck:Random\n')
  return forge
}

/** O que o forge-patches/manifesto.json de mentira lista: só o patch do cloneDeMentira. */
const PATCHES = ['cardsfolder/s/swan_song.txt']

function lerZip(arquivoZip) {
  const pasta = temporaria('mtgpro-zip-teste-')
  const r = spawnSync(BSDTAR, ['-xf', arquivoZip, '-C', pasta], { encoding: 'utf8' })
  assert.equal(r.status, 0, `bsdtar não leu o zip: ${r.stderr}`)
  const lista = spawnSync(BSDTAR, ['-tf', arquivoZip], { encoding: 'utf8' })
  return { pasta, nomes: lista.stdout.split(/\r?\n/).filter(Boolean) }
}

test('zip do cardsfolder: todo .txt (com rebalanced e upcoming), barra normal, legível por outro leitor', () => {
  const forge = cloneDeMentira()
  const zip = path.join(temporaria('mtgpro-zip-'), 'cardsfolder.zip')
  const total = recursos.zipDoCardsfolder(path.join(forge, 'forge-gui', 'res', 'cardsfolder'), zip)
  const { pasta, nomes } = lerZip(zip)
  assert.deepEqual(nomes, ['a/abc.txt', 'rebalanced/a_abc.txt', 's/swan_song.txt', 'upcoming/nova.txt'])
  assert.equal(total, 4)
  // O conteúdo é o do working tree: o patch de IA vai junto.
  assert.match(fs.readFileSync(path.join(pasta, 's', 'swan_song.txt'), 'utf8'), /AI:RemoveDeck:Random/)
})

test('zip do cardsfolder é reprodutível: mesma entrada, mesmos bytes', () => {
  const forge = cloneDeMentira()
  const origem = path.join(forge, 'forge-gui', 'res', 'cardsfolder')
  const pasta = temporaria('mtgpro-zip-')
  recursos.zipDoCardsfolder(origem, path.join(pasta, '1.zip'))
  recursos.zipDoCardsfolder(origem, path.join(pasta, '2.zip'))
  assert.ok(fs.readFileSync(path.join(pasta, '1.zip')).equals(fs.readFileSync(path.join(pasta, '2.zip'))))
})

/** forge-res e forge-meta numa pasta temporária, como em target/recursos. */
function saidas() {
  const pasta = temporaria('mtgpro-res-')
  return { destino: path.join(pasta, 'forge-res'), destinoMeta: path.join(pasta, 'forge-meta') }
}

test('forge-res: res mínima com o zip, sem cardnames nem pastas de fora, mais MARCA; manifesto no forge-meta', () => {
  const forge = cloneDeMentira()
  const commit = git(forge, 'rev-parse', 'HEAD')
  const { destino, destinoMeta } = saidas()
  recursos.gerarForgeRes({ forge, destino, destinoMeta, appVersao: '9.8.7', forgeCodigo: commit, patchesPermitidos: PATCHES })

  const existe = (rel) => fs.existsSync(path.join(destino, ...rel.split('/')))
  assert.ok(existe('cardsfolder/cardsfolder.zip'))
  assert.deepEqual(fs.readdirSync(path.join(destino, 'cardsfolder')), ['cardsfolder.zip'])
  for (const pasta of ['editions', 'tokenscripts', 'formats', 'blockdata', 'defaults', 'ai', 'lists', 'setlookup']) {
    assert.ok(existe(pasta), `faltou ${pasta}`)
  }
  assert.ok(existe('languages/en-US.properties'))
  assert.ok(!existe('languages/cardnames-pt-BR.txt'), 'cardnames não vai (não faz falta em en-US)')
  assert.ok(!existe('skins') && !existe('sound'), 'pasta fora da res mínima foi junto')

  const marca = JSON.parse(fs.readFileSync(path.join(destino, 'MARCA.json'), 'utf8'))
  const shaDoPatch = crypto
    .createHash('sha256')
    .update(fs.readFileSync(path.join(forge, 'forge-gui', 'res', 'cardsfolder', 's', 'swan_song.txt')))
    .digest('hex')
  assert.deepEqual(marca, {
    v: 1,
    appVersao: '9.8.7',
    forgeCodigo: commit,
    scriptsAte: commit,
    patches: { 'cardsfolder/s/swan_song.txt': shaDoPatch },
    aceitas: [],
    recusadas: [],
  })

  // A res-base vira <ambiente>/res; o manifesto é do app, não do Forge, e não entra lá.
  assert.ok(!existe('res-manifest.json'), 'res-manifest.json dentro da res-base')
  assert.deepEqual(fs.readdirSync(destinoMeta), ['res-manifest.json'])
  const manifesto = JSON.parse(fs.readFileSync(path.join(destinoMeta, 'res-manifest.json'), 'utf8'))
  assert.equal(manifesto.v, 1)
  assert.equal(manifesto.commit, commit)
  // sha1 do blob do COMMIT (o original do Forge), que é o que o GitHub devolve.
  assert.equal(manifesto.blobs['cardsfolder/s/swan_song.txt'], git(forge, 'rev-parse', 'HEAD:forge-gui/res/cardsfolder/s/swan_song.txt'))
  assert.equal(manifesto.blobs['editions/Alpha.txt'], git(forge, 'rev-parse', 'HEAD:forge-gui/res/editions/Alpha.txt'))
  assert.equal(manifesto.subarvores['.'], git(forge, 'rev-parse', 'HEAD:forge-gui/res'))
  assert.equal(manifesto.subarvores['cardsfolder/a'], git(forge, 'rev-parse', 'HEAD:forge-gui/res/cardsfolder/a'))
  // O ls-tree -t também lista as árvores-mãe (forge-gui, forge-gui/res): não são caminhos da res.
  const pastasDaRes = ['cardsfolder', 'languages', ...recursos.PASTAS_DA_RES]
  for (const chave of Object.keys(manifesto.subarvores)) {
    assert.ok(chave === '.' || pastasDaRes.includes(chave.split('/')[0]), `subárvore fora da res: ${chave}`)
  }
  assert.equal(manifesto.blobs['skins/default/fundo.png'], undefined)
  assert.equal(manifesto.blobs['languages/cardnames-pt-BR.txt'], undefined)
})

test('forge-res recusa clone fora do FORGE_VERSION', () => {
  const forge = cloneDeMentira()
  assert.throws(
    () => recursos.gerarForgeRes({ forge, ...saidas(), appVersao: '1.0.0', forgeCodigo: 'f'.repeat(40), patchesPermitidos: PATCHES }),
    /FORGE_VERSION/,
  )
})

test('forge-res recusa edição no clone que não está no forge-patches (iria no instalador sem revisão)', () => {
  const casos = {
    'carta rastreada mudada': (forge) => escrever(forge, 'forge-gui/res/cardsfolder/a/abc.txt', 'Name:Abc\nAI:RemoveDeck:All\n'),
    'carta nova sem rastreio': (forge) => escrever(forge, 'forge-gui/res/cardsfolder/z/zeta.txt', 'Name:Zeta\n'),
    'carta nova ignorada pelo .gitignore': (forge) => {
      escrever(forge, '.gitignore', '*.local.txt\n')
      escrever(forge, 'forge-gui/res/cardsfolder/z/zeta.local.txt', 'Name:Zeta\n')
    },
    'carta apagada': (forge) => fs.rmSync(path.join(forge, 'forge-gui', 'res', 'cardsfolder', 'a', 'abc.txt')),
    'edição mudada': (forge) => escrever(forge, 'forge-gui/res/editions/Alpha.txt', '[metadata]\nCode=XXX\n'),
  }
  for (const [caso, mexer] of Object.entries(casos)) {
    const forge = cloneDeMentira()
    mexer(forge)
    const commit = git(forge, 'rev-parse', 'HEAD')
    assert.throws(
      () => recursos.gerarForgeRes({ forge, ...saidas(), appVersao: '1.0.0', forgeCodigo: commit, patchesPermitidos: PATCHES }),
      /forge-patches/,
      caso,
    )
  }
})

test('forge-res aceita mudança fora do pacote (skins, cardnames): não vai no instalador', () => {
  const forge = cloneDeMentira()
  escrever(forge, 'forge-gui/res/skins/default/fundo.png', 'outro png')
  escrever(forge, 'forge-gui/res/languages/cardnames-pt-BR.txt', 'Abc|Abc mudado\n')
  const commit = git(forge, 'rev-parse', 'HEAD')
  const { patches } = recursos.gerarForgeRes({ forge, ...saidas(), appVersao: '1.0.0', forgeCodigo: commit, patchesPermitidos: PATCHES })
  assert.equal(patches, 1)
})

test('forge-patches: aplicar.cjs e manifesto.json obrigatórios e no FORGE_VERSION', () => {
  const pasta = temporaria('mtgpro-patches-')
  const commit = 'a'.repeat(40)
  assert.throws(() => recursos.lerForgePatches(pasta, commit), /aplicar\.cjs/)
  fs.writeFileSync(path.join(pasta, 'aplicar.cjs'), '')
  assert.throws(() => recursos.lerForgePatches(pasta, commit), /manifesto\.json/)
  const manifesto = { forgeCommit: commit, arquivos: [{ caminho: 'cardsfolder/s/swan_song.txt', shaOriginal: '0'.repeat(64) }] }
  fs.writeFileSync(path.join(pasta, 'manifesto.json'), JSON.stringify(manifesto))
  assert.deepEqual(recursos.lerForgePatches(pasta, commit), {
    aplicar: path.join(pasta, 'aplicar.cjs'),
    caminhos: ['cardsfolder/s/swan_song.txt'],
  })
  assert.throws(() => recursos.lerForgePatches(pasta, 'b'.repeat(40)), /FORGE_VERSION/)
})

test('módulos do jre: os do plano mais o que o jdeps pedir, sem repetir', () => {
  const modulos = recursos.modulosDoJre('java.base,java.sql,jdk.charsets\r\n')
  assert.ok(modulos.includes('jdk.charsets'), 'módulo novo do jdeps entra')
  for (const m of ['java.base', 'java.desktop', 'jdk.unsupported', 'jdk.crypto.ec', 'jdk.zipfs']) assert.ok(modulos.includes(m), m)
  assert.equal(new Set(modulos).size, modulos.length)
  assert.deepEqual(modulos, [...modulos].sort())
})

test('sha256 do download: confere ou recusa', () => {
  const arquivo = path.join(temporaria('mtgpro-sha-'), 'x.zip')
  fs.writeFileSync(arquivo, 'abc')
  const certo = 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'
  assert.doesNotThrow(() => recursos.conferirSha256(arquivo, certo))
  assert.throws(() => recursos.conferirSha256(arquivo, '0'.repeat(64)), /sha256/)
})

test('Temurin fixo: versão, URL oficial e sha256 de 64 hex', () => {
  const { TEMURIN } = recursos
  assert.match(TEMURIN.versao, /^17\.\d+\.\d+/)
  assert.match(TEMURIN.url, /^https:\/\/github\.com\/adoptium\/temurin17-binaries\/releases\/download\//)
  assert.match(TEMURIN.sha256, /^[0-9a-f]{64}$/)
})

test('pastas vazias para o dev: o tauri-build pede cada pasta do bundle.resources, e só o publicar as gera', () => {
  const conf = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'web', 'src-tauri', 'tauri.conf.json'), 'utf8'))
  const pastasDoConf = Object.keys(conf.bundle.resources)
    .filter((origem) => origem.startsWith('target/recursos/') && !path.extname(origem))
    .map((origem) => origem.slice('target/recursos/'.length))
  assert.deepEqual([...recursos.PASTAS_GERADAS].sort(), pastasDoConf.sort())

  const pasta = path.join(temporaria('mtgpro-recursos-'), 'recursos')
  escrever(pasta, 'jre/bin/java.exe', 'java de verdade')
  const r = spawnSync(process.execPath, [path.join(__dirname, 'recursos-forge.cjs'), '--vazias', pasta], { encoding: 'utf8' })
  assert.equal(r.status, 0, r.stderr)
  for (const nome of recursos.PASTAS_GERADAS) assert.ok(fs.statSync(path.join(pasta, nome)).isDirectory(), nome)
  assert.deepEqual(fs.readdirSync(path.join(pasta, 'forge-res')), [])
  assert.equal(fs.readFileSync(path.join(pasta, 'jre', 'bin', 'java.exe'), 'utf8'), 'java de verdade', 'pasta que já existe fica como está')
})

test('tauri.conf.json leva forge-res para forge/res-base, forge-meta para forge/meta e jre para jre', () => {
  const conf = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'web', 'src-tauri', 'tauri.conf.json'), 'utf8'))
  assert.equal(conf.bundle.resources['target/recursos/forge-res'], 'forge/res-base')
  assert.equal(conf.bundle.resources['target/recursos/forge-meta'], 'forge/meta')
  assert.equal(conf.bundle.resources['target/recursos/jre'], 'jre')
})
