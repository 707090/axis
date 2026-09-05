/** Thin TS wrapper around axis-engine WASM queries. React should import from here, not `./pkg`. */

import type {
  CasualtySelection,
  GameState,
  MobilizationSite,
  PendingBattle,
  PowerId,
  TerritoryId,
} from '../api/types'
import rulesetJson from '../data/aa_1942.json'

type WasmQueriesCtor = new (rulesetJson: string) => {
  pending_battles(stateJson: string): string
  resolvable_battles(stateJson: string): string
  mobilization_sites(stateJson: string): string
  is_territory_hostile(stateJson: string, territory: number, power: number): boolean
  is_territory_friendly(stateJson: string, territory: number, power: number): boolean
  is_territory_attackable(stateJson: string, territory: number, power: number): boolean
  casualty_selection(stateJson: string): string
}

type WasmModule = {
  default: (input?: RequestInfo | URL | Response | BufferSource | WebAssembly.Module) => Promise<unknown>
  WasmQueries: WasmQueriesCtor
}

let initPromise: Promise<void> | null = null
let queries: InstanceType<WasmQueriesCtor> | null = null

/**
 * Load the wasm module and construct `WasmQueries` with the client ruleset.
 * Safe to call multiple times; initializes once.
 * The app root awaits this before mounting React.
 */
export function ensureEngine(): Promise<void> {
  if (!initPromise) {
    initPromise = (async () => {
      const mod = (await import('./pkg/axis_engine.js')) as WasmModule
      await mod.default()
      queries = new mod.WasmQueries(JSON.stringify(rulesetJson))
    })().catch((err) => {
      initPromise = null
      throw err
    })
  }
  return initPromise
}

function requireQueries(): InstanceType<WasmQueriesCtor> {
  if (!queries) {
    throw new Error('WASM engine not initialized; await ensureEngine() first')
  }
  return queries
}

/**
 * Engine-derived pending battles for the given wire `GameState`.
 * Requires a prior successful [`ensureEngine`].
 */
export function pendingBattles(state: GameState): PendingBattle[] {
  return JSON.parse(requireQueries().pending_battles(JSON.stringify(state))) as PendingBattle[]
}

/**
 * Engine-derived battles that may be resolved now (battle-order filtered).
 * Requires a prior successful [`ensureEngine`].
 */
export function resolvableBattles(state: GameState): PendingBattle[] {
  return JSON.parse(requireQueries().resolvable_battles(JSON.stringify(state))) as PendingBattle[]
}

/**
 * Engine-derived mobilization sites for the given wire `GameState`.
 * Requires a prior successful [`ensureEngine`].
 */
export function mobilizationSites(state: GameState): MobilizationSite[] {
  return JSON.parse(requireQueries().mobilization_sites(JSON.stringify(state))) as MobilizationSite[]
}

/** Engine `GameState::is_territory_hostile` for the given wire state. */
export function isTerritoryHostile(
  state: GameState,
  territory: TerritoryId,
  power: PowerId,
): boolean {
  return requireQueries().is_territory_hostile(JSON.stringify(state), territory, power)
}

/** Engine `GameState::is_territory_friendly` for the given wire state. */
export function isTerritoryFriendly(
  state: GameState,
  territory: TerritoryId,
  power: PowerId,
): boolean {
  return requireQueries().is_territory_friendly(JSON.stringify(state), territory, power)
}

/** Engine `GameState::is_territory_attackable` for the given wire state. */
export function isTerritoryAttackable(
  state: GameState,
  territory: TerritoryId,
  power: PowerId,
): boolean {
  return requireQueries().is_territory_attackable(JSON.stringify(state), territory, power)
}

/**
 * Engine-derived required casualty assignment and eligible stacks.
 * Requires a prior successful [`ensureEngine`].
 */
export function casualtySelection(state: GameState): CasualtySelection {
  return JSON.parse(requireQueries().casualty_selection(JSON.stringify(state))) as CasualtySelection
}
