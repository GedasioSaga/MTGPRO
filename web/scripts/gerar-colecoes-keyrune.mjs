#!/usr/bin/env node
/**
 * Gera `src/components/card/colecoesKeyrune.ts`: os códigos de coleção que a
 * fonte Keyrune (Andrew Gioia, `keyrune` no npm) sabe desenhar.
 *
 * Só os CÓDIGOS entram no repositório. O desenho de cada símbolo continua no
 * pacote, em `node_modules`, como manda a regra de que arte da Wizards nunca
 * entra no repo. O app usa a lista para decidir se a coleção vira símbolo ou
 * continua como texto: classe inventada não quebra o build, só desenha o
 * glifo genérico da fonte, e isso seria um símbolo errado mostrado como certo.
 *
 * Rode de novo depois de atualizar o `keyrune`:
 *   node scripts/gerar-colecoes-keyrune.mjs
 * O teste `colecoesKeyrune.test.ts` falha enquanto a lista e o CSS instalado
 * discordarem.
 */
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const RAIZ = new URL('../', import.meta.url)
const CSS = new URL('node_modules/keyrune/css/keyrune.css', RAIZ)
const PACOTE = new URL('node_modules/keyrune/package.json', RAIZ)
const SAIDA = new URL('src/components/card/colecoesKeyrune.ts', RAIZ)

/**
 * Cada coleção é uma regra `.ss-<código>:before { content: ... }`, às vezes
 * agrupada com outra (`.ss-xdnd:before,\n.ss-afr:before`). Os modificadores
 * (`ss-grad`, `ss-border`, `ss-duo`) usam `::before`, com dois pontos, e por
 * isso ficam de fora.
 */
const REGRA_DE_COLECAO = /\.ss-([a-z0-9]+):before\b/g

export function extrairCodigos(css) {
  const codigos = new Set()
  for (const casamento of css.matchAll(REGRA_DE_COLECAO)) codigos.add(casamento[1])
  return [...codigos].sort()
}

function gerar() {
  const css = readFileSync(CSS, 'utf8')
  const { version } = JSON.parse(readFileSync(PACOTE, 'utf8'))
  const codigos = extrairCodigos(css)
  const linhas = []
  for (let i = 0; i < codigos.length; i += 12) {
    linhas.push(`  ${codigos.slice(i, i + 12).map((c) => `'${c}'`).join(', ')},`)
  }
  const arquivo = [
    '// Gerado por `scripts/gerar-colecoes-keyrune.mjs` a partir do CSS do',
    `// keyrune@${version}. Não edite à mão: rode o script de novo.`,
    '',
    `export const VERSAO_DO_KEYRUNE = '${version}'`,
    '',
    '/** Códigos de coleção, em minúsculas, que a fonte Keyrune desenha. */',
    'export const COLECOES_DO_KEYRUNE: ReadonlySet<string> = new Set([',
    ...linhas,
    '])',
    '',
  ].join('\n')
  writeFileSync(SAIDA, arquivo)
  console.log(`${codigos.length} coleções do keyrune@${version} em ${fileURLToPath(SAIDA)}`)
}

if (process.argv[1] !== undefined && fileURLToPath(import.meta.url) === process.argv[1]) gerar()
