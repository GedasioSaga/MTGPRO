import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

import { ICONES_DE_PALAVRA_CHAVE } from '../../card/palavrasChave.ts'
import { classeDaPalavraChave } from '../../card/simbolos.ts'
import { GLIFOS, idDoGlifo } from './glifosDePalavraChave.ts'

// O mesmo arquivo de onde os contornos saíram: se a fonte mudar de versão, ou
// se a compactação dos números estragar um caminho (aconteceu: "4" seguido de
// ".5" virava "4.5"), este teste aponta qual glifo.
const FONTE = readFileSync(
  new URL('../../../../node_modules/mana-font/fonts/mana.svg', import.meta.url),
  'utf8',
)

const TOKEN = /[a-zA-Z]|[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?/g

function caminhoDaFonte(codigo: string): string {
  const tag = new RegExp(`<glyph\\b[^>]*unicode="&#x${codigo};"[^>]*>`).exec(FONTE)?.[0]
  assert.ok(tag, `glifo ${codigo} não está em mana.svg`)
  const d = /\sd="([^"]*)"/.exec(tag)?.[1]
  assert.ok(d, `glifo ${codigo} sem contorno`)
  return d
}

test('todo ícone de palavra-chave tem glifo, e é o mesmo da carta montada', () => {
  for (const icone of ICONES_DE_PALAVRA_CHAVE) {
    const glifo = GLIFOS[icone]
    assert.ok(glifo, icone)
    assert.equal(glifo.classe, classeDaPalavraChave(icone), icone)
    assert.equal(idDoGlifo(icone), `mtgpro-kw-${icone}`)
  }
})

test('cada contorno é o da Mana font, comando a comando, a menos de 0,05 unidade por número', () => {
  for (const icone of ICONES_DE_PALAVRA_CHAVE) {
    const { codigo, d } = GLIFOS[icone]
    const original = caminhoDaFonte(codigo).match(TOKEN) ?? []
    const compacto = d.match(TOKEN) ?? []
    assert.equal(compacto.length, original.length, `${icone}: número de tokens`)
    for (let i = 0; i < original.length; i += 1) {
      if (/^[a-zA-Z]$/.test(original[i])) {
        assert.equal(compacto[i], original[i], `${icone}: comando ${i}`)
      } else {
        assert.ok(Math.abs(Number(compacto[i]) - Number(original[i])) <= 0.05 + 1e-9, `${icone}: número ${i}`)
      }
    }
  }
})
