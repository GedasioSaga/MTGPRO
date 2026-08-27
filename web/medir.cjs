// Mede o pior caso: quantos permanentes cada assento acumula ao longo do
// tempo, numa mesa de 4. Amostra em intervalos e reporta o pico por assento.
const { chromium } = require('playwright-core')
const path = require('path')

const EXE = process.env.CHROME_EXE ||
  path.join(process.env.USERPROFILE, 'AppData/Local/ms-playwright/chromium-1234/chrome-win64/chrome.exe')
const URL = process.env.MTGPRO_URL || 'http://127.0.0.1:5173'

const totalMs = parseInt(process.argv[2] || '150000', 10)
const amostraMs = 5000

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

  let peak = [0, 0, 0, 0]
  let peakTurn = 0
  const elapsed0 = Date.now()
  while (Date.now() - elapsed0 < totalMs) {
    await dorme(amostraMs)
    const info = await page.evaluate(() => {
      const seats = [...document.querySelectorAll('section[data-seat]')]
      const counts = seats.map((s) => {
        // O container do campo de batalha e o unico filho direto com overflow-y-auto.
        const board = [...s.querySelectorAll('div')].find((d) => getComputedStyle(d).overflowY === 'auto')
        return board ? board.querySelectorAll('.mtgc').length : -1
      })
      const turnoTxt = document.querySelector('.text-hud')?.textContent ?? ''
      return { counts, turnoTxt }
    })
    for (let i = 0; i < 4; i++) {
      if (info.counts[i] > peak[i]) peak[i] = info.counts[i]
    }
    console.log(JSON.stringify({ t: Date.now() - elapsed0, ...info }))
  }

  console.log('PICO_POR_ASSENTO', JSON.stringify(peak))
  await browser.close()
})().catch((e) => { console.error('FALHOU:', e.message); process.exit(1) })
