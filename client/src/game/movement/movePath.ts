import type {
  BoardLayer,
  GameState,
  MoveAction,
  TerritoryId,
  UnitMove,
  UnitStack,
} from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import {
  carrierCanAcceptCargoes,
  gradeForTerritory,
  gradedLoadDestinations,
  gradedTerritoryIds,
  gradedTravelDestinations,
  gradedUnloadDestinations,
  legalLoadCargo,
  shortestTravelPath,
  territoryFromGradedPath,
  type EngineQueries,
  type GradedDestinations,
  type GradedPathLookup,
  type MovePhase,
} from '../engine'

/** True when the stack has a cargo hold (transport / carrier). */
export function isCarrierStack(stack: UnitStack): boolean {
  return stack.abilities.cargo !== undefined && stack.abilities.cargo !== null
}

/**
 * Land units leave the selection pool once fully queued. A transport/carrier with a
 * queued path stays selectable so load, travel, and unload can still be interleaved.
 */
export function canSelectStackAfterDraft(
  stack: UnitStack,
  remaining: number,
  drafted: number,
): boolean {
  return remaining > 0 || (isCarrierStack(stack) && drafted > 0)
}

/** Chip/row count: leftover units, or the drafted carrier so it does not look spent. */
export function stackDraftDisplayCount(
  stack: UnitStack,
  remaining: number,
  drafted: number,
): number {
  if (remaining > 0) return remaining
  if (isCarrierStack(stack) && drafted > 0) return drafted
  return 0
}

function unitMovement(gameConfig: GameConfig, stack: UnitStack): number {
  const fuel = stack.abilities.fuel
  if (fuel !== undefined && fuel !== null) return Number(fuel)
  return gameConfig.unitMovement(stack.unit)
}

/** Sea-zone tip after applying Travel steps (Load/Unload do not move the carrier). */
export function pathSeaTip(move: UnitMove): TerritoryId {
  let tip = move.origin
  for (const step of move.path) {
    if (step.kind === 'Travel') tip = step.territory
  }
  return tip
}

export function travelHopCount(move: UnitMove): number {
  return move.path.filter((step) => step.kind === 'Travel').length
}

export function remainingTravelHops(
  gameConfig: GameConfig,
  stack: UnitStack,
  move: UnitMove,
): number {
  return Math.max(0, unitMovement(gameConfig, stack) - travelHopCount(move))
}

/** Remaining / max travel hops for the move-remaining badge. */
export function moveTravelBudget(
  gameConfig: GameConfig,
  move: UnitMove,
): { left: number; max: number; used: number } {
  const max = unitMovement(gameConfig, move.stack)
  const used = travelHopCount(move)
  return { left: Math.max(0, max - used), max, used }
}

function sameCargoIdentity(a: UnitStack, b: UnitStack): boolean {
  return (
    a.power === b.power &&
    a.unit === b.unit &&
    (a.moved ?? false) === (b.moved ?? false)
  )
}

/** Simulate cargo after Load/Unload steps along `move.path`. */
export function carrierAfterPath(move: UnitMove): UnitStack {
  // Never attach `abilities.cargo` to non-carriers — WASM rejects unexpected cargo.
  if (!isCarrierStack(move.stack)) {
    return move.stack
  }
  let cargo = [...(move.stack.abilities.cargo ?? [])]
  for (const step of move.path) {
    if (step.kind === 'Load') {
      const incoming = step.cargo
      const idx = cargo.findIndex((existing) => sameCargoIdentity(existing, incoming))
      if (idx >= 0) {
        const prev = cargo[idx]!
        cargo[idx] = { ...prev, count: prev.count + incoming.count }
      } else {
        cargo = [...cargo, { ...incoming }]
      }
    } else if (step.kind === 'Unload') {
      cargo = []
    }
  }
  return {
    ...move.stack,
    abilities: {
      ...move.stack.abilities,
      cargo,
    },
  }
}

export function pathHasTransportStep(move: UnitMove): boolean {
  return move.path.some((step) => step.kind === 'Load' || step.kind === 'Unload')
}

export function describeMoveStep(gameConfig: GameConfig, step: MoveAction): string {
  switch (step.kind) {
    case 'Travel':
      return `Travel → ${gameConfig.describeTerritory(step.territory).name}`
    case 'Load':
      return `Load ${gameConfig.formatStack(step.cargo)} from ${gameConfig.describeTerritory(step.territory).name}`
    case 'Unload':
      return `Unload at ${gameConfig.describeTerritory(step.territory).name}`
  }
}

export function describeUnitMovePath(gameConfig: GameConfig, move: UnitMove): string {
  const origin = gameConfig.describeTerritory(move.origin).name
  if (move.path.length === 0) return `${origin}: ${gameConfig.formatStack(move.stack)}`
  return `${origin}: ${gameConfig.formatStack(move.stack)} · ${move.path.map((step) => describeMoveStep(gameConfig, step)).join(' · ')}`
}

export type DestinationKind = 'travel' | 'load' | 'unload'

/** Empty-path graded search seed (tip at origin). Submit still requires a real path. */
export function searchUnitMove(
  origin: TerritoryId,
  stack: UnitStack,
  path: readonly MoveAction[] = [],
  destinationLayer: BoardLayer = 'default',
): UnitMove {
  const move: UnitMove = { origin, path: [...path], stack }
  if (destinationLayer === 'structure_airspace') {
    return { ...move, destination_layer: 'structure_airspace' }
  }
  if (move.destination_layer === undefined || move.destination_layer === 'default') {
    return move
  }
  const { destination_layer: _removed, ...rest } = move
  return rest
}

/** Merge graded destination buckets (first grade wins when a territory appears twice). */
export function mergeGradedDestinations(...parts: GradedDestinations[]): GradedDestinations {
  const legal: GradedDestinations['legal'] = []
  const needs_continuation: GradedDestinations['needs_continuation'] = []
  const needs_companion: GradedDestinations['needs_companion'] = []
  const seen = new Set<TerritoryId>()
  for (const part of parts) {
    for (const path of part.legal) {
      const id = territoryFromGradedPath(path)
      if (id === null || seen.has(id)) continue
      seen.add(id)
      legal.push(path)
    }
    for (const entry of part.needs_continuation) {
      const id = territoryFromGradedPath(entry.path, entry.error)
      if (id === null || seen.has(id)) continue
      seen.add(id)
      needs_continuation.push(entry)
    }
    for (const entry of part.needs_companion) {
      const id = territoryFromGradedPath(entry.path, entry.error)
      if (id === null || seen.has(id)) continue
      seen.add(id)
      needs_companion.push(entry)
    }
  }
  return { legal, needs_continuation, needs_companion }
}

/** Append a graded path suffix onto a seed move. */
export function appendGradedSuffix(seed: UnitMove, suffix: readonly MoveAction[]): UnitMove {
  return { ...seed, path: [...seed.path, ...suffix] }
}

/**
 * Graded destinations for a selected stack / in-progress move.
 * Layer on the seed selects assault vs SBR; carriers also merge load/unload buckets.
 */
export function gradedMoveDestinations(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
  origin: TerritoryId,
  stack: UnitStack,
  existing: UnitMove | null | undefined,
  destinationLayer: BoardLayer | undefined,
  otherMoves: readonly UnitMove[] = [],
  disengaged: readonly TerritoryId[] = [],
): GradedDestinations {
  if (!isMovePhaseLocal(state.phase)) {
    return { legal: [], needs_continuation: [], needs_companion: [] }
  }
  const phase = state.phase
  const canSbr =
    phase === 'CombatMove' &&
    gameConfig.unitCanStrategicBomb(stack.unit, gameConfig.sbrEscortsInterceptors) &&
    !isCarrierStack(stack)

  if (destinationLayer === 'structure_airspace') {
    if (!canSbr) {
      return { legal: [], needs_continuation: [], needs_companion: [] }
    }
    const seed =
      existing && existing.path.length > 0 && existing.destination_layer === 'structure_airspace'
        ? existing
        : searchUnitMove(origin, stack, [], 'structure_airspace')
    return gradedTravelDestinations(queries, state, seed, phase, otherMoves, disengaged)
  }

  const seed =
    existing && existing.path.length > 0
      ? existing.destination_layer === 'structure_airspace'
        ? searchUnitMove(existing.origin, existing.stack, existing.path, 'default')
        : existing
      : searchUnitMove(origin, stack, [], 'default')

  const travel = gradedTravelDestinations(queries, state, seed, phase, otherMoves, disengaged)
  const withCarrier =
    isCarrierStack(stack) || (existing && isCarrierStack(existing.stack))
      ? mergeGradedDestinations(
          travel,
          gradedLoadDestinations(queries, state, seed, phase, otherMoves, disengaged),
          gradedUnloadDestinations(queries, state, seed, phase, otherMoves, disengaged),
        )
      : travel

  // When layer is omitted (movability probe), include SBR dests so bombers-only stacks stay selectable.
  if (destinationLayer === undefined && canSbr) {
    const sbr = gradedTravelDestinations(
      queries,
      state,
      searchUnitMove(origin, stack, [], 'structure_airspace'),
      phase,
      otherMoves,
      disengaged,
    )
    return mergeGradedDestinations(withCarrier, sbr)
  }
  return withCarrier
}

function isMovePhaseLocal(
  phase: GameState['phase'],
): phase is MovePhase {
  return phase === 'CombatMove' || phase === 'NoncombatMove' || phase === 'StrandedAircraftLanding'
}

/**
 * Classify a right-click / panel destination for a carrier at its path tip.
 * Prefer Load over Unload when both are legal (plan).
 */
export function classifyCarrierDestination(
  queries: EngineQueries,
  state: GameState,
  tip: TerritoryId,
  carrier: UnitStack,
  destination: TerritoryId,
  phase: MovePhase,
  otherMoves: readonly UnitMove[] = [],
  seed?: UnitMove,
): DestinationKind | null {
  const base = seed ?? searchUnitMove(tip, carrier, [], 'default')
  // Tip may differ from seed.origin when seed already has travel; rebuild tip seed if needed.
  const tipSeed =
    pathSeaTip(base) === tip
      ? base
      : searchUnitMove(base.origin, base.stack, base.path, base.destination_layer ?? 'default')
  const loads = gradedTerritoryIds(gradedLoadDestinations(queries, state, tipSeed, phase, otherMoves))
  const unloads = gradedTerritoryIds(
    gradedUnloadDestinations(queries, state, tipSeed, phase, otherMoves),
  )
  if (loads.includes(destination)) return 'load'
  if (unloads.includes(destination)) return 'unload'
  const travel = gradedTerritoryIds(
    gradedTravelDestinations(queries, state, tipSeed, phase, otherMoves),
  )
  if (travel.includes(destination)) return 'travel'
  return null
}

/** Grade lookup for a territory in a graded result (queue row tagging). */
export function destinationGrade(
  graded: GradedDestinations,
  territory: TerritoryId,
): GradedPathLookup | null {
  return gradeForTerritory(graded, territory)
}

export function cargoStepperId(stack: UnitStack, index: number): string {
  return `${stack.power}:${stack.unit}:${stack.moved ? 1 : 0}:${index}`
}

/** Append Travel hops from current tip, respecting remaining movement hops. */
export function appendTravelToMove(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
  move: UnitMove,
  destination: TerritoryId,
  phase: MovePhase,
  otherMoves: readonly UnitMove[] = [],
): UnitMove | null {
  const tip = pathSeaTip(move)
  if (destination === tip) return null
  const carrier = carrierAfterPath(move)
  const remaining = remainingTravelHops(gameConfig, move.stack, move)
  if (remaining === 0) return null
  const searchStack =
    carrier.abilities.fuel !== undefined && carrier.abilities.fuel !== null
      ? {
          ...carrier,
          abilities: {
            ...carrier.abilities,
            fuel: remaining,
          },
        }
      : carrier
  const path = shortestTravelPath(queries, state, tip, destination, searchStack, phase, otherMoves)
  if (!path || path.length < 2) return null
  if (path.length - 1 > remaining) return null
  const travelSteps: MoveAction[] = path.slice(1).map((territory) => ({
    kind: 'Travel' as const,
    territory,
  }))
  return { ...move, path: [...move.path, ...travelSteps] }
}

/** Replace with a new origin→destination Travel-only path. */
export function replaceTravelMove(
  queries: EngineQueries,
  state: GameState,
  origin: TerritoryId,
  stack: UnitStack,
  destination: TerritoryId,
  phase: MovePhase,
  otherMoves: readonly UnitMove[] = [],
): UnitMove | null {
  if (destination === origin) return null
  const path = shortestTravelPath(queries, state, origin, destination, stack, phase, otherMoves)
  if (!path || path.length < 2 || path[0] !== origin) return null
  return {
    origin,
    path: path.slice(1).map((territory) => ({ kind: 'Travel' as const, territory })),
    stack,
  }
}

/** Replace with a Travel path into structure airspace (SBR). */
export function replaceStrategicBombingMove(
  queries: EngineQueries,
  state: GameState,
  origin: TerritoryId,
  stack: UnitStack,
  destination: TerritoryId,
  otherMoves: readonly UnitMove[] = [],
): UnitMove | null {
  if (destination === origin) return null
  // Topology-generic path; caller must gate with graded SBR destinations.
  const path = shortestTravelPath(queries, state, origin, destination, stack, 'CombatMove', otherMoves)
  if (!path || path.length < 2 || path[0] !== origin) return null
  return {
    origin,
    path: path.slice(1).map((territory) => ({ kind: 'Travel' as const, territory })),
    stack,
    destination_layer: 'structure_airspace',
  }
}

export function appendUnloadToMove(move: UnitMove, land: TerritoryId): UnitMove {
  return {
    ...move,
    path: [...move.path, { kind: 'Unload', territory: land }],
  }
}

export function appendLoadsToMove(
  queries: EngineQueries,
  move: UnitMove,
  land: TerritoryId,
  cargos: readonly UnitStack[],
): UnitMove | null {
  const carrier = carrierAfterPath(move)
  const additions = cargos.filter((c) => c.count > 0)
  if (additions.length === 0) return null
  if (!carrierCanAcceptCargoes(queries, carrier, additions)) return null
  const steps: MoveAction[] = additions.map((cargo) => ({
    kind: 'Load' as const,
    territory: land,
    cargo,
  }))
  return { ...move, path: [...move.path, ...steps] }
}

export function truncateMovePathAt(move: UnitMove, pathIndex: number): UnitMove | null {
  if (pathIndex <= 0) return null
  if (pathIndex >= move.path.length) return move
  const nextPath = move.path.slice(0, pathIndex)
  if (nextPath.length === 0) return null
  return { ...move, path: nextPath }
}

/** Drop the last path step; sole remaining step clears the move. */
export function popLastMoveStep(move: UnitMove): UnitMove | null {
  if (move.path.length === 0) return null
  return truncateMovePathAt(move, move.path.length - 1)
}

export function emptyUnitMove(origin: TerritoryId, stack: UnitStack): UnitMove {
  return { origin, path: [], stack }
}

export function loadCargoCandidates(
  queries: EngineQueries,
  state: GameState,
  tip: TerritoryId,
  land: TerritoryId,
  carrier: UnitStack,
  phase: MovePhase,
): UnitStack[] {
  return legalLoadCargo(queries, state, tip, land, carrier, phase)
}

export function carrierLoadLands(
  queries: EngineQueries,
  state: GameState,
  tip: TerritoryId,
  carrier: UnitStack,
  phase: MovePhase,
  seed?: UnitMove,
  otherMoves: readonly UnitMove[] = [],
): TerritoryId[] {
  const tipSeed = seed ?? searchUnitMove(tip, carrier, [], 'default')
  return gradedTerritoryIds(gradedLoadDestinations(queries, state, tipSeed, phase, otherMoves))
}

export function carrierUnloadLands(
  queries: EngineQueries,
  state: GameState,
  tip: TerritoryId,
  carrier: UnitStack,
  phase: MovePhase,
  seed?: UnitMove,
  otherMoves: readonly UnitMove[] = [],
): TerritoryId[] {
  const tipSeed = seed ?? searchUnitMove(tip, carrier, [], 'default')
  return gradedTerritoryIds(gradedUnloadDestinations(queries, state, tipSeed, phase, otherMoves))
}

/** Travel destinations from tip that fit remaining hop budget (all graded buckets). */
export function carrierTravelLands(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
  move: UnitMove,
  phase: MovePhase,
  otherMoves: readonly UnitMove[] = [],
): TerritoryId[] {
  const remaining = remainingTravelHops(gameConfig, move.stack, move)
  if (remaining === 0) return []
  return gradedTerritoryIds(gradedTravelDestinations(queries, state, move, phase, otherMoves))
}
