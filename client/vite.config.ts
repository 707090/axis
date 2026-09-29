import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// https://vite.dev/config/
export default defineConfig({
  base: '/',
  plugins: [react()],
  resolve: {
    // The GameConfig file is a symlink into config/. Following it would leave the Vite root.
    preserveSymlinks: true,
  },
  server: {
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
      '/configs': 'http://127.0.0.1:3000',
    },
  },
})
