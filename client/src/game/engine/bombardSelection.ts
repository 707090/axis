import type { UnitStack } from '../api/types'

/** One invading sea zone for the shore-bombardment firer picker. */
export type BombardSeaOption = {
  sea: number
  unload_cap: number
  min_arrived: number
  eligible: UnitStack[]
}

/** WASM `bombard_selection` JSON (empty `seas` outside CombatSelectBombardment). */
export type BombardSelectionQuery = {
  land: number
  seas: BombardSeaOption[]
}
