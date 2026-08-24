import { fileURLToPath, URL } from 'node:url'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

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
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  server: {
    proxy: {
      '/api': { target: engineOrigin, changeOrigin: true },
      '/ws': { target: engineOrigin, changeOrigin: true, ws: true },
    },
  },
  build: {
    target: 'es2022',
  },
})
