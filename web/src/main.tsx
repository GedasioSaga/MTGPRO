import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
// Símbolos oficiais de mana (Mana font) e de coleção (Keyrune), os dois de
// Andrew Gioia. Antes do `index.css` para que as regras do app, que vêm
// depois, possam ajustar as do pacote. O `@font-face` deles é cortado no
// build (`vite.config.ts`) e redeclarado só com woff2 em `card.css`.
import 'mana-font/css/mana.min.css'
import 'keyrune/css/keyrune.min.css'
import './index.css'
import App from './App.tsx'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
