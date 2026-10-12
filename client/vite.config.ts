import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// https://vite.dev/config/
export default defineConfig({
  base: '/',
  plugins: [react()],
  server: {
    host: 'localhost',
    port: 5173,
    // Cloudflare quick tunnels (Cloud Agent phone preview). Vite 8 403s unknown Host headers.
    allowedHosts: ['.trycloudflare.com'],
    proxy: {
      '/games': {
        target: 'http://127.0.0.1:3000',
        ws: true,
      },
      '/lobby': {
        target: 'http://127.0.0.1:3000',
        ws: true,
      },
      '/debug': 'http://127.0.0.1:3000',
      '/configs': 'http://127.0.0.1:3000',
    },
  },
})
