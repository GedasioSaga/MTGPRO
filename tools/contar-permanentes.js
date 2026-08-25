// Conta quantos permanentes cada assento tem no DOM (visiveis ou cortados
// pelo overflow), para medir o PIOR CASO antes de escolher a correcao.
const { chromium } = require('playwright-core')
const path = require('path')

const EXE = process.env.CHROME_EXE ||
  path.join(process.env.USERPROFILE, 'AppData/Local/ms-playwright/chromium-1234/chrome-win64/chrome.exe')
const URL = process.env.MTGPRO_URL || 'http://127.0.0.1:5173'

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
  await clicar('Commander', true); await dorme(700)
  await clicar('4', true); await dorme(700)
  await page.evaluate((d) => {
    ;[...document.querySelectorAll('button')]
      .filter((b) => b.innerText.includes(d) && !b.innerText.includes('ILEGAL'))
      .forEach((b) => b.click())
  }, 'Storm of Adeliz')
  await dorme(500)
  await clicar('4×', true); await dorme(300)
  await clicar('INICIAR', false)

  await dorme(90000)

  const info = await page.evaluate(() => {
    const seats = [...document.querySelectorAll('[data-seat]')]
    return seats.map((seat, i) => {
      // O grid do campo eh o segundo filho com overflow-y-auto (classe grid)
      const field = seat.querySelector('.overflow-y-auto')
      const cards = field ? field.querySelectorAll('img, [class*="mtgc"]').length : -1
      // conta mais preciso: filhos diretos do grid do campo
      const directChildren = field ? field.children.length : -1
      const rect = field ? field.getBoundingClientRect() : null
      const scrollH = field ? field.scrollHeight : -1
      const clientH = field ? field.clientHeight : -1
      return { seat: i, directChildren, scrollH, clientH, cortado: scrollH > clientH, rectH: rect ? rect.height : null }
    })
  })

  console.log(JSON.stringify(info, null, 2))
  await browser.close()
})()
