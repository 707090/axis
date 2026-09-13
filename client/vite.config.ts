import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// https://vite.dev/config/
export default defineConfig(({ mode }) => ({
  // Production (and `vite preview`) assets live under `/play/` so the lobby SPA can own `/assets`.
  // Dev keeps `/` so `npm run dev` still serves at http://127.0.0.1:5173/.
  base: mode === 'production' ? '/play/' : '/',
  plugins: [react()],
  server: {
    host: '127.0.0.1',
    port: 5173,
    proxy: {
      '/games': {
        target: 'http://127.0.0.1:3000',
        ws: true,
      },
      '/debug': 'http://127.0.0.1:3000',
    },
  },
}))
