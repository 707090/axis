import { defineConfig } from '@hey-api/openapi-ts'

export default defineConfig({
  input: './.openapi.lobby.bundled.yaml',
  output: 'src/lobby/api/generated',
  plugins: ['@hey-api/typescript', '@hey-api/client-fetch', '@hey-api/sdk'],
})
