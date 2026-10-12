import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
// Símbolos oficiais de mana (Mana font, Andrew Gioia). Antes do `index.css`
// para que as regras do app, que vêm depois, possam ajustar as do pacote.
import 'mana-font/css/mana.min.css'
import './index.css'
import App from './App.tsx'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
