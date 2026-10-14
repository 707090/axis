/** Thin TS wrapper around axis-engine WASM queries. React should import from here, not `./pkg`. */

import type {
  BattleSide,
  CasualtySelection,
  GameConfig,
  GameState,
  LayeredUnitStacks,
  MobilizationSite,
  MoveAction,
  MovementError,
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

export type MovePhase =
  | { kind: 'CombatMove' }
  | { kind: 'NoncombatMove' }
  | Extract<GameState['phase'], { kind: 'StrandedAircraftLanding' }>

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
  graded_travel_destinations(
    stateJson: string,
    draftCombatMovesJson: string,
    selectedIndex: number,
  ): string
  shortest_travel_path(
    stateJson: string,
    origin: number,
    destination: number,
    stackJson: string,
    otherMovesJson: string,
  ): string
  graded_unload_destinations(
    stateJson: string,
    draftCombatMovesJson: string,
    selectedIndex: number,
  ): string
  graded_load_destinations(
    stateJson: string,
    draftCombatMovesJson: string,
    selectedIndex: number,
  ): string
  grade_unit_move(
    stateJson: string,
    draftCombatMovesJson: string,
    selectedIndex: number,
  ): string
  carrier_can_accept_cargoes(carrierJson: string, additionsJson: string): boolean
  combat_dice(seedHex: string, count: number): Uint8Array
  combat_roll_preview(stateJson: string): string
  ability_is_active(stateJson: string, stackJson: string, abilityJson: string): boolean
  enemy_has_ability(stateJson: string, holderSideJson: string, abilityJson: string): boolean
  /** Real engine handle -- pass into real-type query functions (e.g. {@link legalLoadCargo}'s internals). */
  rules(): WasmRulesInstance
}

/** Opaque real-engine `Rules` handle (catalog + board), obtained via {@link WasmQueriesCtor.rules}. */
type WasmRulesInstance = object

/** Opaque real-engine `PowerId`/`UnitId` handle -- `.value()` is the only thing read off these today. */
type WasmIdInstance = { value(): number }

/** Real engine `UnitStack` handle -- ability-gated accessors take the `Rules` handle, same as native Rust. */
type WasmUnitStackInstance = {
  readonly power: WasmIdInstance
  readonly unit: WasmIdInstance
  readonly count: number
  readonly moved: boolean
  fuel(rules: WasmRulesInstance): number | undefined
  sustain_damage(rules: WasmRulesInstance): boolean | undefined
  bombarded(rules: WasmRulesInstance): boolean | undefined
  cargo(rules: WasmRulesInstance): WasmUnitStackInstance[] | undefined
}

type WasmUnitStackCtor = {
  /** Parse + validate a wire `UnitStack` JSON string directly into a native handle. */
  from_json(rules: WasmRulesInstance, json: string): WasmUnitStackInstance
}

/** Opaque real-engine `GameState` handle -- constructed once per query, never read into from JS. */
type WasmGameStateInstance = object

type WasmGameStateCtor = {
  /** Parse + validate a wire `GameState` JSON string directly into a native handle. */
  from_json(rules: WasmRulesInstance, json: string): WasmGameStateInstance
}

/** Real engine `TerritoryId` -- constructible (`new TerritoryId(id)`) since callers build these from plain numbers. */
type WasmTerritoryIdCtor = new (id: number) => WasmIdInstance

type WasmModule = {
  default: (input?: RequestInfo | URL | Response | BufferSource | WebAssembly.Module) => Promise<unknown>
  WasmQueries: WasmQueriesCtor
  GameState: WasmGameStateCtor
  UnitStack: WasmUnitStackCtor
  TerritoryId: WasmTerritoryIdCtor
  /** Real-type `legal_load_cargo` free export -- see `action::movement::load::legal_load_cargo`. */
  legal_load_cargo(
    state: WasmGameStateInstance,
    at: WasmIdInstance,
    land: WasmIdInstance,
    carrier: WasmUnitStackInstance,
  ): WasmUnitStackInstance[]
}

/** Per-game WASM query handle bound to one composed GameConfig document. */
export type EngineQueries = InstanceType<WasmQueriesCtor>

let initPromise: Promise<void> | null = null
let WasmQueries: WasmQueriesCtor | null = null
let WasmGameState: WasmGameStateCtor | null = null
let WasmUnitStack: WasmUnitStackCtor | null = null
let WasmTerritoryId: WasmTerritoryIdCtor | null = null
let wasmLegalLoadCargo: WasmModule['legal_load_cargo'] | null = null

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
      WasmGameState = mod.GameState
      WasmUnitStack = mod.UnitStack
      WasmTerritoryId = mod.TerritoryId
      wasmLegalLoadCargo = mod.legal_load_cargo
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

export type DestinationGrade = 'legal' | 'needs_continuation' | 'needs_companion'

export type GradedDestination = {
  path: MoveAction[]
  /** `null` when the extended move plans cleanly. */
  error: MovementError | null
}

export type GradeUnitMoveResult = {
  /** `null` when submit-safe given the draft. */
  error: MovementError | null
}

/** Derive UI grade from a wire movement error (`null` → legal). */
export function destinationGradeOf(
  error: MovementError | null | undefined,
): DestinationGrade | 'invalid' {
  if (error == null) return 'legal'
  if (error.kind === 'NeedsContinuation') return 'needs_continuation'
  if (error.kind === 'NeedsCompanion') return 'needs_companion'
  return 'invalid'
}

/** Draft batch JSON for graded queries (`moves` includes the selected move). */
export function draftCombatMovesPayload(
  moves: readonly UnitMove[],
  disengaged: readonly TerritoryId[] = [],
): { moves: UnitMove[]; disengaged_territories: TerritoryId[] } {
  return { moves: [...moves], disengaged_territories: [...disengaged] }
}

/** Territory keyed by the last action in a graded path suffix (or NeedsContinuation land). */
export function territoryFromGradedPath(
  path: readonly MoveAction[],
  error?: MovementError,
): TerritoryId | null {
  for (let i = path.length - 1; i >= 0; i--) {
    const step = path[i]!
    if (step.kind === 'Travel' || step.kind === 'Unload' || step.kind === 'Load') {
      return step.territory
    }
  }
  if (error?.kind === 'NeedsContinuation' && error.error.kind === 'Incomplete') {
    return error.error.territory
  }
  return null
}

/** Flatten all queueable territories from a graded result. */
export function gradedTerritoryIds(graded: readonly GradedDestination[]): TerritoryId[] {
  const out: TerritoryId[] = []
  const seen = new Set<TerritoryId>()
  for (const entry of graded) {
    const id = territoryFromGradedPath(entry.path, entry.error ?? undefined)
    if (id === null || seen.has(id)) continue
    seen.add(id)
    out.push(id)
  }
  return out
}

export type GradedPathLookup = {
  grade: DestinationGrade
  path: MoveAction[]
  error: MovementError | null
}

/** Look up which grade a territory fell into (if any), with the path suffix to append. */
export function gradeForTerritory(
  graded: readonly GradedDestination[],
  territory: TerritoryId,
): GradedPathLookup | null {
  for (const entry of graded) {
    if (territoryFromGradedPath(entry.path, entry.error ?? undefined) !== territory) continue
    const grade = destinationGradeOf(entry.error)
    if (grade === 'invalid') continue
    return { grade, path: entry.path, error: entry.error }
  }
  return null
}

/**
 * Graded travel destinations for the selected draft move (empty path = tip at origin).
 * `moves` includes the selected move at `selectedIndex`.
 */
export function gradedTravelDestinations(
  queries: EngineQueries,
  state: GameState,
  moves: readonly UnitMove[],
  selectedIndex: number,
  disengaged: readonly TerritoryId[] = [],
): GradedDestination[] {
  return JSON.parse(
    queries.graded_travel_destinations(
      JSON.stringify(state),
      JSON.stringify(draftCombatMovesPayload(moves, disengaged)),
      selectedIndex,
    ),
  ) as GradedDestination[]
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
  otherMoves: readonly UnitMove[] = [],
): TerritoryId[] | null {
  return JSON.parse(
    queries.shortest_travel_path(
      JSON.stringify(state),
      origin,
      destination,
      JSON.stringify(stack),
      JSON.stringify(otherMoves),
    ),
  ) as TerritoryId[] | null
}

/** Graded unload destinations from the carrier tip of the selected draft move. */
export function gradedUnloadDestinations(
  queries: EngineQueries,
  state: GameState,
  moves: readonly UnitMove[],
  selectedIndex: number,
  disengaged: readonly TerritoryId[] = [],
): GradedDestination[] {
  return JSON.parse(
    queries.graded_unload_destinations(
      JSON.stringify(state),
      JSON.stringify(draftCombatMovesPayload(moves, disengaged)),
      selectedIndex,
    ),
  ) as GradedDestination[]
}

/** Graded load destinations from the carrier tip of the selected draft move. */
export function gradedLoadDestinations(
  queries: EngineQueries,
  state: GameState,
  moves: readonly UnitMove[],
  selectedIndex: number,
  disengaged: readonly TerritoryId[] = [],
): GradedDestination[] {
  return JSON.parse(
    queries.graded_load_destinations(
      JSON.stringify(state),
      JSON.stringify(draftCombatMovesPayload(moves, disengaged)),
      selectedIndex,
    ),
  ) as GradedDestination[]
}

/** Re-grade the selected draft move against its batch. */
export function gradeUnitMove(
  queries: EngineQueries,
  state: GameState,
  moves: readonly UnitMove[],
  selectedIndex: number,
  disengaged: readonly TerritoryId[] = [],
): GradeUnitMoveResult {
  return JSON.parse(
    queries.grade_unit_move(
      JSON.stringify(state),
      JSON.stringify(draftCombatMovesPayload(moves, disengaged)),
      selectedIndex,
    ),
  ) as GradeUnitMoveResult
}

/** Format an OpenAPI `MovementError` via the shared next-phase error path. */
export function formatMovementError(
  queries: EngineQueries,
  error: MovementError,
  locale = 'en',
): string {
  return queries.format_next_phase_error(JSON.stringify({ kind: 'Movement', error }), locale)
}

/** Wire-shape an engine `UnitStack` handle back out (recurses into cargo). */
function unitStackFromWasm(native: WasmUnitStackInstance, rules: WasmRulesInstance): UnitStack {
  return {
    power: native.power.value(),
    unit: native.unit.value(),
    count: native.count,
    moved: native.moved,
    abilities: {
      fuel: native.fuel(rules),
      sustain_damage: native.sustain_damage(rules),
      bombarded: native.bombarded(rules),
      cargo: native.cargo(rules)?.map((cargo) => unitStackFromWasm(cargo, rules)),
    },
  }
}

/**
 * Max loadable stacks from `land` onto carrier at `at` (solo capacity maxima).
 *
 * Calls the engine's real-type `legal_load_cargo` export directly (`GameState`/`UnitStack`
 * handles, not JSON) -- wire in, wire out, same as every other query here; only the internal
 * transport changed.
 */
export function legalLoadCargo(
  queries: EngineQueries,
  state: GameState,
  at: TerritoryId,
  land: TerritoryId,
  stack: UnitStack,
): UnitStack[] {
  if (!WasmGameState || !WasmUnitStack || !WasmTerritoryId || !wasmLegalLoadCargo) {
    throw new Error('WASM engine not initialized; await ensureEngine() first')
  }
  const rules = queries.rules()
  const nativeState = WasmGameState.from_json(rules, JSON.stringify(state))
  const nativeCarrier = WasmUnitStack.from_json(rules, JSON.stringify(stack))
  const cargo = wasmLegalLoadCargo(nativeState, new WasmTerritoryId(at), new WasmTerritoryId(land), nativeCarrier)
  return cargo.map((native) => unitStackFromWasm(native, rules))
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
