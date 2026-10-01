/** Thin TS wrapper around axis-engine WASM queries. React should import from here, not `./pkg`. */

import type {
  BattleSide,
  CasualtySelection,
  GameConfig,
  GameState,
  LayeredUnitStacks,
  MobilizationSite,
  PendingBattle,
  PhaseAction,
  PowerId,
  TerritoryId,
  UnitAbilityTag,
  UnitMove,
  UnitStack,
} from '../api/types'
import type { CombatRollPreview } from './combatRollPreview'
import type { BombardSelectionQuery } from './bombardSelection'

/** Asset URL without a static `.wasm` import — Node/tsx unit tests import this module without loading WASM. */
const wasmUrl = new URL('./pkg/axis_engine_bg.wasm', import.meta.url).href

export type { CombatDiceSlot, CombatRollGroup, CombatRollPreview, CombatRollSegment } from './combatRollPreview'
export type { BombardSeaOption, BombardSelectionQuery } from './bombardSelection'

export type MovePhase = 'CombatMove' | 'NoncombatMove' | 'StrandedAircraftLanding'

type WasmQueriesCtor = new (gameConfigJson: string) => {
  pending_battles(stateJson: string): string
  resolvable_battles(stateJson: string): string
  mobilization_sites(stateJson: string): string
  is_territory_hostile(stateJson: string, territory: number, power: number): boolean
  is_territory_friendly(stateJson: string, territory: number, power: number): boolean
  is_territory_attackable(stateJson: string, territory: number, power: number): boolean
  casualty_selection(stateJson: string): string
  legal_retreat_destinations(stateJson: string): string
  submerge_selection(stateJson: string): string
  bombard_selection(stateJson: string): string
  acting_power(stateJson: string): number
  format_next_phase_error(errorJson: string, locale: string): string
  action_signing_message(gameId: string, historyLen: bigint, actionJson: string): Uint8Array
  legal_travel_destinations(
    stateJson: string,
    origin: number,
    stackJson: string,
    phaseJson: string,
    otherMovesJson: string,
  ): string
  shortest_travel_path(
    stateJson: string,
    origin: number,
    destination: number,
    stackJson: string,
    phaseJson: string,
    otherMovesJson: string,
  ): string
  legal_strategic_bombing_destinations(
    stateJson: string,
    origin: number,
    stackJson: string,
    otherMovesJson: string,
  ): string
  legal_load_destinations(
    stateJson: string,
    at: number,
    stackJson: string,
    phaseJson: string,
  ): string
  legal_unload_destinations(
    stateJson: string,
    at: number,
    stackJson: string,
    phaseJson: string,
  ): string
  legal_load_cargo(
    stateJson: string,
    at: number,
    land: number,
    stackJson: string,
    phaseJson: string,
  ): string
  carrier_can_accept_cargoes(carrierJson: string, additionsJson: string): boolean
  combat_dice(seedHex: string, count: number): Uint8Array
  combat_roll_preview(stateJson: string): string
  ability_is_active(stateJson: string, stackJson: string, abilityJson: string): boolean
  enemy_has_ability(stateJson: string, holderSideJson: string, abilityJson: string): boolean
}

type WasmModule = {
  default: (input?: RequestInfo | URL | Response | BufferSource | WebAssembly.Module) => Promise<unknown>
  WasmQueries: WasmQueriesCtor
}

/** Per-game WASM query handle bound to one composed GameConfig document. */
export type EngineQueries = InstanceType<WasmQueriesCtor>

let initPromise: Promise<void> | null = null
let WasmQueries: WasmQueriesCtor | null = null

/**
 * Load the wasm module bytes once. Does not construct {@link EngineQueries}.
 * Safe to call multiple times; initializes once.
 * The app root awaits this before mounting React.
 */
export function ensureEngine(): Promise<void> {
  if (!initPromise) {
    initPromise = (async () => {
      const mod = (await import('./pkg/axis_engine.js')) as WasmModule
      // Instantiate from bytes so Fly/CDN Content-Encoding (zstd) cannot hang
      // WebAssembly.instantiateStreaming with a 200 application/wasm response.
      const wasmResponse = await fetch(wasmUrl)
      if (!wasmResponse.ok) {
        throw new Error(`Failed to load engine wasm: ${wasmResponse.status} ${wasmResponse.statusText}`)
      }
      await mod.default(await wasmResponse.arrayBuffer())
      WasmQueries = mod.WasmQueries
    })().catch((err) => {
      initPromise = null
      throw err
    })
  }
  return initPromise
}

/**
 * Construct a per-game query handle from a composed GameConfig document
 * (`GET /games/{id}/config` or the static 1942 base for the editor).
 * Requires a prior successful [`ensureEngine`].
 */
export function createEngineQueries(document: GameConfig): EngineQueries {
  if (!WasmQueries) {
    throw new Error('WASM engine not initialized; await ensureEngine() first')
  }
  return new WasmQueries(JSON.stringify(document))
}

/**
 * Engine-derived pending battles for the given wire `GameState`.
 */
export function pendingBattles(queries: EngineQueries, state: GameState): PendingBattle[] {
  return JSON.parse(queries.pending_battles(JSON.stringify(state))) as PendingBattle[]
}

/**
 * Engine-derived battles that may be resolved now (battle-order filtered).
 */
export function resolvableBattles(queries: EngineQueries, state: GameState): PendingBattle[] {
  return JSON.parse(queries.resolvable_battles(JSON.stringify(state))) as PendingBattle[]
}

/**
 * Engine-derived mobilization sites for the given wire `GameState`.
 */
export function mobilizationSites(queries: EngineQueries, state: GameState): MobilizationSite[] {
  return JSON.parse(queries.mobilization_sites(JSON.stringify(state))) as MobilizationSite[]
}

/**
 * Engine-derived required casualty assignment and eligible stacks.
 */
export function casualtySelection(queries: EngineQueries, state: GameState): CasualtySelection {
  return JSON.parse(queries.casualty_selection(JSON.stringify(state))) as CasualtySelection
}

/**
 * Sentinel for air-only in-place retreat (engine JSON `null`; maps to wire `territory: null`).
 */
export const RETREAT_IN_PLACE = 'in-place' as const

/**
 * Legal retreat options for the attacker combat decision.
 * Maps engine `null` → {@link RETREAT_IN_PLACE}.
 */
export function legalRetreatDestinations(
  queries: EngineQueries,
  state: GameState,
): Array<TerritoryId | typeof RETREAT_IN_PLACE> {
  const raw = JSON.parse(
    queries.legal_retreat_destinations(JSON.stringify(state)),
  ) as Array<TerritoryId | null>
  return raw.map((id) => (id === null ? RETREAT_IN_PLACE : id))
}

/**
 * Eligible submersible stacks for the current submerge phase.
 */
export function submergeSelection(queries: EngineQueries, state: GameState): LayeredUnitStacks {
  return JSON.parse(queries.submerge_selection(JSON.stringify(state))) as LayeredUnitStacks
}

/**
 * Per-sea shore-bombardment firers, unload caps, and min-arrived.
 * Empty `seas` outside CombatSelectBombardment.
 */
export function bombardSelection(queries: EngineQueries, state: GameState): BombardSelectionQuery {
  return JSON.parse(queries.bombard_selection(JSON.stringify(state))) as BombardSelectionQuery
}

/** Engine `GameState::acting_power` for the given wire state. */
export function actingPower(queries: EngineQueries, state: GameState): PowerId {
  return queries.acting_power(JSON.stringify(state)) as PowerId
}

/** Canonical Ed25519 signing message bytes for `playAction`. */
export function actionSigningMessage(
  queries: EngineQueries,
  gameId: string,
  historyLen: number,
  action: PhaseAction,
): Uint8Array {
  return queries.action_signing_message(gameId, BigInt(historyLen), JSON.stringify(action))
}

/**
 * Travel-only legal destinations for `origin` + `stack` in a move phase.
 * `otherMoves` are sibling draft moves used for air landing ACC (default none).
 */
export function legalTravelDestinations(
  queries: EngineQueries,
  state: GameState,
  origin: TerritoryId,
  stack: UnitStack,
  phase: MovePhase,
  otherMoves: readonly UnitMove[] = [],
): TerritoryId[] {
  return JSON.parse(
    queries.legal_travel_destinations(
      JSON.stringify(state),
      origin,
      JSON.stringify(stack),
      JSON.stringify(phase),
      JSON.stringify(otherMoves),
    ),
  ) as TerritoryId[]
}

/**
 * Shortest Travel-only path including `origin`, or `null` if unreachable.
 * Topology-generic (not assault/SBR destination gated). Client Travel hops are `path.slice(1)`.
 */
export function shortestTravelPath(
  queries: EngineQueries,
  state: GameState,
  origin: TerritoryId,
  destination: TerritoryId,
  stack: UnitStack,
  phase: MovePhase,
  otherMoves: readonly UnitMove[] = [],
): TerritoryId[] | null {
  return JSON.parse(
    queries.shortest_travel_path(
      JSON.stringify(state),
      origin,
      destination,
      JSON.stringify(stack),
      JSON.stringify(phase),
      JSON.stringify(otherMoves),
    ),
  ) as TerritoryId[] | null
}

/**
 * Legal strategic bombing destinations for `origin` + bomber stack (Combat Move).
 * Empty for non-bombers. `otherMoves` are sibling SBR draft moves for air landing ACC.
 */
export function legalStrategicBombingDestinations(
  queries: EngineQueries,
  state: GameState,
  origin: TerritoryId,
  stack: UnitStack,
  otherMoves: readonly UnitMove[] = [],
): TerritoryId[] {
  return JSON.parse(
    queries.legal_strategic_bombing_destinations(
      JSON.stringify(state),
      origin,
      JSON.stringify(stack),
      JSON.stringify(otherMoves),
    ),
  ) as TerritoryId[]
}

/** Legal load lands adjacent to `at` for a carrier stack. */
export function legalLoadDestinations(
  queries: EngineQueries,
  state: GameState,
  at: TerritoryId,
  stack: UnitStack,
  phase: MovePhase,
): TerritoryId[] {
  // #region agent log
  const startedAt = performance.now()
  // #endregion
  const result = JSON.parse(
    queries.legal_load_destinations(
      JSON.stringify(state),
      at,
      JSON.stringify(stack),
      JSON.stringify(phase),
    ),
  ) as TerritoryId[]
  // #region agent log
  const ms = performance.now() - startedAt
  if (ms >= 5) {
    fetch('http://127.0.0.1:7242/ingest/4f2e8c1b', {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'X-Debug-Session-Id': 'transport-freeze',
      },
      body: JSON.stringify({
        hypothesisId: 'D',
        location: 'engine/index.ts:legalLoadDestinations',
        message: 'slow WASM legal_load_destinations',
        data: {
          ms: Math.round(ms * 100) / 100,
          at,
          unit: stack.unit,
          result,
          phase,
          stateJsonBytes: JSON.stringify(state).length,
        },
        timestamp: Date.now(),
        sessionId: 'transport-freeze',
      }),
    }).catch(() => {})
    console.log('[FREEZE-DEBUG]', 'D', 'legalLoadDestinations', ms, { at, result })
  }
  // #endregion
  return result
}

/** Legal unload lands adjacent to `at` for a carrier stack. */
export function legalUnloadDestinations(
  queries: EngineQueries,
  state: GameState,
  at: TerritoryId,
  stack: UnitStack,
  phase: MovePhase,
): TerritoryId[] {
  return JSON.parse(
    queries.legal_unload_destinations(
      JSON.stringify(state),
      at,
      JSON.stringify(stack),
      JSON.stringify(phase),
    ),
  ) as TerritoryId[]
}

/** Max loadable stacks from `land` onto carrier at `at` (solo capacity maxima). */
export function legalLoadCargo(
  queries: EngineQueries,
  state: GameState,
  at: TerritoryId,
  land: TerritoryId,
  stack: UnitStack,
  phase: MovePhase,
): UnitStack[] {
  return JSON.parse(
    queries.legal_load_cargo(
      JSON.stringify(state),
      at,
      land,
      JSON.stringify(stack),
      JSON.stringify(phase),
    ),
  ) as UnitStack[]
}

/** Whether `carrier` plus `additions` still match the cargo profile. */
export function carrierCanAcceptCargoes(
  queries: EngineQueries,
  carrier: UnitStack,
  additions: readonly UnitStack[],
): boolean {
  return queries.carrier_can_accept_cargoes(JSON.stringify(carrier), JSON.stringify(additions))
}

/**
 * Expand a published roll-batch seed into `count` d6 faces (presentation only).
 */
export function combatDice(queries: EngineQueries, seedHex: string, count: number): number[] {
  return Array.from(queries.combat_dice(seedHex, count))
}

/**
 * Support-expanded combat roll groups, selected bombard firers, and current-batch dice slots.
 * Empty when there is no active battle.
 */
export function combatRollPreview(queries: EngineQueries, state: GameState): CombatRollPreview {
  return JSON.parse(queries.combat_roll_preview(JSON.stringify(state))) as CombatRollPreview
}

/** Whether `ability` is present and unsuppressed on `stack` in the active battle. */
export function abilityIsActive(
  queries: EngineQueries,
  state: GameState,
  stack: UnitStack,
  ability: UnitAbilityTag,
): boolean {
  return queries.ability_is_active(JSON.stringify(state), JSON.stringify(stack), JSON.stringify(ability))
}

/** Whether the enemy of `holderSide` has `ability` among the active battle's stacks. */
export function enemyHasAbility(
  queries: EngineQueries,
  state: GameState,
  holderSide: BattleSide,
  ability: UnitAbilityTag,
): boolean {
  return queries.enemy_has_ability(
    JSON.stringify(state),
    JSON.stringify(holderSide),
    JSON.stringify(ability),
  )
}
