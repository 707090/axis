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

function battlesEqual(a: PendingBattle[], b: PendingBattle[]): boolean {
  if (a.length !== b.length) return false
  return a.every((battle, i) => battle.territory === b[i]?.territory && battle.kind === b[i]?.kind)
}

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
 *
 * In development, golden-compares against `state.pending_battles` while that
 * API field still exists. Requires a prior successful [`ensureEngine`].
 */
export function pendingBattles(state: GameState): PendingBattle[] {
  if (!queries) {
    throw new Error('WASM engine not initialized; await ensureEngine() first')
  }
  const computed = JSON.parse(queries.pending_battles(JSON.stringify(state))) as PendingBattle[]
  if (import.meta.env.DEV && !battlesEqual(computed, state.pending_battles)) {
    console.warn('[axis-engine] pending_battles mismatch vs API field', {
      wasm: computed,
      api: state.pending_battles,
    })
  }
  return computed
}
