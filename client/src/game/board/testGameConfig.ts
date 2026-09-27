import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { RulesetFile } from '../api/types'
import { GameConfig } from './gameConfig'

const aa1942Path = join(
  dirname(fileURLToPath(import.meta.url)),
  '../../../../engine/config/aa_1942.json',
)

/** Offline GameConfig for Node/tsx unit tests (no fetch). */
export function loadTestGameConfig(): GameConfig {
  const raw = readFileSync(aa1942Path, 'utf8')
  return GameConfig.fromJson(JSON.parse(raw) as RulesetFile)
}
