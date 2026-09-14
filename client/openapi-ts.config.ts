import { defineConfig } from '@hey-api/openapi-ts'

export default defineConfig({
  // Bundled by `npm run bundle:api` so hey-api sees inlined components
  // (multi-file `$ref`s plus `components.schemas` confuse 0.73).
  input: './.openapi.bundled.yaml',
  output: 'src/game/api/generated',
  plugins: ['@hey-api/typescript', '@hey-api/client-fetch', '@hey-api/sdk'],
})
