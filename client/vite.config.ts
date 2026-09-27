import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..')

// https://vite.dev/config/
export default defineConfig({
  base: '/',
  plugins: [react()],
  server: {
    fs: {
      // Ruleset JSON is imported from engine/config, outside the client root.
      allow: [repoRoot],
    },
    host: 'localhost',
    port: 5173,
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
    },
  },
})
