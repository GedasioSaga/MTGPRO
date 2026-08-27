/**
 * Prova que o dock MEXE — não que a geometria dele calcula certo.
 *
 * A distinção importa. A geometria pura (`dockGeometry.ts`) foi testada em
 * isolamento e passa. Mas entre "a função devolve o retângulo certo" e "o
 * usuário arrasta a divisória e a tela obedece" existem eventos de ponteiro,
 * `ResizeObserver`, `setState` do React e transformações de `motion` — nenhum
 * dos quais um teste de função pura toca. Este projeto não tem jsdom nem
 * runner de componente, então o único jeito honesto de verificar essa camada é
 * dirigir um navegador de verdade.
 *
 * O que se verifica aqui é o INVARIANTE, não a aparência: depois de cada
 * interação o layout continua íntegro — as células cobrem a área toda, sem
 * sobreposição e sem buraco. Buraco no dock não aparece como erro; aparece como
 * um retângulo preto no meio da tela, e ninguém liga um retângulo preto a um
 * arraste que aconteceu três minutos antes.
 *
 * Uso: node tools/gauntlet/provarDock.cjs [fixture]
 * Sai 0 se todas as interações preservaram o invariante, 1 se alguma quebrou.
 */

const { chromium } = require('playwright-core')
const fs = require('node:fs')
const path = require('node:path')

const LARGURA = 1716
const ALTURA = 1183
const URL_BASE = process.env.MTGPRO_URL || 'http://127.0.0.1:5173'
const FIXTURE = process.argv[2] || 'forge3p'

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

const falhas = []
function exigir(condicao, mensagem) {
  if (!condicao) falhas.push(mensagem)
}

/** Lê os retângulos das células como o navegador realmente os pintou. */
async function lerCelulas(page) {
  return page.evaluate(() => {
    const fora = {}
    for (const el of document.querySelectorAll('[data-cell-id]')) {
      const r = el.getBoundingClientRect()
      fora[el.getAttribute('data-cell-id')] = { x: r.x, y: r.y, w: r.width, h: r.height }
    }
    const raiz = document.querySelector('[data-dock-root]')
    const rr = raiz === null ? null : raiz.getBoundingClientRect()
    return { celulas: fora, area: rr === null ? null : { x: rr.x, y: rr.y, w: rr.width, h: rr.height } }
  })
}

/**
 * O invariante: cobertura total, zero sobreposição.
 *
 * Tolerância de 2px por borda, mesma do portão de geometria — abaixo disso é
 * arredondamento, acima é buraco.
 */
function conferirIntegridade(estado, rotulo) {
  const { celulas, area } = estado
  if (area === null) { falhas.push(`${rotulo}: [data-dock-root] sumiu`); return }
  const lista = Object.entries(celulas)
  if (lista.length === 0) { falhas.push(`${rotulo}: nenhuma celula`); return }

  const areaTotal = area.w * area.h
  const soma = lista.reduce((s, [, c]) => s + c.w * c.h, 0)
  const cobertura = soma / areaTotal
  exigir(
    Math.abs(cobertura - 1) < 0.02,
    `${rotulo}: cobertura ${(100 * cobertura).toFixed(1)}% — sobra buraco ou celula empilhada`,
  )

  for (let i = 0; i < lista.length; i++) {
    for (let j = i + 1; j < lista.length; j++) {
      const [ida, a] = lista[i]
      const [idb, b] = lista[j]
      const sx = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)
      const sy = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y)
      exigir(
        sx <= 2 || sy <= 2,
        `${rotulo}: ${ida} e ${idb} se sobrepoem em ${Math.round(sx)}x${Math.round(sy)}px`,
      )
    }
  }
}

/** Arrasta em passos: um único `mouse.move` não dispara `pointermove` intermediário. */
async function arrastar(page, de, para, passos = 12) {
  await page.mouse.move(de.x, de.y)
  await page.mouse.down()
  for (let i = 1; i <= passos; i++) {
    await page.mouse.move(
      de.x + ((para.x - de.x) * i) / passos,
      de.y + ((para.y - de.y) * i) / passos,
    )
  }
  await page.mouse.up()
  // Deixa o React aplicar o estado e o motion assentar antes de medir.
  await page.evaluate(() => new Promise((r) => setTimeout(() => requestAnimationFrame(r), 350)))
}

;(async () => {
  const browser = await chromium.launch({ executablePath: acharChrome(), headless: true })
  const page = await browser.newPage({ viewport: { width: LARGURA, height: ALTURA }, deviceScaleFactor: 1 })

  const erros = []
  page.on('pageerror', (e) => erros.push(String(e)))
  page.on('console', (m) => { if (m.type() === 'error') erros.push(m.text()) })

  // Layout guardado de uma execucao anterior falsearia o teste: comeca limpo.
  await page.goto(`${URL_BASE}/?fixture=${FIXTURE}`, { waitUntil: 'domcontentloaded' })
  await page.evaluate(() => window.localStorage.clear())
  await page.goto(`${URL_BASE}/?fixture=${FIXTURE}`, { waitUntil: 'networkidle' })
  await page.waitForSelector('[data-cell-id]', { timeout: 15000 })
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))))

  const inicial = await lerCelulas(page)
  conferirIntegridade(inicial, 'inicial')

  const relato = { inicial: {}, depois: {} }
  for (const [id, c] of Object.entries(inicial.celulas)) {
    relato.inicial[id] = `${Math.round(c.w)}x${Math.round(c.h)}`
  }

  // --- Interacao 1: arrastar a divisoria vertical entre a coluna esquerda e o
  //     centro. A alca vive nos 5px internos da borda direita da celula.
  const esquerda = inicial.celulas['c-reports']
  if (esquerda !== undefined) {
    const borda = { x: esquerda.x + esquerda.w - 2, y: esquerda.y + esquerda.h / 2 }
    await arrastar(page, borda, { x: borda.x + 90, y: borda.y })
    const depois = await lerCelulas(page)
    conferirIntegridade(depois, 'apos arrastar divisoria')
    const nova = depois.celulas['c-reports']
    exigir(
      nova !== undefined && nova.w > esquerda.w + 20,
      `divisoria nao moveu: ${Math.round(esquerda.w)}px -> ${Math.round(nova?.w ?? 0)}px (esperado ~+90)`,
    )
    // A vizinha tem que ter cedido a mesma largura: sem isso a soma nao fecha.
    const centroAntes = inicial.celulas['c-field-top']
    const centroDepois = depois.celulas['c-field-top']
    if (centroAntes !== undefined && centroDepois !== undefined) {
      exigir(
        centroDepois.w < centroAntes.w,
        'a celula vizinha nao cedeu largura — o arraste esticou o layout em vez de redistribuir',
      )
    }
  } else {
    falhas.push('celula c-reports ausente; nao deu para testar redimensionamento')
  }

  // --- Interacao 2: arrastar uma aba para o corpo de outra celula (fundir).
  const abaCombat = await page.$('[data-doc-id="REPORT_COMBAT"]')
  const alvo = (await lerCelulas(page)).celulas['c-detail']
  if (abaCombat !== null && alvo !== undefined) {
    const caixa = await abaCombat.boundingBox()
    if (caixa !== null) {
      await arrastar(
        page,
        { x: caixa.x + caixa.width / 2, y: caixa.y + caixa.height / 2 },
        { x: alvo.x + alvo.w / 2, y: alvo.y + alvo.h / 2 },
        16,
      )
      const depois = await lerCelulas(page)
      conferirIntegridade(depois, 'apos arrastar aba')
      const foi = await page.evaluate(() => {
        const el = document.querySelector('[data-doc-id="REPORT_COMBAT"]')
        if (el === null) return null
        const celula = el.closest('[data-cell-id]')
        return celula === null ? null : celula.getAttribute('data-cell-id')
      })
      exigir(foi !== null, 'a aba REPORT_COMBAT sumiu do DOM depois do arraste')
      relato.abaCombatEm = foi
    }
  } else {
    falhas.push('aba REPORT_COMBAT ou celula c-detail ausente; nao deu para testar arraste de aba')
  }

  const final = await lerCelulas(page)
  for (const [id, c] of Object.entries(final.celulas)) {
    relato.depois[id] = `${Math.round(c.w)}x${Math.round(c.h)}`
  }

  exigir(erros.length === 0, `erro no console: ${erros.slice(0, 3).join(' | ')}`)

  fs.mkdirSync('docs/cmp', { recursive: true })
  await page.screenshot({ path: 'docs/cmp/dock-mexido.png' })
  await browser.close()

  console.log(JSON.stringify(relato, null, 2))
  if (falhas.length > 0) {
    console.error(`\nDOCK: QUEBRADO (${falhas.length})`)
    for (const f of falhas) console.error(`  - ${f}`)
    process.exit(1)
  }
  console.log('\nDOCK: OK — redimensionar e arrastar aba preservaram o invariante')
})().catch((e) => { console.error('prova do dock falhou:', e); process.exit(1) })
