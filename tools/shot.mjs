// Captura de tela por CDP, sem dependência nenhuma.
//
// Existe porque o MCP do playwright caiu e o Chrome do usuário está fora de
// alcance por decisão dele. Sobe uma instância headless com perfil próprio,
// dirige por Chrome DevTools Protocol usando o WebSocket nativo do Node 22, e
// morre no fim. Nada toca a sessão de navegação real.
//
//   node shot.mjs <url> <saida.png> [largura] [altura] [passo...]
//
// Cada `passo` é um pedaço de JS avaliado na página, em ordem, com espera entre
// eles. Um passo que devolve `false` aborta com erro — é assim que "clique na
// carta" vira uma asserção, não uma esperança.
//
// O Chrome headless desta máquina responde `prefers-reduced-motion: reduce`
// (verificado: `matchMedia` devolve `matches: true`). Sem correção toda captura
// mostrava o produto SEM movimento — `useReducedMotion()` devolvia true, a
// ignição e a paralaxe do menu nunca entravam no quadro, e a evidência
// retratava um aplicativo que o usuário não vê. `setEmulatedMedia` devolve o
// padrão real do navegador do usuário antes de navegar.

import { spawn } from 'node:child_process'
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const CHROME = 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe'
const PORT = 9333
const [url, out, larguraArg, alturaArg, ...passos] = process.argv.slice(2)
if (!url || !out) {
  console.error('uso: node shot.mjs <url> <saida.png> [largura] [altura] [passo...]')
  process.exit(2)
}
const largura = Number(larguraArg ?? 1920)
const altura = Number(alturaArg ?? 1080)

const perfil = mkdtempSync(join(tmpdir(), 'mtgpro-shot-'))
const chrome = spawn(CHROME, [
  '--headless=new',
  '--disable-gpu',
  '--hide-scrollbars',
  '--no-first-run',
  '--no-default-browser-check',
  `--user-data-dir=${perfil}`,
  `--remote-debugging-port=${PORT}`,
  `--window-size=${largura},${altura}`,
  'about:blank',
], { stdio: 'ignore' })

const dorme = (ms) => new Promise((r) => setTimeout(r, ms))

async function alvo() {
  // O Chrome leva um instante para abrir a porta; tentar já é mais rápido que
  // dormir um valor chutado.
  for (let i = 0; i < 40; i++) {
    try {
      const res = await fetch(`http://127.0.0.1:${PORT}/json/list`)
      const alvos = await res.json()
      const pagina = alvos.find((t) => t.type === 'page' && t.webSocketDebuggerUrl)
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

try {
  const { pronto, envia, fecha } = conectar(await alvo())
  await pronto

  await envia('Emulation.setDeviceMetricsOverride', {
    width: largura, height: altura, deviceScaleFactor: 1, mobile: false,
  })
  await envia('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
  })
  await envia('Page.enable')
  await envia('Page.navigate', { url })

  // Espera a aplicação PINTAR, em vez de dormir um número e torcer. Cada
  // captura sobe um perfil novo, então o Vite recompila o grafo de módulos do
  // zero e a primeira carga já passou de 2,5s — o sono fixo antigo devolvia
  // tela preta de vez em quando, e tela preta por pressa é indistinguível de
  // tela preta por defeito. Texto no `body` é o sinal barato de "montou".
  for (let i = 0; i < 60; i++) {
    const r = await envia('Runtime.evaluate', {
      expression: 'document.readyState === "complete" && document.body.innerText.trim().length > 0',
      returnByValue: true,
    })
    if (r.result?.value === true) break
    await dorme(500)
  }
  // Fôlego para a animação de entrada assentar antes do primeiro passo.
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
  writeFileSync(out, Buffer.from(data, 'base64'))
  console.log(`ok ${largura}x${altura} -> ${out}`)
  fecha()
} finally {
  chrome.kill()
  try { rmSync(perfil, { recursive: true, force: true }) } catch { /* perfil temporário */ }
}
