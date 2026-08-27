/**
 * Onde a mesa trava — medido, não suposto.
 *
 * O relato foi "parece tudo meio travado". Isso pode ser dez coisas diferentes,
 * e nove delas seriam consertadas por engano se eu chutasse: quem chuta otimiza
 * o que é fácil de otimizar, não o que está custando.
 *
 * Então isto mede três coisas que apontam para causas diferentes:
 *
 * 1. **Tarefa longa** (>50ms de JavaScript sem soltar a thread). Se existir,
 *    o culpado é cálculo — empacotamento do campo, remontagem de estado,
 *    medição de DOM. É o único caso em que "otimizar o algoritmo" é a resposta.
 * 2. **Tempo de quadro**. Quadro acima de ~16,7ms com pouca tarefa longa é
 *    custo de PINTURA, não de cálculo: sombra, filtro, blur, camada grande
 *    demais. A resposta aí é CSS, não algoritmo.
 * 3. **Contagem de elemento e de camada**. Muitos elementos compostos
 *    (transform/filter) explodem a memória de GPU e derrubam o quadro sem
 *    aparecer como tarefa longa nenhuma.
 *
 * Sem separar os três, "otimizar" vira loteria.
 *
 * Uso: node tools/gauntlet/perfilarMesa.cjs [fixture]
 */

const { chromium } = require('playwright-core')
const fs = require('node:fs')
const path = require('node:path')

const URL_BASE = process.env.MTGPRO_URL || 'http://127.0.0.1:5173'
const FIXTURE = process.argv[2] || 'forge4p'
/** `--reduzido` mede com `prefers-reduced-motion`, que desliga as animacoes
 *  de layout. Serve para separar custo de ANIMACAO de custo de estrutura. */
const REDUZIDO = process.argv.includes('--reduzido')
/** `--sem-hover` pula a passagem do mouse pelas cartas. Serve para separar o
 *  custo de TROCAR A CARTA EM FOCO do custo de desenhar a mesa. */
const SEM_HOVER = process.argv.includes('--sem-hover')
/** `--hover-sintetico` dispara o evento de ponteiro por dentro da pagina, sem
 *  o `hover()` do Playwright — que faz teste de acerto (`elementsFromPoint`)
 *  e rolagem a cada chamada, dentro da pagina, e portanto entra na conta de
 *  tarefa longa como se fosse custo do app. Serve para separar o custo REAL
 *  de passar o mouse do custo do instrumento que mede. */
const SINTETICO = process.argv.includes('--hover-sintetico')

function acharChrome() {
  if (process.env.CHROME_EXE) return process.env.CHROME_EXE
  const raiz = path.join(process.env.USERPROFILE || process.env.HOME, 'AppData/Local/ms-playwright')
  const versoes = fs.readdirSync(raiz).filter((d) => d.startsWith('chromium-')).sort().reverse()
  for (const v of versoes) {
    for (const sub of ['chrome-win64/chrome.exe', 'chrome-win/chrome.exe']) {
      const p = path.join(raiz, v, sub)
      if (fs.existsSync(p)) return p
    }
  }
  throw new Error('chromium do playwright nao encontrado; defina CHROME_EXE')
}

;(async () => {
  const browser = await chromium.launch({ executablePath: acharChrome(), headless: true })
  const page = await browser.newPage({ viewport: { width: 1716, height: 1183 }, deviceScaleFactor: 1 })

  await page.emulateMedia({ reducedMotion: REDUZIDO ? 'reduce' : 'no-preference' })
  await page.goto(`${URL_BASE}/?fixture=${FIXTURE}`, { waitUntil: 'networkidle' })
  await page.waitForSelector('[data-cell-id]')
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))))

  // Instala os observadores ANTES de mexer na tela.
  await page.evaluate(() => {
    const w = window
    w.__perf = { longtasks: [], quadros: [], eventos: [] }
    try {
      new PerformanceObserver((lista) => {
        for (const e of lista.getEntries()) {
          w.__perf.longtasks.push({ dur: Math.round(e.duration), inicio: Math.round(e.startTime) })
        }
      }).observe({ entryTypes: ['longtask'] })
    } catch { /* longtask nao suportado */ }

    let anterior = performance.now()
    const tique = () => {
      const agora = performance.now()
      w.__perf.quadros.push(agora - anterior)
      anterior = agora
      requestAnimationFrame(tique)
    }
    requestAnimationFrame(tique)
  })

  // Exercita a tela como um jogador exercitaria: passa o mouse pelas cartas
  // (troca a carta em foco, o caminho mais quente da tela) e troca de aba.
  if (!SEM_HOVER && SINTETICO) {
    // Mesmo numero de hovers, disparados de dentro: sem teste de acerto, sem
    // rolagem, sem nada do instrumento entrando na medicao.
    for (let i = 0; i < 14; i++) {
      await page.evaluate((k) => {
        const alvos = document.querySelectorAll('[data-card-id]')
        const el = alvos[k % alvos.length]
        if (el === undefined) return
        for (const tipo of ['pointerover', 'mouseover', 'pointerenter', 'mouseenter']) {
          el.dispatchEvent(new MouseEvent(tipo, { bubbles: true, cancelable: true }))
        }
      }, i)
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(r)))
    }
  }
  const cartas = SEM_HOVER || SINTETICO ? [] : await page.$$('[data-card-id]')
  for (const carta of cartas.slice(0, 14)) {
    try {
      await carta.hover({ timeout: 400 })
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(r)))
    } catch { /* carta coberta; segue */ }
  }
  for (const doc of ['FIELD_2', 'FIELD_1', 'FIELD_3', 'FIELD_1']) {
    const aba = await page.$(`[data-doc-id="${doc}"]`)
    if (aba !== null) {
      try { await aba.click({ timeout: 500 }) } catch { /* aba ausente nesta fixture */ }
      await page.evaluate(() => new Promise((r) => setTimeout(r, 260)))
    }
  }

  const perf = await page.evaluate(() => {
    const w = window
    const q = w.__perf.quadros.filter((x) => x > 0).sort((a, b) => a - b)
    const p = (f) => (q.length === 0 ? 0 : Math.round(q[Math.floor(q.length * f)] * 10) / 10)
    const contarCamadas = () => {
      let compostos = 0
      let comFiltro = 0
      let comSombra = 0
      for (const el of document.querySelectorAll('*')) {
        const cs = getComputedStyle(el)
        if (cs.transform !== 'none' || cs.willChange !== 'auto') compostos++
        if (cs.filter !== 'none' || cs.backdropFilter !== 'none') comFiltro++
        if (cs.boxShadow !== 'none') comSombra++
      }
      return { compostos, comFiltro, comSombra }
    }
    return {
      quadros: q.length,
      p50: p(0.5), p90: p(0.9), p99: p(0.99), pior: Math.round(q[q.length - 1] * 10) / 10,
      acima_de_16ms: q.filter((x) => x > 16.7).length,
      acima_de_33ms: q.filter((x) => x > 33).length,
      longtasks: w.__perf.longtasks.length,
      longtask_pior: w.__perf.longtasks.reduce((m, t) => Math.max(m, t.dur), 0),
      longtask_total: w.__perf.longtasks.reduce((s, t) => s + t.dur, 0),
      elementos: document.querySelectorAll('*').length,
      cartas: document.querySelectorAll('[data-card-id]').length,
      ...contarCamadas(),
    }
  })

  await browser.close()
  console.log(JSON.stringify({ fixture: FIXTURE, movimento: REDUZIDO ? 'reduzido' : 'normal', hover: SEM_HOVER ? 'nenhum' : SINTETICO ? 'sintetico' : 'playwright', ...perf }, null, 2))

  // Leitura, para nao precisar interpretar numero cru toda vez.
  const diag = []
  if (perf.longtask_pior > 50) diag.push(`CALCULO: tarefa longa de ${perf.longtask_pior}ms (total ${perf.longtask_total}ms em ${perf.longtasks} tarefas)`)
  if (perf.p90 > 20 && perf.longtask_pior <= 50) diag.push(`PINTURA: quadro p90 em ${perf.p90}ms sem tarefa longa — custo de pintar, nao de calcular`)
  if (perf.comFiltro > 40) diag.push(`FILTRO: ${perf.comFiltro} elementos com filter/backdrop-filter — cada um e uma passada de GPU`)
  if (perf.comSombra > 150) diag.push(`SOMBRA: ${perf.comSombra} elementos com box-shadow`)
  if (perf.compostos > 400) diag.push(`CAMADAS: ${perf.compostos} elementos com transform/will-change`)
  console.log(diag.length > 0 ? '\nDIAGNOSTICO:\n  - ' + diag.join('\n  - ') : '\nDIAGNOSTICO: nada acima dos limiares')
})().catch((e) => { console.error('perfil falhou:', e); process.exit(1) })
