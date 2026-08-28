// Analisa um baralho gerado (arquivo texto) contra data/catalog.db e imprime
// um resumo de mecanicas: contagem de gatilho de entrada, marcador, sacrificio,
// remocao, compra e combate — para escolher baralhos variados no acervo de
// teste. Uso interno, nao faz parte do produto.
//
//   node tools/analisar-deck.mjs <arquivo.txt> [--db=data/catalog.db]

import { DatabaseSync } from 'node:sqlite'
import { readFileSync } from 'node:fs'

function parseArgs(argv) {
  const args = { db: 'data/catalog.db', arquivo: null }
  for (const bruto of argv) {
    if (bruto.startsWith('--db=')) args.db = bruto.slice(5)
    else if (!args.arquivo) args.arquivo = bruto
  }
  if (!args.arquivo) throw new Error('uso: node tools/analisar-deck.mjs <arquivo.txt> [--db=...]')
  return args
}

function lerNomes(caminho) {
  const texto = readFileSync(caminho, 'utf8')
  let comandante = null
  const nomes = []
  let secao = null
  for (const bruta of texto.split('\n')) {
    const linha = bruta.trim()
    if (!linha || linha.startsWith('//') || linha.startsWith('#')) continue
    if (linha === 'Commander') { secao = 'commander'; continue }
    if (linha === 'Deck') { secao = 'deck'; continue }
    const m = linha.match(/^(\d+)\s+(.+)$/)
    if (!m) continue
    const nome = m[2]
    if (secao === 'commander') comandante = nome
    else nomes.push(nome)
  }
  return { comandante, nomes }
}

const PADROES = {
  gatilhoEntrada: /when(ever)? [^.]*enters(?! the battlefield tapped and)/i,
  marcador: /\+1\/\+1 counter|-1\/-1 counter|proliferate/i,
  sacrificio: /sacrifice (a|an|another)/i,
  remocao: /(destroy target|exile target|deals? \d+ damage to (target|each|any))/i,
  compra: /draw (a card|two cards|three cards|[0-9]+ cards?)/i,
  keywordsCombate: /\b(flying|trample|double strike|first strike|deathtouch|menace)\b/i,
  reanimacao: /return[^.]*from your graveyard to the battlefield/i,
  roubo: /gain control of/i,
}

function main() {
  const args = parseArgs(process.argv.slice(2))
  const db = new DatabaseSync(args.db, { readOnly: true })
  const { comandante, nomes } = lerNomes(args.arquivo)
  const stmt = db.prepare('SELECT name, type_line_text, oracle_text, mana_value, color_identity FROM cards WHERE name = ?')

  const buscar = (nome) => stmt.get(nome)
  const cComandante = comandante ? buscar(comandante) : null

  const contagem = Object.fromEntries(Object.keys(PADROES).map((k) => [k, 0]))
  let naoAchadas = []
  for (const nome of nomes) {
    const carta = buscar(nome)
    if (!carta) { naoAchadas.push(nome); continue }
    const texto = carta.oracle_text || ''
    for (const [chave, re] of Object.entries(PADROES)) {
      if (re.test(texto)) contagem[chave] += 1
    }
  }

  console.log(`arquivo: ${args.arquivo}`)
  console.log(`comandante: ${comandante} | mv=${cComandante?.mana_value ?? '?'} | identidade=${cComandante?.color_identity ?? '?'}`)
  if (cComandante) console.log(`  oracle: ${(cComandante.oracle_text || '').replace(/\n/g, ' | ')}`)
  console.log(`cartas: ${nomes.length} | nao encontradas: ${naoAchadas.length}${naoAchadas.length ? ' -> ' + naoAchadas.join(', ') : ''}`)
  console.log('mecanicas:', JSON.stringify(contagem))
  db.close()
}

main()
