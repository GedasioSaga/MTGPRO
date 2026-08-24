// Mede contraste WCAG em PIXEL PINTADO, não em token declarado.
//
// Existe porque `getComputedStyle` sozinho mente sobre este projeto: as
// superfícies são `background-image` com gradiente, textura e `background-blend-mode`,
// e `backgroundColor` devolve a cor de baixo da pilha — não a que o olho vê.
// Aqui o navegador tira a própria foto, redesenha num canvas e conta o pixel.
//
//   node contraste.mjs <url> <seletor> [passo...]
//
// Passos iguais aos de shot.mjs: JS avaliado em ordem, `false` aborta.
// Para cada elemento do seletor devolve razão WCAG entre a cor de texto
// computada e o fundo MEDIDO (a moda do histograma da caixa do elemento —
// texto é minoria dos pixels, então a moda é o fundo).

import { spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const CHROME = 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe'
const PORT = 9334
const LARGURA = 1920
const ALTURA = 1080

const [url, seletor, ...passos] = process.argv.slice(2)
if (!url || !seletor) {
  console.error('uso: node contraste.mjs <url> <seletor> [passo...]')
  process.exit(2)
}

const perfil = mkdtempSync(join(tmpdir(), 'mtgpro-contraste-'))
const chrome = spawn(CHROME, [
  '--headless=new',
  '--disable-gpu',
  '--hide-scrollbars',
  '--no-first-run',
  '--no-default-browser-check',
  `--user-data-dir=${perfil}`,
  `--remote-debugging-port=${PORT}`,
  `--window-size=${LARGURA},${ALTURA}`,
  'about:blank',
], { stdio: 'ignore' })

const dorme = (ms) => new Promise((r) => setTimeout(r, ms))

async function alvo() {
  for (let i = 0; i < 40; i++) {
    try {
      const res = await fetch(`http://127.0.0.1:${PORT}/json/list`)
      const pagina = (await res.json()).find((t) => t.type === 'page' && t.webSocketDebuggerUrl)
      if (pagina) return pagina.webSocketDebuggerUrl
    } catch {
      // porta ainda fechada
    }
    await dorme(250)
  }
  throw new Error('Chrome nao abriu a porta de depuracao')
}

let proximoId = 0
function conectar(wsUrl) {
  const ws = new WebSocket(wsUrl)
  const pendentes = new Map()
  ws.addEventListener('message', (ev) => {
    const msg = JSON.parse(ev.data)
    const p = pendentes.get(msg.id)
    if (!p) return
    pendentes.delete(msg.id)
    msg.error ? p.reject(new Error(msg.error.message)) : p.resolve(msg.result)
  })
  const pronto = new Promise((r) => ws.addEventListener('open', r, { once: true }))
  const envia = (method, params = {}) =>
    new Promise((resolve, reject) => {
      const id = ++proximoId
      pendentes.set(id, { resolve, reject })
      ws.send(JSON.stringify({ id, method, params }))
    })
  return { pronto, envia, fecha: () => ws.close() }
}

/** Roda na PÁGINA: decodifica a foto da própria tela e conta pixel. */
const MEDIDOR = (dataUri, seletorAlvo) => new Promise((resolve, reject) => {
  const img = new Image()
  img.onerror = () => reject(new Error('screenshot nao decodificou'))
  img.onload = () => {
    const cv = document.createElement('canvas')
    cv.width = img.width
    cv.height = img.height
    const cx = cv.getContext('2d', { willReadFrequently: true })
    cx.drawImage(img, 0, 0)

    const canal = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
    const lum = ([r, g, b]) =>
      0.2126 * canal(r / 255) + 0.7152 * canal(g / 255) + 0.0722 * canal(b / 255)
    const razao = (a, b) => {
      const [hi, lo] = lum(a) > lum(b) ? [lum(a), lum(b)] : [lum(b), lum(a)]
      return (hi + 0.05) / (lo + 0.05)
    }
    const corDe = (txt) => txt.match(/[\d.]+/g).slice(0, 3).map(Number)

    const saida = []
    for (const el of document.querySelectorAll(seletorAlvo)) {
      const r = el.getBoundingClientRect()
      if (r.width < 4 || r.height < 4 || r.bottom < 0 || r.top > innerHeight) continue

      const frente = corDe(getComputedStyle(el).color)
      // Histograma da caixa, MENOS o glifo e sua franja de antisserrilhado.
      //
      // A moda crua não serve: sobre gradiente ou textura o fundo se espalha em
      // dezenas de valores próximos enquanto o miolo do glifo é um valor só, e
      // aí a moda vira a cor do TEXTO e a razão sai 1,00. Descartar tudo a menos
      // de RAIO da cor de frente devolve a moda ao fundo — a franja mora na reta
      // entre as duas cores, então cortá-la pela ponta de cima é o corte certo.
      const RAIO = 60
      const dados = cx.getImageData(
        Math.round(r.left), Math.round(r.top),
        Math.round(r.width), Math.round(r.height),
      ).data
      const total = dados.length / 4
      const conta = new Map()
      for (let i = 0; i < dados.length; i += 4) {
        const d = (dados[i] - frente[0]) ** 2
          + (dados[i + 1] - frente[1]) ** 2
          + (dados[i + 2] - frente[2]) ** 2
        if (d < RAIO * RAIO) continue
        const k = (dados[i] << 16) | (dados[i + 1] << 8) | dados[i + 2]
        conta.set(k, (conta.get(k) ?? 0) + 1)
      }
      if (conta.size === 0) continue
      const desdobra = (k) => [(k >> 16) & 255, (k >> 8) & 255, k & 255]
      let moda = 0
      let maior = 0
      // Pior fundo = o de menor contraste entre os que ocupam área de verdade.
      // Um pixel solto não decide legibilidade; 1% da caixa decide.
      let pior = null
      let piorRazao = Infinity
      for (const [k, n] of conta) {
        if (n > maior) { maior = n; moda = k }
        if (n < total * 0.01) continue
        const rz = razao(frente, desdobra(k))
        if (rz < piorRazao) { piorRazao = rz; pior = k }
      }
      const fundo = desdobra(moda)

      const hex = (c) => '#' + c.map((v) => v.toString(16).padStart(2, '0')).join('')
      const px = parseFloat(getComputedStyle(el).fontSize)
      const peso = Number(getComputedStyle(el).fontWeight) || 400
      // WCAG "texto grande": >=24px, ou >=18.66px em negrito.
      const grande = px >= 24 || (px >= 18.66 && peso >= 700)
      saida.push({
        texto: (el.textContent ?? '').trim().slice(0, 46),
        px,
        alvo: grande ? 3 : 4.5,
        frente: hex(frente),
        fundo: hex(fundo),
        razao: +razao(frente, fundo).toFixed(2),
        piorFundo: pior === null ? null : hex(desdobra(pior)),
        piorRazao: pior === null ? null : +piorRazao.toFixed(2),
      })
    }
    resolve(saida)
  }
  img.src = dataUri
})

try {
  const { pronto, envia, fecha } = conectar(await alvo())
  await pronto
  await envia('Emulation.setDeviceMetricsOverride', {
    width: LARGURA, height: ALTURA, deviceScaleFactor: 1, mobile: false,
  })
  // Mede o mesmo produto que `shot.mjs` fotografa: este Chrome headless
  // responde `prefers-reduced-motion: reduce` por conta própria, e medir num
  // estado que o usuário não vê valeria pouco.
  await envia('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
  })
  await envia('Page.enable')
  await envia('Page.navigate', { url })
  for (let i = 0; i < 60; i++) {
    const r = await envia('Runtime.evaluate', {
      expression: 'document.readyState === "complete" && document.body.innerText.trim().length > 0',
      returnByValue: true,
    })
    if (r.result?.value === true) break
    await dorme(500)
  }
  await dorme(1200)

  for (const [i, passo] of passos.entries()) {
    const r = await envia('Runtime.evaluate', {
      expression: passo, awaitPromise: true, returnByValue: true,
    })
    if (r.exceptionDetails) throw new Error(`passo ${i + 1} lancou: ${r.exceptionDetails.text}`)
    if (r.result?.value === false) throw new Error(`passo ${i + 1} devolveu false: ${passo}`)
    console.error(`passo ${i + 1} ok -> ${JSON.stringify(r.result?.value)}`)
    await dorme(1400)
  }

  const { data } = await envia('Page.captureScreenshot', { format: 'png' })
  const r = await envia('Runtime.evaluate', {
    expression: `(${MEDIDOR.toString()})("data:image/png;base64,${data}", ${JSON.stringify(seletor)})`,
    awaitPromise: true,
    returnByValue: true,
  })
  if (r.exceptionDetails) throw new Error(`medidor lancou: ${r.exceptionDetails.text}`)
  console.log(JSON.stringify(r.result.value, null, 1))
  fecha()
} finally {
  chrome.kill()
  try { rmSync(perfil, { recursive: true, force: true }) } catch { /* perfil temporário */ }
}
