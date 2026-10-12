import { fileURLToPath, URL } from 'node:url'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'
import type { Plugin } from 'vite'

/** O CSS dos dois pacotes de símbolos (Mana font e Keyrune, de Andrew Gioia). */
const CSS_DE_SIMBOLOS = /[\\/]node_modules[\\/](mana-font|keyrune)[\\/]css[\\/][^\\/]+\.css$/

/**
 * Tira o `@font-face` do CSS da Mana font e do Keyrune antes de o Vite ler
 * os `url()` dele.
 *
 * Os pacotes declaram cada fonte em eot, woff, ttf e svg (o Keyrune também em
 * woff2). O app declara as suas, só com woff2 e `font-display: block`, em
 * `components/card/card.css`. Sem este corte o build copiava para `dist` os
 * outros formatos, que o navegador nunca pede: 3,8 MB só da Mana font, mais a
 * MPlantin que nenhuma regra usa, e 2 MB do Keyrune.
 */
function semFontFaceDosPacotesDeSimbolos(): Plugin {
  return {
    name: 'mtgpro:sem-font-face-dos-pacotes-de-simbolos',
    enforce: 'pre',
    transform(codigo, id) {
      const [caminho] = id.split('?')
      if (!CSS_DE_SIMBOLOS.test(caminho)) return null
      return { code: codigo.replace(/@font-face\s*\{[^}]*\}/g, ''), map: null }
    },
  }
}

/**
 * Porta padrao do `mtg-server`; sobrescreva com MTG_SERVER ao rodar em outra.
 *
 * Estava em 8080 e o servidor sempre escutou em 8787, entao este proxy nunca
 * funcionou — nao doeu porque `net/api.ts` chamava a URL absoluta e ignorava
 * ele. Agora o cliente usa caminho relativo, e o proxy passou a ser o caminho
 * real em desenvolvimento.
 */
const engineOrigin = process.env.MTG_SERVER ?? 'http://127.0.0.1:8787'

export default defineConfig({
  plugins: [semFontFaceDosPacotesDeSimbolos(), react(), tailwindcss()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  server: {
    // Porta fixa e sem fuga: os baralhos do Editor e o histórico moram no
    // `localStorage`, que é POR ORIGEM. Com a 5173 ocupada o Vite subia na
    // 5174 calado, e todo baralho salvo "sumia" do editor e do lobby.
    port: 5173,
    strictPort: true,
    proxy: {
      '/api': { target: engineOrigin, changeOrigin: true },
      '/ws': { target: engineOrigin, changeOrigin: true, ws: true },
    },
  },
  build: {
    target: 'es2022',
  },
})
