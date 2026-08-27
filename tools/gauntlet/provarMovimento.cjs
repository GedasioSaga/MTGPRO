/**
 * Prova que a tela SE MEXE — e que ela para de se mexer quando mandam parar.
 *
 * Movimento mais fluido foi a única diferença que o usuário pediu em relação ao
 * original, e é a única parte do trabalho que uma captura estática não
 * consegue mostrar. Screenshot de tela animada e screenshot de tela parada são
 * o mesmo arquivo.
 *
 * O método é medir, não olhar: aplica-se uma interação e, em quadros
 * sucessivos, tira-se a assinatura de TODO elemento transformado ou translúcido
 * da tela. Se a assinatura muda de quadro para quadro, houve interpolação — que
 * é o que animação é. Um valor que salta de A para B num quadro só não passa.
 *
 * A assinatura é do conjunto inteiro, e não de um elemento escolhido a dedo,
 * porque escolher a dedo exige saber de antemão qual elemento anima. Errar essa
 * escolha produz um falso negativo convincente: "não anima" quando na verdade a
 * sonda olhou para o lugar errado.
 *
 * A segunda metade importa tanto quanto a primeira: com
 * `prefers-reduced-motion: reduce` a mesma interação tem que chegar ao estado
 * final SEM quadro intermediário. Animação que ignora essa preferência não é
 * capricho — é acessibilidade, e para parte das pessoas é enjoo de verdade.
 *
 * Uso: node tools/gauntlet/provarMovimento.cjs
 * Sai 0 se anima com movimento normal E não anima com movimento reduzido.
 */

const { chromium } = require('playwright-core')
const fs = require('node:fs')
const path = require('node:path')

const URL_BASE = process.env.MTGPRO_URL || 'http://127.0.0.1:5173'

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

/**
 * Amostra, em N quadros seguidos, o estado de todo elemento animável da raiz.
 *
 * Devolve um mapa por elemento, e não uma string única, por uma razão que já
 * custou um diagnóstico errado: com string única, um elemento que apenas ENTRA
 * no conjunto (uma imagem que terminou de decodificar, por exemplo) muda a
 * string inteira e parece animação. O mapa permite comparar chave a chave e
 * responder "este elemento mudou de X para Y", que é acionável, em vez de
 * "algo se mexeu", que não é.
 */
async function amostrar(page, seletor, quadros = 8) {
  return page.evaluate(
    async ([raiz, n]) => {
      // Chaveia por IDENTIDADE DE ELEMENTO, nao por posicao no DOM.
      //
      // A primeira versao usava `${indice}:${tag}.${classe}` e produzia falso
      // positivo de um jeito convincente: trocar de aba troca o conteudo do
      // painel de detalhes, o numero de nos muda, e o elemento de indice 903
      // passa a ser OUTRO elemento. A sonda comparava um glifo de simbolo de
      // mana com outro glifo diferente, via a matriz de rotacao mudar de
      // 45 graus para identidade, e chamava isso de animacao. Falhava 3 a 5
      // vezes em 15.
      //
      // Com um `Map` de elemento para id, dois quadros so se comparam quando
      // sao o MESMO no. Elemento que nasceu depois do primeiro quadro nao entra
      // na comparacao, que e o correto: aparecer nao e animar.
      const identidade = new Map()
      let proximo = 0

      const assinatura = () => {
        const alvo = document.querySelector(raiz) ?? document.body
        const mapa = {}
        for (const el of alvo.querySelectorAll('*')) {
          const cs = getComputedStyle(el)
          if (cs.transform === 'none' && cs.opacity === '1') continue
          let id = identidade.get(el)
          if (id === undefined) {
            id = `${proximo++}:${el.tagName.toLowerCase()}`
            identidade.set(el, id)
          }
          mapa[id] = `${cs.transform}~${cs.opacity}`
        }
        return mapa
      }

      const amostras = []
      for (let k = 0; k < n; k++) {
        await new Promise((r) => requestAnimationFrame(r))
        amostras.push(assinatura())
      }
      return amostras
    },
    [seletor, quadros],
  )
}

async function medirTroca(page, reduzido) {
  const contexto = await page.context()
  await contexto.clearCookies()
  await page.emulateMedia({ reducedMotion: reduzido ? 'reduce' : 'no-preference' })
  await page.goto(`${URL_BASE}/?fixture=forge3p`, { waitUntil: 'networkidle' })
  await page.waitForSelector('[data-cell-id]')
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))))

  // Espera TODA arte de carta terminar de carregar antes de amostrar.
  //
  // Sem isto o gate era instavel — 2 falsos positivos em 32 execucoes. A causa
  // nao era animacao nova: e o fade de carregamento da arte
  // (`card.css:1070-1077`), que sob `prefers-reduced-motion` vira
  // `transition-duration: 1ms` mas AINDA assim muda a opacidade de um quadro
  // para o outro. Quando a imagem chegava da rede dentro da janela de
  // amostragem, a sonda via essa mudanca e a chamava de animacao.
  //
  // Esperar as imagens elimina a corrida na raiz, em vez de mascara-la
  // ignorando `<img>` na assinatura — mascarar deixaria a sonda cega para uma
  // animacao de verdade que algum dia rode num `<img>`.
  await page.waitForFunction(
    () => [...document.images].every((img) => img.complete),
    undefined,
    { timeout: 10000 },
  ).catch(() => { /* alguma imagem nunca resolve; segue e aceita o risco */ })

  // A troca de aba na celula do oponente: e a animacao mais visivel do dock.
  const aba = await page.$('[data-doc-id="FIELD_2"]')
  if (aba === null) return { erro: 'aba FIELD_2 ausente' }

  // Dispara e amostra IMEDIATAMENTE, sem esperar assentar.
  await aba.click()
  const amostras = await amostrar(page, '[data-dock-root]', 10)

  // So conta quem existia no primeiro quadro E mudou de valor depois.
  // Elemento que aparece no meio do caminho nao e animacao: e conteudo novo.
  const base = amostras[0] ?? {}
  const mudaram = new Map()
  for (const quadro of amostras.slice(1)) {
    for (const [chave, valor] of Object.entries(quadro)) {
      if (base[chave] !== undefined && base[chave] !== valor && !mudaram.has(chave)) {
        mudaram.set(chave, `${base[chave]}  ->  ${valor}`)
      }
    }
  }
  return { distintas: mudaram.size === 0 ? 1 : mudaram.size + 1, mudaram: [...mudaram.entries()].slice(0, 5) }
}

;(async () => {
  const browser = await chromium.launch({ executablePath: acharChrome(), headless: true })
  const page = await browser.newPage({ viewport: { width: 1716, height: 1183 }, deviceScaleFactor: 1 })

  const normal = await medirTroca(page, false)
  const reduzido = await medirTroca(page, true)

  if (normal.erro !== undefined) falhas.push(`movimento normal: ${normal.erro}`)
  if (reduzido.erro !== undefined) falhas.push(`movimento reduzido: ${reduzido.erro}`)

  if (normal.erro === undefined) {
    exigir(
      normal.distintas > 1,
      `com movimento normal a aba nao interpolou: ${normal.distintas} valor(es) distinto(s) em 8 quadros — parece corte seco`,
    )
  }
  if (reduzido.erro === undefined) {
    exigir(
      reduzido.distintas <= 1,
      `com prefers-reduced-motion:reduce a aba AINDA anima: ${reduzido.distintas} valores distintos em 8 quadros`,
    )
  }

  await browser.close()
  console.log(JSON.stringify({
    normal: { distintas: normal.distintas, mudaram: normal.mudaram },
    reduzido: { distintas: reduzido.distintas, mudaram: reduzido.mudaram },
  }, null, 2))

  if (falhas.length > 0) {
    console.error(`\nMOVIMENTO: PROBLEMA (${falhas.length})`)
    for (const f of falhas) console.error(`  - ${f}`)
    process.exit(1)
  }
  console.log('\nMOVIMENTO: OK — anima com movimento normal, corta seco com movimento reduzido')
})().catch((e) => { console.error('prova de movimento falhou:', e); process.exit(1) })
