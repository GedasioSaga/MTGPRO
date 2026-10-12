/**
 * O portão de validade da mesa de duelo.
 *
 * Roda ANTES de qualquer julgamento de qualidade, e responde uma pergunta só:
 * "esta tela é válida?". Não responde "está bonita?" — isso é do juiz cego, e
 * misturar as duas faz o juiz ranquear coisa quebrada contra coisa quebrada.
 *
 * A regra que este arquivo existe para cumprir: a checagem roda na MESMA
 * representação que o juiz julga. O juiz olha pixel, então aqui se mede pixel —
 * retângulo real no DOM depois do layout, captura no tamanho exato. Validar o
 * modelo de dados enquanto o juiz olha a tela produz falso verde, que é o pior
 * resultado possível, porque um teste que passa mente com autoridade.
 *
 * Uso:
 *   node tools/gauntlet/medirTela.cjs [saida.png]
 *
 * Espera o Vite já rodando em MTGPRO_URL (padrão http://127.0.0.1:5173).
 * Sai com 0 se tudo passou, 1 se qualquer invariante falhou.
 */

const { chromium } = require('playwright-core')
const fs = require('node:fs')
const path = require('node:path')

// O tamanho do screenshot oficial do Forge. A comparação só vale no mesmo
// enquadramento: mesma largura, mesma altura, mesmo recorte.
const LARGURA = 1716
const ALTURA = 1183

const URL_BASE = process.env.MTGPRO_URL || 'http://127.0.0.1:5173'
const SAIDA = process.argv[2] || path.join('docs', 'cmp', 'nosso.png')
/** Qual mesa congelada carregar. `forge3p` (padrão) ou `forge4p`. */
const FIXTURE = process.argv[3] || 'forge3p'
/**
 * Quantas abas de campo de oponente a mesa deve ter, somando as faixas.
 *
 * É o que separa "a mesa de quatro carrega" de "a mesa de quatro FUNCIONA": com
 * quatro assentos, três oponentes têm que aparecer — dois como abas na faixa
 * de cima, um na segunda faixa. Se um sumir, a tela carrega bonita e o jogador
 * simplesmente nunca vê aquela mesa (foi o defeito de 12/10/2026).
 */
const ABAS_DE_CAMPO_ESPERADAS = FIXTURE === 'forge4p' ? 3 : 2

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

/**
 * `forge-gui/res/defaults/match.xml`, as mesmas oito células.
 *
 * Duplicado de propósito em relação a `web/src/components/forge/layout.ts`: se
 * o código de layout se enganar, um gate que lê o próprio código enganado
 * concorda com o engano. A cópia independente é o que dá a esta medição algum
 * valor. Se as duas divergirem, é para doer.
 */
const CELULAS_DO_DUELO = [
  { id: 'c-reports', x: 0.0, y: 0.0, w: 0.2, h: 0.617 },
  { id: 'c-dock', x: 0.0, y: 0.617, w: 0.2, h: 0.115 },
  { id: 'c-message', x: 0.0, y: 0.732, w: 0.2, h: 0.268 },
  { id: 'c-field-top', x: 0.2, y: 0.0, w: 0.6, h: 0.364 },
  { id: 'c-hand', x: 0.2, y: 0.732, w: 0.6, h: 0.268 },
  { id: 'c-detail', x: 0.8, y: 0.0, w: 0.2, h: 0.466 },
  { id: 'c-field-bottom', x: 0.2, y: 0.364, w: 0.6, h: 0.368 },
  { id: 'c-picture', x: 0.8, y: 0.466, w: 0.2, h: 0.534 },
]

/**
 * Mesa de três e de quatro (decisão do dono do projeto, 12/10/2026): cada
 * oponente tem a sua faixa de campo, empilhada acima da sua, e o excedente do
 * quarto jogador vira aba na faixa de cima. A coluna do meio acima da mão
 * (0 a 0.732) se reparte em três faixas iguais — oponente, oponente, você.
 * As outras seis células continuam as do `match.xml`.
 */
const TERCO = 0.732 / 3
const CELULAS_MULTI = [
  ...CELULAS_DO_DUELO.filter((c) => c.id !== 'c-field-top' && c.id !== 'c-field-bottom'),
  { id: 'c-field-top', x: 0.2, y: 0.0, w: 0.6, h: TERCO },
  { id: 'c-field-top-2', x: 0.2, y: TERCO, w: 0.6, h: TERCO },
  { id: 'c-field-bottom', x: 0.2, y: 2 * TERCO, w: 0.6, h: TERCO },
]

// As duas fixtures existentes são de mesa com mais de dois assentos.
const CELULAS_ESPERADAS = CELULAS_MULTI

/** As dez cores medidas do `sprite_icons.png`. Exatas, sem tolerância. */
const CORES_ESPERADAS = {
  THEME: '#1A1A1A',
  BORDERS: '#FFFFFF',
  ZEBRA: '#213D49',
  HOVER: '#4E626A',
  ACTIVE: '#437991',
  INACTIVE: '#383838',
  PHASE_INACTIVE_ENABLED: '#3CABC7',
  PHASE_INACTIVE_DISABLED: '#504C49',
  PHASE_ACTIVE_ENABLED: '#FFDD4A',
  PHASE_ACTIVE_DISABLED: '#FFDC97',
}

/** Tolerância em pixel. 2px cobre arredondamento de borda e nada além disso. */
const TOL = 2

const falhas = []
function exigir(condicao, mensagem) {
  if (!condicao) falhas.push(mensagem)
}

;(async () => {
  const browser = await chromium.launch({ executablePath: acharChrome(), headless: true })
  const page = await browser.newPage({
    viewport: { width: LARGURA, height: ALTURA },
    deviceScaleFactor: 1,
  })

  const erros = []
  page.on('pageerror', (e) => erros.push(String(e)))
  page.on('console', (m) => {
    if (m.type() === 'error') erros.push(m.text())
  })

  await page.goto(`${URL_BASE}/?fixture=${FIXTURE}`, { waitUntil: 'networkidle' })

  // A tela só está pronta quando o dock resolveu a geometria. Esperar por
  // tempo fixo daria medição instável; esperar pelo seletor dá determinismo.
  try {
    await page.waitForSelector('[data-cell-id]', { timeout: 15000 })
  } catch {
    falhas.push('nenhum [data-cell-id] apareceu em 15s — o dock nao montou')
  }

  // Um quadro extra para o layout assentar antes de medir.
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))))

  const medido = await page.evaluate(() => {
    const celulas = {}
    for (const el of document.querySelectorAll('[data-cell-id]')) {
      const r = el.getBoundingClientRect()
      celulas[el.getAttribute('data-cell-id')] = { x: r.x, y: r.y, w: r.width, h: r.height }
    }
    // As fracoes do match.xml sao da AREA DE CONTEUDO, nao do viewport: no
    // Forge o `pnlContent` ja desconta a barra de menu antes de converter
    // fracao em pixel (`SResizingUtil.java:145-191`). Medir contra o viewport
    // reprovaria um layout correto so porque existe barra de menu em cima.
    const raiz = document.querySelector('[data-dock-root]')
    const rr = raiz === null ? null : raiz.getBoundingClientRect()
    const doc = document.documentElement
    return {
      celulas,
      area: rr === null ? null : { x: rr.x, y: rr.y, w: rr.width, h: rr.height },
      skin: window.__FORGE_SKIN__ ?? null,
      // Barra de rolagem horizontal no corpo significa que algo vazou da tela.
      scrollX: doc.scrollWidth - doc.clientWidth,
      cartas: document.querySelectorAll('[data-card-id]').length,
      assentos: document.querySelectorAll('[data-player-id]').length,
      abas: [...document.querySelectorAll('[data-doc-id]')].map((e) => e.getAttribute('data-doc-id')),
    }
  })

  // --- Invariante 1: as células nas frações do match.xml (+ faixas) ----------
  const area = medido.area
  if (area === null) {
    falhas.push('[data-dock-root] ausente — sem ele nao da para saber a area de conteudo')
  } else {
    for (const esperada of CELULAS_ESPERADAS) {
      const m = medido.celulas[esperada.id]
      if (m === undefined) {
        falhas.push(`celula ausente: ${esperada.id}`)
        continue
      }
      // Mesmo arredondamento que o Forge: arredonda as BORDAS, nao as
      // larguras (`SResizingUtil.java:153-158`). Arredondar largura faz duas
      // celulas vizinhas divergirem em 1px e abre uma fresta preta.
      const x0 = Math.round(area.x + esperada.x * area.w)
      const y0 = Math.round(area.y + esperada.y * area.h)
      const alvo = {
        x: x0,
        y: y0,
        w: Math.round(area.x + (esperada.x + esperada.w) * area.w) - x0,
        h: Math.round(area.y + (esperada.y + esperada.h) * area.h) - y0,
      }
      for (const eixo of ['x', 'y', 'w', 'h']) {
        const delta = Math.abs(m[eixo] - alvo[eixo])
        exigir(
          delta <= TOL,
          `${esperada.id}.${eixo}: ${m[eixo].toFixed(1)} != ${alvo[eixo]} (delta ${delta.toFixed(1)}px, tolerancia ${TOL})`,
        )
      }
    }
  }

  // --- Invariante 2: a paleta nao derivou -----------------------------------
  if (medido.skin === null) {
    falhas.push('window.__FORGE_SKIN__ ausente — nao da para conferir a paleta')
  } else {
    for (const [nome, hex] of Object.entries(CORES_ESPERADAS)) {
      const lido = medido.skin[nome]?.hex
      exigir(lido === hex, `cor ${nome}: ${lido} != ${hex}`)
    }
  }

  // --- Invariante 3: nada vazou da tela ------------------------------------
  exigir(medido.scrollX <= 0, `corpo rola na horizontal em ${medido.scrollX}px`)

  // --- Invariante 4: a mesa tem conteudo -----------------------------------
  // Sem isto, uma tela em branco passaria em tudo acima e o juiz compararia
  // um retangulo preto com o Forge.
  exigir(medido.cartas > 0, 'nenhum [data-card-id] na tela — nao ha carta desenhada')
  exigir(medido.assentos > 0, 'nenhum [data-player-id] — TargetArrows perde a ancora')

  // --- Invariante 4b: cada oponente tem a propria aba de campo --------------
  // `FIELD_0` NAO entra na conta: o campo do jogador local mora numa celula
  // propria, nao e aba de oponente. Contar ele reprovava uma mesa correta.
  const abasDeOponente = new Set(
    medido.abas.filter((d) => d !== null && d.startsWith('FIELD_') && d !== 'FIELD_0'),
  )
  exigir(
    abasDeOponente.size === ABAS_DE_CAMPO_ESPERADAS,
    `abas de oponente: ${abasDeOponente.size} (${[...abasDeOponente].join(',')}) != ${ABAS_DE_CAMPO_ESPERADAS} esperadas para ${FIXTURE}`,
  )

  // --- Invariante 5: nada explodiu -----------------------------------------
  exigir(erros.length === 0, `erro no console: ${erros.slice(0, 3).join(' | ')}`)

  // --- A captura que o juiz vai olhar --------------------------------------
  fs.mkdirSync(path.dirname(SAIDA), { recursive: true })
  await page.screenshot({ path: SAIDA })
  const dim = await page.evaluate(() => ({ w: window.innerWidth, h: window.innerHeight }))
  exigir(dim.w === LARGURA && dim.h === ALTURA, `viewport ${dim.w}x${dim.h} != ${LARGURA}x${ALTURA}`)

  await browser.close()

  console.log(JSON.stringify({
    captura: SAIDA,
    cartas: medido.cartas,
    assentos: medido.assentos,
    abas: medido.abas,
    celulas: Object.keys(medido.celulas).length,
  }, null, 2))

  if (falhas.length > 0) {
    console.error(`\nVALIDADE: VIOLADA (${falhas.length})`)
    for (const f of falhas) console.error(`  - ${f}`)
    process.exit(1)
  }
  console.log('\nVALIDADE: OK')
})().catch((e) => {
  console.error('medicao falhou:', e)
  process.exit(1)
})
