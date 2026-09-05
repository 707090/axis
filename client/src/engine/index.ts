/** Thin TS wrapper around axis-engine WASM queries. React should import from here, not `./pkg`. */

import type { GameState, PendingBattle } from '../api/types'
import rulesetJson from '../data/aa_1942.json'

type WasmQueriesCtor = new (rulesetJson: string) => {
  pending_battles(stateJson: string): string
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

/**
 * Engine-derived pending battles for the given wire `GameState`.
 * Requires a prior successful [`ensureEngine`].
 */
export function pendingBattles(state: GameState): PendingBattle[] {
  if (!queries) {
    throw new Error('WASM engine not initialized; await ensureEngine() first')
  }
  return JSON.parse(queries.pending_battles(JSON.stringify(state))) as PendingBattle[]
}
