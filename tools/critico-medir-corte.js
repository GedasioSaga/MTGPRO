// Critico independente: mede corte via getBoundingClientRect, nao confia no
// relatorio do agente. Compara CADA .mtgc do campo de batalha contra a
// <section data-seat> que o contem. Tambem mede a menor carta em tela e
// verifica se alguma criatura foi agrupada (defeito, so terreno pode).
const { chromium } = require('playwright-core')
const path = require('path')

const EXE = process.env.CHROME_EXE ||
  path.join(process.env.USERPROFILE, 'AppData/Local/ms-playwright/chromium-1234/chrome-win64/chrome.exe')
const URL = process.env.MTGPRO_URL || 'http://127.0.0.1:5173'

const args = process.argv.slice(2)
const flag = (nome, padrao) => {
  const i = args.indexOf('--' + nome)
  return i >= 0 && args[i + 1] ? args[i + 1] : padrao
}
const saida = args[0] && !args[0].startsWith('--') ? args[0] : 'critico-tela.png'
const jogadores = flag('jogadores', '4')
const formato = flag('formato', 'Commander')
const deck = flag('deck', 'Storm of Adeliz')
const espera = parseInt(flag('espera', '90000'), 10)

const dorme = (ms) => new Promise((r) => setTimeout(r, ms))

;(async () => {
  const browser = await chromium.launch({ executablePath: EXE, headless: true })
  const page = await browser.newPage({ viewport: { width: 1920, height: 1080 } })

  await page.goto(URL, { waitUntil: 'domcontentloaded' })
  await dorme(1500)

  const clicar = (texto, exato) => page.evaluate(([t, ex]) => {
    const b = [...document.querySelectorAll('button')]
      .find((x) => (ex ? x.innerText.trim() === t : x.innerText.includes(t)))
    if (b) { b.click(); return true }
    return false
  }, [texto, exato])

  await clicar('DUELO', false); await dorme(700)
  await clicar(formato, true); await dorme(700)
  await clicar(jogadores, true); await dorme(700)
  await page.evaluate((d) => {
    ;[...document.querySelectorAll('button')]
      .filter((b) => b.innerText.includes(d) && !b.innerText.includes('ILEGAL'))
      .forEach((b) => b.click())
  }, deck)
  await dorme(500)
  if (jogadores === '4') { await clicar('4×', true); await dorme(300) }
  if (jogadores === '2') { await clicar('2×', true); await dorme(300) }
  await clicar('INICIAR', false)

  await dorme(espera)

  await page.screenshot({ path: saida, fullPage: false })

  const medicao = await page.evaluate(() => {
    const secoes = [...document.querySelectorAll('section[data-seat], section[aria-label^="Jogador"]')]
    const resultado = secoes.map((secao, i) => {
      const secaoRect = secao.getBoundingClientRect()
      // O campo de batalha e o ULTIMO div filho direto do <section> (depois
      // do header e da linha de mao/pilhas) — precisamos escopar so nele,
      // senao contaminamos a medida com os .mtgc de 46px das pilhas de
      // cemiterio/exilio/comando, que sao carta em miniatura de propósito.
      const filhosDiv = [...secao.children].filter((c) => c.tagName === 'DIV')
      const campo = filhosDiv[filhosDiv.length - 1] ?? secao
      const campoRect = campo.getBoundingClientRect()
      const cartas = [...campo.querySelectorAll('.mtgc')]
      let cortadas = 0
      const larguras = []
      const detalhes = []
      for (const carta of cartas) {
        const r = carta.getBoundingClientRect()
        larguras.push(r.width)
        const deltaBottomSecao = r.bottom - secaoRect.bottom
        const deltaRightSecao = r.right - secaoRect.right
        const deltaBottomCampo = r.bottom - campoRect.bottom
        const deltaRightCampo = r.right - campoRect.right
        const cortada = deltaBottomSecao > 0.5 || deltaRightSecao > 0.5 || deltaBottomCampo > 0.5 || deltaRightCampo > 0.5
        if (cortada) {
          cortadas += 1
          const nome = carta.querySelector('[class*="name"]')?.textContent
            ?? carta.getAttribute('aria-label')
            ?? carta.closest('[title]')?.getAttribute('title')
            ?? null
          detalhes.push({ nome, deltaBottomSecao, deltaRightSecao, deltaBottomCampo, deltaRightCampo, rect: r })
        }
      }
      return {
        assento: i,
        totalCartas: cartas.length,
        cortadas,
        menorLargura: larguras.length ? Math.min(...larguras) : null,
        campoRectH: campoRect.height,
        campoScrollH: campo.scrollHeight,
        detalhes,
      }
    })
    // Deteccao de agrupamento de criatura: qualquer badge ×N num permanente
    // cujo primeiro card-name nao pareca terreno basico. Aproximado: le o
    // atributo do slot mais proximo.
    const badges = [...document.querySelectorAll('.zone-pile__count')]
    const badgesNoCanpo = badges.filter((b) => {
      const wrapper = b.closest('section')
      return wrapper && wrapper.matches('section[data-seat]')
    }).map((b) => {
      const cardEl = b.closest('div')?.querySelector('.mtgc')
      const nome = cardEl?.querySelector('[class*="name"]')?.textContent || cardEl?.getAttribute('aria-label') || null
      return { texto: b.textContent, nome }
    })
    return { resultado, badgesNoCanpo }
  })

  console.log(JSON.stringify({ saida, espera, medicao }, null, 2))
  await browser.close()
})()
