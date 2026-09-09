import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App.tsx'
import { ensureGeometry } from './board/catalog'
import { ensureEngine } from './engine'

const rootEl = document.getElementById('root')!

rootEl.replaceChildren()
const status = document.createElement('p')
status.className = 'boot-status'
status.textContent = 'Loading…'
rootEl.append(status)

void Promise.all([ensureEngine(), ensureGeometry()])
  .then(() => {
    createRoot(rootEl).render(
      <StrictMode>
        <App />
      </StrictMode>,
    )
  })
  .catch((err: unknown) => {
    status.className = 'boot-status boot-error'
    status.textContent = err instanceof Error ? err.message : String(err)
  })
