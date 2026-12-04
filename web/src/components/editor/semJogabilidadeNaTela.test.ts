import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

// Pedido de 04/12/2026: com o Forge jogando todas as cartas, "jogável" e "sem
// regras" deixaram de ser coisa que a tela mostra ou filtra. A flag `playable`
// continua nos tipos, no servidor e no banco porque o motor MTGPRO ainda
// depende dela (a recusa da rota, o aviso do lobby); quem não pode mais lê-la
// são estas telas, que o jogador usa com o Forge.
const TELAS: readonly string[] = [
  './BuscaDeCartas.tsx',
  './PreviaDaCarta.tsx',
  './ListaDoDeck.tsx',
  './PainelDeAnalise.tsx',
  '../card/CardModal.tsx',
  '../hud/CardBrowser.tsx',
  '../menu/MenuStatus.tsx',
]

// Com e sem acento, e colado (`semRegras`, `contagemJogavel`): o painel de
// análise só escrevia o número de jogáveis, sem a palavra na tela.
const PROIBIDOS: readonly RegExp[] = [
  /jog[aá]ve(?:l|is)/i,
  /jogabilidade/i,
  /sem ?regras/i,
  /motor sabe jogar/i,
  /\bplayable\b/,
]

for (const tela of TELAS) {
  test(`${tela} nao fala em jogavel nem em sem regras`, () => {
    const fonte = readFileSync(new URL(tela, import.meta.url), 'utf8')
    const achados = fonte
      .split('\n')
      .map((linha, i) => ({ linha: linha.trim(), numero: i + 1 }))
      .filter(({ linha }) => PROIBIDOS.some((padrao) => padrao.test(linha)))
      .map(({ linha, numero }) => `${numero}: ${linha}`)
    assert.deepEqual(achados, [])
  })
}
