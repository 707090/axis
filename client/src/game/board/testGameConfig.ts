import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { RulesetFile } from '../api/types'
import { GameConfig, type CatalogStringsFile } from './gameConfig'

const configDir = join(dirname(fileURLToPath(import.meta.url)), '../../../../engine/config')
const aa1942Path = join(configDir, 'aa_1942.json')
const aa1942StringsPath = join(configDir, 'strings/aa_1942.en.json')

/** Offline GameConfig for Node/tsx unit tests (no fetch). */
export function loadTestGameConfig(): GameConfig {
  const ruleset = JSON.parse(readFileSync(aa1942Path, 'utf8')) as RulesetFile
  const strings = JSON.parse(readFileSync(aa1942StringsPath, 'utf8')) as CatalogStringsFile
  return GameConfig.fromJson(ruleset, strings)
}
