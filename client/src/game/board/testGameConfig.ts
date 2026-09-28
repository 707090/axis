import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { CatalogStrings, GameConfig as GameConfigDocument } from '../api/types'
import { GameConfig } from './gameConfig'

const configDir = join(dirname(fileURLToPath(import.meta.url)), '../../../../engine/config')
const basePath = join(configDir, 'components/1942/base.json')
const geometryPath = join(configDir, 'components/1942/geometry.json')
const aa1942StringsPath = join(configDir, 'strings/aa_1942.en.json')

/** Offline GameConfig for Node/tsx unit tests (no fetch). */
export function loadTestGameConfig(): GameConfig {
  const base = JSON.parse(readFileSync(basePath, 'utf8')) as GameConfigDocument
  const geometryComponent = JSON.parse(readFileSync(geometryPath, 'utf8')) as { geometry?: GameConfigDocument['geometry'] }
  const document: GameConfigDocument = {
    ...base,
    geometry: geometryComponent.geometry,
  }
  const strings = JSON.parse(readFileSync(aa1942StringsPath, 'utf8')) as CatalogStrings
  return GameConfig.fromJson(document, strings)
}
