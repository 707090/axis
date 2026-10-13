import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type {
  BoardLayer,
  GameState,
  PhaseAction,
  TerritoryId,
  UnitMove,
  UnitStack,
} from '../api/types'
import { type GameConfig } from '../board/gameConfig'
import {
  gradeForTerritory,
  gradeUnitMove,
  gradedTerritoryIds,
  type EngineQueries,
  type GradeUnitMoveResult,
  type GradedDestination,
  type MovePhase,
} from '../engine'
import { isStrandedAircraftLandingPhase } from '../turnPhase'
import {
  appendGradedSuffix,
  appendLoadsToMove,
  appendUnloadToMove,
  carrierAfterPath,
  carrierUnloadLands,
  classifyCarrierDestination,
  describeUnitMovePath,
  destinationGrade,
  emptyUnitMove,
  gradedMoveDestinations,
  isCarrierStack,
  loadCargoCandidates,
  pathSeaTip,
  searchUnitMove,
  truncateMovePathAt,
} from './movePath'
import type { DraftSlotKey, StackDraftKey } from './types'

export type { DraftSlotKey, StackDraftKey } from './types'

export type { MovePhase }

export type SelectedStack = {
  territoryId: TerritoryId
  layer: BoardLayer
  stackIndex: number
  selectedCount: number
}

export type MoveDraftAction =
  | Extract<PhaseAction, { kind: 'CombatMove' }>
  | Extract<PhaseAction, { kind: 'Move' }>

export type CargoPickState = {
  landId: TerritoryId
  candidates: UnitStack[]
}

export function isMovePhase(phase: GameState['phase']): phase is MovePhase {
  return (
    phase.kind === 'CombatMove' ||
    phase.kind === 'NoncombatMove' ||
    isStrandedAircraftLandingPhase(phase)
  )
}

export function stackDraftKey(origin: TerritoryId, stackIndex: number): StackDraftKey {
  return `${origin}:${stackIndex}`
}

export function draftSlotKey(
  origin: TerritoryId,
  stackIndex: number,
  destination: TerritoryId,
  destinationLayer: BoardLayer = 'default',
): DraftSlotKey {
  return `${origin}:${stackIndex}:${destination}:${destinationLayer}`
}

export function parseDraftSlotKey(key: DraftSlotKey): {
  origin: TerritoryId
  stackIndex: number
  destination: TerritoryId
  destinationLayer: BoardLayer
} | null {
  const match = /^(\d+):(\d+):(\d+):(default|structure_airspace|beaches|retreated)$/.exec(key)
  if (!match) return null
  return {
    origin: Number(match[1]) as TerritoryId,
    stackIndex: Number(match[2]),
    destination: Number(match[3]) as TerritoryId,
    destinationLayer: match[4] as BoardLayer,
  }
}

function layerMoves(action: MoveDraftAction, destinationLayer: BoardLayer): UnitMove[] {
  if (action.kind !== 'CombatMove') {
    return destinationLayer === 'default' ? action.moves : []
  }
  return action.moves.filter((move) =>
    destinationLayer === 'structure_airspace'
      ? move.destination_layer === 'structure_airspace'
      : move.destination_layer !== 'structure_airspace',
  )
}

/** Draft moves for `destinationLayer` excluding any belonging to `origin`:`stackIndex`. */
export function siblingLayerMoves(
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  origin: TerritoryId,
  stackIndex: number,
  destinationLayer: BoardLayer,
): UnitMove[] {
  const prefix = `${origin}:${stackIndex}:`
  const skip = new Set<number>()
  for (const [key, index] of Object.entries(slots) as [DraftSlotKey, number][]) {
    if (!key.startsWith(prefix)) continue
    const parsed = parseDraftSlotKey(key)
    if (parsed?.destinationLayer === destinationLayer) skip.add(index)
  }
  return layerMoves(action, destinationLayer).filter((_, i) => !skip.has(i))
}

function withDestinationLayer(move: UnitMove, destinationLayer: BoardLayer): UnitMove {
  if (destinationLayer === 'structure_airspace') {
    return { ...move, destination_layer: 'structure_airspace' }
  }
  if (move.destination_layer === undefined || move.destination_layer === 'default') {
    return move
  }
  const { destination_layer: _removed, ...rest } = move
  return rest
}

function withLayerMoves(
  action: MoveDraftAction,
  destinationLayer: BoardLayer,
  moves: UnitMove[],
): MoveDraftAction {
  if (action.kind !== 'CombatMove') {
    return { ...action, moves }
  }
  const otherLayer: BoardLayer =
    destinationLayer === 'default' ? 'structure_airspace' : 'default'
  const other = layerMoves(action, otherLayer)
  const tagged = moves.map((move) => withDestinationLayer(move, destinationLayer))
  return {
    ...action,
    moves: destinationLayer === 'default' ? [...tagged, ...other] : [...other, ...tagged],
  }
}

export function emptyMoveDraft(phase: MovePhase): MoveDraftAction {
  if (phase.kind === 'CombatMove') {
    return { kind: 'CombatMove', moves: [], disengaged_territories: [] }
  }
  return { kind: 'Move', moves: [] }
}

function stackMatchesMoveIdentity(stack: UnitStack, moveStack: UnitStack): boolean {
  return (
    stack.power === moveStack.power &&
    stack.unit === moveStack.unit &&
    Boolean(stack.moved) === Boolean(moveStack.moved) &&
    JSON.stringify(stack.abilities) === JSON.stringify(moveStack.abilities)
  )
}

/**
 * Rebuild UI slot indices from a wire move draft so multi-client hydrate can
 * edit the same queued moves.
 */
export function slotsFromMoveDraft(
  state: GameState,
  action: MoveDraftAction,
): Record<DraftSlotKey, number> {
  const slots: Record<DraftSlotKey, number> = {}
  const claimed = new Map<string, number>()

  const claimStackIndex = (move: UnitMove): number | null => {
    const stacks = stacksAt(state, move.origin)
    for (let stackIndex = 0; stackIndex < stacks.length; stackIndex++) {
      const stack = stacks[stackIndex]
      if (!stack || !stackMatchesMoveIdentity(stack, move.stack)) continue
      const claimKey = `${move.origin}:${stackIndex}`
      const already = claimed.get(claimKey) ?? 0
      const capacity = Math.max(0, stack.count - already)
      if (capacity < move.stack.count) continue
      claimed.set(claimKey, already + move.stack.count)
      return stackIndex
    }
    return null
  }

  const addLayer = (moves: readonly UnitMove[], destinationLayer: BoardLayer) => {
    for (let index = 0; index < moves.length; index++) {
      const move = moves[index]
      if (!move) continue
      const destination = unitMoveDestination(move)
      if (destination === null) continue
      const stackIndex = claimStackIndex(move)
      if (stackIndex === null) continue
      slots[draftSlotKey(move.origin, stackIndex, destination, destinationLayer)] = index
    }
  }

  if (action.kind === 'CombatMove') {
    addLayer(layerMoves(action, 'default'), 'default')
    addLayer(layerMoves(action, 'structure_airspace'), 'structure_airspace')
  } else {
    addLayer(action.moves, 'default')
  }
  return slots
}

export function moveDraftMatchesPhase(phase: GameState['phase'], action: MoveDraftAction): boolean {
  if (phase.kind === 'CombatMove') return action.kind === 'CombatMove'
  if (phase.kind === 'NoncombatMove' || isStrandedAircraftLandingPhase(phase)) return action.kind === 'Move'
  return false
}

export const BOARD_LAYERS: readonly BoardLayer[] = [
  'default',
  'beaches',
  'structure_airspace',
  'retreated',
]

export function stacksAt(
  state: GameState,
  territoryId: TerritoryId,
  layer: BoardLayer = 'default',
): UnitStack[] {
  return state.board[layer][String(territoryId)] ?? []
}

export function stackWithCount(stack: UnitStack, count: number): UnitStack {
  return { ...stack, count }
}

export function stackAtSelection(
  state: GameState,
  selected: SelectedStack,
): UnitStack | undefined {
  return stacksAt(state, selected.territoryId, selected.layer)[selected.stackIndex]
}

/** True if this stack can be planned as a move for the active power. */
export function isMovableStack(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
  selected: SelectedStack,
  moves: readonly UnitMove[],
  selectedIndex: number,
): boolean {
  if (selected.layer !== 'default') return false
  if (!isMovePhase(state.phase)) return false
  const stack = stackAtSelection(state, selected)
  if (stack === undefined || stack.power !== state.current_power) return false
  if (state.phase.kind === 'NoncombatMove' && stack.moved === true && stack.abilities?.fuel == null) {
    return false
  }
  // Skip stacks with nowhere legal to go (e.g. inland/friendly in Combat Move, AAA).
  // Bombers may only have SBR destinations (empty hostile factories).
  return legalMoveDestinations(queries, gameConfig, state, moves, selectedIndex).length > 0
}

/** Destination territory hint for panel select value. */
export function unitMoveDestination(move: UnitMove): TerritoryId | null {
  if (move.path.length === 0) return null
  for (let i = move.path.length - 1; i >= 0; i--) {
    const step = move.path[i]
    if (step && step.kind === 'Travel') return step.territory
  }
  const last = move.path[move.path.length - 1]
  if (last && (last.kind === 'Load' || last.kind === 'Unload')) return last.territory
  return pathSeaTip(move)
}

export function describeUnitMove(gameConfig: GameConfig, move: UnitMove): string {
  return describeUnitMovePath(gameConfig, move)
}

const NO_MOVE_TARGETS: TerritoryId[] = []

/**
 * Territories a selected stack may still move into during a move phase
 * (Combat Move, Noncombat Move, Stranded Aircraft Landing).
 * Empty outside those phases, or when no default-layer stack is selected.
 * Pass `destinationLayer` so Combat Move map highlights match default vs structure_airspace.
 */
export function moveTargetIds(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
  selected: SelectedStack | null,
  moves: readonly UnitMove[],
  selectedIndex: number,
  destinationLayer?: BoardLayer,
  disengaged: readonly TerritoryId[] = [],
): TerritoryId[] {
  if (!isMovePhase(state.phase) || selected === null || selected.layer !== 'default') {
    return NO_MOVE_TARGETS
  }
  if (stackAtSelection(state, selected) === undefined) return NO_MOVE_TARGETS
  return legalMoveDestinations(
    queries,
    gameConfig,
    state,
    moves,
    selectedIndex,
    destinationLayer,
    disengaged,
  )
}

/** Graded buckets for board chrome (green / amber / blue). */
export function moveTargetGraded(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
  selected: SelectedStack | null,
  moves: readonly UnitMove[],
  selectedIndex: number,
  destinationLayer?: BoardLayer,
  disengaged: readonly TerritoryId[] = [],
): GradedDestination[] {
  if (!isMovePhase(state.phase) || selected === null || selected.layer !== 'default') {
    return []
  }
  if (stackAtSelection(state, selected) === undefined) return []
  return gradedMoveDestinations(
    queries,
    gameConfig,
    state,
    moves,
    selectedIndex,
    destinationLayer,
    disengaged,
  )
}

/** Re-grade every draft move against the rest of the batch (confirm gate / dock badges). */
export function gradeDraftMoves(
  queries: EngineQueries,
  state: GameState,
  moves: readonly UnitMove[],
  disengaged: readonly TerritoryId[] = [],
): { move: UnitMove; grade: GradeUnitMoveResult }[] {
  if (!isMovePhase(state.phase)) return []
  const phase = state.phase
  return moves.map((move, index) => ({
    move,
    grade: gradeUnitMove(queries, state, moves, index, phase, disengaged),
  }))
}

/**
 * Destinations for the panel/map queue (all queueable graded buckets).
 */
export function legalMoveDestinations(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
  moves: readonly UnitMove[],
  selectedIndex: number,
  destinationLayer?: BoardLayer,
  disengaged: readonly TerritoryId[] = [],
): TerritoryId[] {
  if (!isMovePhase(state.phase)) return []
  return gradedTerritoryIds(
    gradedMoveDestinations(
      queries,
      gameConfig,
      state,
      moves,
      selectedIndex,
      destinationLayer,
      disengaged,
    ),
  )
}

function draftedCountForStack(
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  origin: TerritoryId,
  stackIndex: number,
): number {
  const prefix = `${origin}:${stackIndex}:`
  let total = 0
  for (const [key, index] of Object.entries(slots) as [DraftSlotKey, number][]) {
    if (!key.startsWith(prefix)) continue
    const parsed = parseDraftSlotKey(key)
    if (!parsed) continue
    const move = layerMoves(action, parsed.destinationLayer)[index]
    if (move) total += move.stack.count
  }
  return total
}

function remainingForStack(
  state: GameState,
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  origin: TerritoryId,
  stackIndex: number,
): number {
  const stack = stacksAt(state, origin)[stackIndex]
  if (!stack) return 0
  return Math.max(0, stack.count - draftedCountForStack(action, slots, origin, stackIndex))
}

function upsertDraftMove(
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  key: DraftSlotKey,
  move: UnitMove,
): { action: MoveDraftAction; slots: Record<DraftSlotKey, number> } {
  if (move.path.length === 0) {
    return removeDraftSlot(action, slots, key)
  }
  const parsed = parseDraftSlotKey(key)
  const destinationLayer = parsed?.destinationLayer ?? 'default'
  const moves = [...layerMoves(action, destinationLayer)]
  const existing = slots[key]
  const nextSlots = { ...slots }
  if (existing !== undefined) {
    moves[existing] = move
  } else {
    nextSlots[key] = moves.length
    moves.push(move)
  }
  return {
    action: withLayerMoves(action, destinationLayer, moves),
    slots: nextSlots,
  }
}

function removeDraftSlot(
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  key: DraftSlotKey,
): { action: MoveDraftAction; slots: Record<DraftSlotKey, number> } {
  const index = slots[key]
  if (index === undefined) return { action, slots }
  const parsed = parseDraftSlotKey(key)
  const destinationLayer = parsed?.destinationLayer ?? 'default'
  const moves = layerMoves(action, destinationLayer).filter((_, i) => i !== index)
  const nextSlots: Record<DraftSlotKey, number> = {}
  for (const [slotKey, slotIndex] of Object.entries(slots) as [DraftSlotKey, number][]) {
    if (slotKey === key) continue
    const slotParsed = parseDraftSlotKey(slotKey)
    if (slotParsed?.destinationLayer === destinationLayer && slotIndex > index) {
      nextSlots[slotKey] = slotIndex - 1
    } else {
      nextSlots[slotKey] = slotIndex
    }
  }
  return { action: withLayerMoves(action, destinationLayer, moves), slots: nextSlots }
}

function removeDraftSlotsForStack(
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  origin: TerritoryId,
  stackIndex: number,
): { action: MoveDraftAction; slots: Record<DraftSlotKey, number> } {
  const prefix = `${origin}:${stackIndex}:`
  const keys = (Object.keys(slots) as DraftSlotKey[]).filter((key) => key.startsWith(prefix))
  let next = { action, slots }
  for (const key of keys) {
    next = removeDraftSlot(next.action, next.slots, key)
  }
  return next
}

function draftMoveForDestination(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
  moves: readonly UnitMove[],
  selectedIndex: number,
  destination: TerritoryId,
  destinationLayer: BoardLayer,
  disengaged: readonly TerritoryId[] = [],
): UnitMove | null {
  const selected = moves[selectedIndex]
  if (!selected || !isMovePhase(state.phase) || destination === selected.origin) return null
  const graded = gradedMoveDestinations(
    queries,
    gameConfig,
    state,
    moves,
    selectedIndex,
    destinationLayer,
    disengaged,
  )
  const lookup = gradeForTerritory(graded, destination)
  // Empty suffix is load-land NeedsContinuation — cargo pick is a separate step.
  if (!lookup || lookup.path.length === 0) return null
  const seed =
    selected.path.length > 0 ? selected : searchUnitMove(selected.origin, selected.stack, [], destinationLayer)
  return appendGradedSuffix(seed, lookup.path)
}

function movesForStack(
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  origin: TerritoryId,
  stackIndex: number,
  destinationLayer?: BoardLayer,
): { key: DraftSlotKey; move: UnitMove; destinationLayer: BoardLayer }[] {
  const prefix = `${origin}:${stackIndex}:`
  const out: { key: DraftSlotKey; move: UnitMove; destinationLayer: BoardLayer }[] = []
  for (const [key, index] of Object.entries(slots) as [DraftSlotKey, number][]) {
    if (!key.startsWith(prefix)) continue
    const parsed = parseDraftSlotKey(key)
    if (!parsed) continue
    if (destinationLayer !== undefined && parsed.destinationLayer !== destinationLayer) continue
    const move = layerMoves(action, parsed.destinationLayer)[index]
    if (move) out.push({ key, move, destinationLayer: parsed.destinationLayer })
  }
  return out
}

/** Sole (or first) draft for a stack — used to extend carrier paths. */
function primaryStackDraft(
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  origin: TerritoryId,
  stackIndex: number,
  destinationLayer: BoardLayer = 'default',
): { key: DraftSlotKey; move: UnitMove; destinationLayer: BoardLayer } | undefined {
  return movesForStack(action, slots, origin, stackIndex, destinationLayer)[0]
}

function baseMoveForSelection(
  state: GameState,
  selected: SelectedStack,
  existing: UnitMove | undefined,
  remaining: number,
): UnitMove | null {
  const stack = stackAtSelection(state, selected)
  if (!stack) return null
  if (existing) {
    return { ...existing, stack: stackWithCount(stack, existing.stack.count) }
  }
  const count = Math.max(1, Math.min(selected.selectedCount, remaining, stack.count))
  return emptyUnitMove(selected.territoryId, stackWithCount(stack, count))
}

function applyRemainingSelection(
  prev: SelectedStack | null,
  origin: TerritoryId,
  stackIndex: number,
  nextRemaining: number,
): SelectedStack | null {
  if (
    !prev ||
    prev.territoryId !== origin ||
    prev.layer !== 'default' ||
    prev.stackIndex !== stackIndex
  ) {
    return prev
  }
  if (nextRemaining < 1) return null
  return { ...prev, selectedCount: nextRemaining }
}

/**
 * Sync-effect decision when the selected stack's remaining draft pool is exhausted.
 * Any stack with a primary draft stays selected (dock-row retarget / carrier
 * load-travel-unload). No draft → clear.
 */
export function selectionAfterRemainingExhausted(
  selected: SelectedStack,
  primary: { move: UnitMove } | undefined,
): SelectedStack | null {
  if (!primary) return null
  const n = primary.move.stack.count
  if (selected.selectedCount !== n) {
    return { ...selected, selectedCount: n }
  }
  return selected
}

/**
 * Draft batch used for map destination highlights / graded probes for the
 * current selection.
 *
 * When the stack still has remaining undrafted units, seed a fresh peel from
 * origin (same as {@link useMoveDraft}'s queue peel path) so attack destinations
 * stay highlighted. Only when remaining is exhausted do we grade extensions of
 * the primary draft tip (NeedsContinuation / path edit).
 */
export function gradedBatchForSelection(
  state: GameState,
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  selected: SelectedStack,
  destinationLayer: BoardLayer,
): { moves: UnitMove[]; selectedIndex: number } {
  const stack = stackAtSelection(state, selected)
  if (!stack) return { moves: [], selectedIndex: 0 }
  const siblings = siblingLayerMoves(
    action,
    slots,
    selected.territoryId,
    selected.stackIndex,
    destinationLayer,
  )
  const remaining = remainingForStack(
    state,
    action,
    slots,
    selected.territoryId,
    selected.stackIndex,
  )
  if (remaining >= 1) {
    const peel = Math.max(1, Math.min(selected.selectedCount, remaining, stack.count))
    const seed = searchUnitMove(
      selected.territoryId,
      stackWithCount(stack, peel),
      [],
      destinationLayer,
    )
    return { moves: [...siblings, seed], selectedIndex: siblings.length }
  }
  const primary = primaryStackDraft(
    action,
    slots,
    selected.territoryId,
    selected.stackIndex,
    destinationLayer,
  )
  const seed =
    primary?.move ??
    searchUnitMove(selected.territoryId, stack, [], destinationLayer)
  return { moves: [...siblings, seed], selectedIndex: siblings.length }
}

export function useMoveDraft(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState | null,
  /** Local editor emit only — not called from replaceDraft / phase reset. */
  onDraftUpdate?: (action: MoveDraftAction | null) => void,
) {
  const phase = state?.phase
  const currentPower = state?.current_power
  const [action, setActionState] = useState<MoveDraftAction | null>(null)
  const [slots, setSlots] = useState<Record<DraftSlotKey, number>>({})
  const [selectedStack, setSelectedStack] = useState<SelectedStack | null>(null)
  const [cargoPick, setCargoPick] = useState<CargoPickState | null>(null)
  const [destinationLayer, setDestinationLayer] = useState<BoardLayer>('default')
  const onDraftUpdateRef = useRef(onDraftUpdate)
  onDraftUpdateRef.current = onDraftUpdate
  const draftPublishTimerRef = useRef<number | null>(null)

  const flushDraftPublish = useCallback((next: MoveDraftAction | null) => {
    if (draftPublishTimerRef.current !== null) {
      window.clearTimeout(draftPublishTimerRef.current)
      draftPublishTimerRef.current = null
    }
    onDraftUpdateRef.current?.(next)
  }, [])

  /** Local mutation: update state and emit for WS publish. */
  const setLocalAction = useCallback((next: MoveDraftAction | null) => {
    setActionState(next)
    flushDraftPublish(next)
  }, [flushDraftPublish])

  /** Count tweaks: update UI immediately, coalesce WS publishes while scrolling/clicking. */
  const setLocalActionDebouncedPublish = useCallback((next: MoveDraftAction | null) => {
    setActionState(next)
    if (draftPublishTimerRef.current !== null) {
      window.clearTimeout(draftPublishTimerRef.current)
    }
    draftPublishTimerRef.current = window.setTimeout(() => {
      draftPublishTimerRef.current = null
      onDraftUpdateRef.current?.(next)
    }, 200)
  }, [])

  useEffect(() => {
    return () => {
      if (draftPublishTimerRef.current !== null) {
        window.clearTimeout(draftPublishTimerRef.current)
      }
    }
  }, [])

  useEffect(() => {
    if (phase && isMovePhase(phase)) {
      setActionState(emptyMoveDraft(phase))
    } else {
      setActionState(null)
    }
    setSlots({})
    setSelectedStack(null)
    setCargoPick(null)
    setDestinationLayer('default')
  }, [phase, currentPower])

  // Drop or clamp selection when the live stack / remaining pool changes.
  useEffect(() => {
    if (!state || selectedStack === null || action === null) return
    const stack = stackAtSelection(state, selectedStack)
    if (!stack) {
      setSelectedStack(null)
      setCargoPick(null)
      return
    }
    if (destinationLayer === 'structure_airspace' && !gameConfig.unitCanStrategicBomb(stack.unit, gameConfig.sbrEscortsInterceptors)) {
      setDestinationLayer('default')
    }
    const remaining = remainingForStack(
      state,
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
    )
    if (remaining < 1) {
      const preferred: BoardLayer = destinationLayer === 'structure_airspace' ? 'structure_airspace' : 'default'
      const fallback: BoardLayer = preferred === 'structure_airspace' ? 'default' : 'structure_airspace'
      const primary =
        primaryStackDraft(
          action,
          slots,
          selectedStack.territoryId,
          selectedStack.stackIndex,
          preferred,
        ) ??
        primaryStackDraft(
          action,
          slots,
          selectedStack.territoryId,
          selectedStack.stackIndex,
          fallback,
        )
      const next = selectionAfterRemainingExhausted(selectedStack, primary)
      if (next === null) {
        setSelectedStack(null)
        return
      }
      if (next.selectedCount !== selectedStack.selectedCount) {
        setSelectedStack(next)
      }
      return
    }
    if (selectedStack.selectedCount > remaining) {
      setSelectedStack({ ...selectedStack, selectedCount: remaining })
    }
  }, [state, gameConfig, selectedStack, action, slots, destinationLayer])

  const selectStack = useCallback((next: SelectedStack | null) => {
    setCargoPick(null)
    setSelectedStack((prev) => {
      if (
        next &&
        prev &&
        prev.territoryId === next.territoryId &&
        prev.layer === next.layer &&
        prev.stackIndex === next.stackIndex
      ) {
        return null
      }
      return next
    })
  }, [])
  const onSetDestinationLayer = useCallback((layer: BoardLayer) => {
    setDestinationLayer(layer)
    setCargoPick(null)
  }, [])

  const adjustSelectedCount = useCallback((
    territoryId: TerritoryId,
    layer: BoardLayer,
    stackIndex: number,
    delta: number,
  ) => {
    if (!state || delta === 0 || action === null) return
    const stack = stacksAt(state, territoryId, layer)[stackIndex]
    if (!stack) return
    const probeSeed = searchUnitMove(territoryId, stack, [], 'default')
    const probeMoves = [...action.moves, probeSeed]
    if (
      !isMovableStack(
        queries,
        gameConfig,
        state,
        { territoryId, layer, stackIndex, selectedCount: 1 },
        probeMoves,
        probeMoves.length - 1,
      )
    ) {
      return
    }

    const max = remainingForStack(state, action, slots, territoryId, stackIndex)
    if (max < 1) return

    // Peel only — never select a different stack via count adjust (board wheel zooms instead).
    if (
      !selectedStack ||
      selectedStack.territoryId !== territoryId ||
      selectedStack.layer !== layer ||
      selectedStack.stackIndex !== stackIndex
    ) {
      return
    }
    const nextCount = Math.max(1, Math.min(max, selectedStack.selectedCount + delta))

    setSelectedStack({ territoryId, layer, stackIndex, selectedCount: nextCount })
  }, [state, gameConfig, selectedStack, action, slots])

  const setDestination = useCallback((
    origin: TerritoryId,
    stackIndex: number,
    stack: UnitStack,
    destination: TerritoryId | '',
  ) => {
    if (!state || action === null || !isMovePhase(state.phase)) return
    const orderLayer: BoardLayer =
      state.phase.kind === 'CombatMove' &&
      destinationLayer === 'structure_airspace' &&
      gameConfig.unitCanStrategicBomb(stack.unit, gameConfig.sbrEscortsInterceptors) &&
      !isCarrierStack(stack)
        ? 'structure_airspace'
        : 'default'
    const siblings = siblingLayerMoves(action, slots, origin, stackIndex, orderLayer)

    if (destination === '') {
      const next = removeDraftSlotsForStack(action, slots, origin, stackIndex)
      setLocalAction(next.action)
      setSlots(next.slots)
      setCargoPick(null)
      setSelectedStack((prev) =>
        applyRemainingSelection(prev, origin, stackIndex, stack.count),
      )
      return
    }

    const remaining = remainingForStack(state, action, slots, origin, stackIndex)
    const primary = primaryStackDraft(action, slots, origin, stackIndex, orderLayer)
    const disengaged = action.kind === 'CombatMove' ? action.disengaged_territories ?? [] : []

    if (isCarrierStack(stack)) {
      const existing = primary?.move
      const key = primary?.key ?? draftSlotKey(origin, stackIndex, destination, 'default')
      const tip = existing ? pathSeaTip(existing) : origin
      const carrier = existing ? carrierAfterPath(existing) : stack
      const selectedSame =
        selectedStack &&
        selectedStack.territoryId === origin &&
        selectedStack.layer === 'default' &&
        selectedStack.stackIndex === stackIndex
      const count =
        existing?.stack.count ??
        Math.max(
          1,
          selectedSame
            ? Math.min(selectedStack.selectedCount, remaining > 0 ? remaining : stack.count)
            : remaining > 0
              ? remaining
              : stack.count,
        )
      const seed = existing ?? emptyUnitMove(origin, stackWithCount(stack, count))
      const moves = [...siblings, seed]
      const selectedIndex = siblings.length
      const kind = classifyCarrierDestination(
        queries,
        state,
        moves,
        selectedIndex,
        destination,
        state.phase,
      )
      const keepSelected = (selectedCount: number) => {
        setSelectedStack({
          territoryId: origin,
          layer: 'default',
          stackIndex,
          selectedCount: Math.max(1, selectedCount),
        })
      }
      if (kind === 'load') {
        const candidates = loadCargoCandidates(queries, state, tip, destination, carrier, state.phase)
        setCargoPick({ landId: destination, candidates })
        keepSelected(count)
        return
      }
      if (kind === 'unload') {
        const move = appendUnloadToMove(seed, destination)
        const next = upsertDraftMove(action, slots, key, move)
        setLocalAction(next.action)
        setSlots(next.slots)
        setCargoPick(null)
        keepSelected(move.stack.count)
        return
      }
      if (kind === 'travel') {
        const travelStack = stackWithCount(stack, count)
        const base = { ...seed, stack: travelStack }
        const travelMoves = [...siblings, base]
        const graded = gradedMoveDestinations(
          queries,
          gameConfig,
          state,
          travelMoves,
          siblings.length,
          'default',
          disengaged,
        )
        const lookup = destinationGrade(graded, destination)
        if (!lookup || lookup.path.length === 0) return
        const move = appendGradedSuffix(base, lookup.path)
        const next = upsertDraftMove(action, slots, key, move)
        setLocalAction(next.action)
        setSlots(next.slots)
        setCargoPick(null)
        keepSelected(move.stack.count)
        return
      }
      return
    }

    const stackMoves = movesForStack(action, slots, origin, stackIndex, orderLayer)

    // Dropdown change with nothing left unassigned: retarget the sole draft on this destination layer.
    if (stackMoves.length === 1 && remaining === 0) {
      const only = stackMoves[0]!
      const onlyDest = unitMoveDestination(only.move)
      if (onlyDest !== null && onlyDest !== destination) {
        let next = removeDraftSlot(action, slots, only.key)
        const seed = searchUnitMove(origin, stackWithCount(stack, only.move.stack.count), [], orderLayer)
        const moves = [...siblings, seed]
        const move = draftMoveForDestination(
          queries,
          gameConfig,
          state,
          moves,
          siblings.length,
          destination,
          orderLayer,
          disengaged,
        )
        if (!move) return
        next = upsertDraftMove(
          next.action,
          next.slots,
          draftSlotKey(origin, stackIndex, destination, orderLayer),
          move,
        )
        setLocalAction(next.action)
        setSlots(next.slots)
        setCargoPick(null)
      }
      return
    }

    const selectedSame =
      selectedStack &&
      selectedStack.territoryId === origin &&
      selectedStack.layer === 'default' &&
      selectedStack.stackIndex === stackIndex
    const peel = selectedSame
      ? Math.min(selectedStack.selectedCount, remaining)
      : remaining
    if (peel < 1) return

    const key = draftSlotKey(origin, stackIndex, destination, orderLayer)
    const existingIndex = slots[key]
    const existingMove =
      existingIndex === undefined
        ? undefined
        : layerMoves(action, orderLayer)[existingIndex]
    const existingCount = existingMove?.stack.count ?? 0
    const count = existingCount + peel
    const seed = searchUnitMove(origin, stackWithCount(stack, count), [], orderLayer)
    const moves = [...siblings, seed]
    const move = draftMoveForDestination(
      queries,
      gameConfig,
      state,
      moves,
      siblings.length,
      destination,
      orderLayer,
      disengaged,
    )
    if (!move) return
    const next = upsertDraftMove(action, slots, key, move)
    setLocalAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)

    const nextRemaining = Math.max(
      0,
      stack.count - draftedCountForStack(next.action, next.slots, origin, stackIndex),
    )
    // Keep selection when the peel is exhausted so Incomplete destinations can be
    // extended from the tip (matches path-extension / selectionAfterRemainingExhausted).
    if (nextRemaining < 1) {
      setSelectedStack((prev) => {
        if (
          !prev ||
          prev.territoryId !== origin ||
          prev.layer !== 'default' ||
          prev.stackIndex !== stackIndex
        ) {
          return prev
        }
        return { ...prev, selectedCount: move.stack.count }
      })
    } else {
      setSelectedStack((prev) => applyRemainingSelection(prev, origin, stackIndex, nextRemaining))
    }
  }, [state, gameConfig, action, slots, selectedStack, destinationLayer])

  const queueToDestination = useCallback((destination: TerritoryId): boolean => {
    if (!state || selectedStack === null || action === null) {
      return false
    }
    if (!isMovePhase(state.phase)) return false
    const stack = stackAtSelection(state, selectedStack)
    if (!stack) return false

    const orderLayer: BoardLayer =
      state.phase.kind === 'CombatMove' &&
      destinationLayer === 'structure_airspace' &&
      gameConfig.unitCanStrategicBomb(stack.unit, gameConfig.sbrEscortsInterceptors) &&
      !isCarrierStack(stack)
        ? 'structure_airspace'
        : 'default'
    const siblings = siblingLayerMoves(
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
      orderLayer,
    )
    const probeSeed = searchUnitMove(selectedStack.territoryId, stack, [], orderLayer)
    const probeMoves = [...siblings, probeSeed]
    if (
      !isMovableStack(queries, gameConfig, state, selectedStack, probeMoves, siblings.length)
    ) {
      return false
    }

    const remaining = remainingForStack(
      state,
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
    )
    const disengaged = action.kind === 'CombatMove' ? action.disengaged_territories ?? [] : []

    if (isCarrierStack(stack)) {
      const primary = primaryStackDraft(
        action,
        slots,
        selectedStack.territoryId,
        selectedStack.stackIndex,
        'default',
      )
      const key = primary?.key ?? draftSlotKey(
        selectedStack.territoryId,
        selectedStack.stackIndex,
        destination,
        'default',
      )
      const base = baseMoveForSelection(state, selectedStack, primary?.move, remaining)
      if (!base) return false

      const tip = pathSeaTip(base)
      const carrier = carrierAfterPath(base)
      const moves = [...siblings, base]
      const selectedIndex = siblings.length
      const kind = classifyCarrierDestination(
        queries,
        state,
        moves,
        selectedIndex,
        destination,
        state.phase,
      )
      if (kind === 'load') {
        const candidates = loadCargoCandidates(queries, state, tip, destination, carrier, state.phase)
        if (candidates.length === 0) return false
        setCargoPick({ landId: destination, candidates })
        return true
      }
      if (kind === 'unload') {
        const move = appendUnloadToMove(base, destination)
        const next = upsertDraftMove(action, slots, key, move)
        setLocalAction(next.action)
        setSlots(next.slots)
        setCargoPick(null)
        setSelectedStack({
          ...selectedStack,
          selectedCount: move.stack.count,
        })
        return true
      }
      if (kind === 'travel') {
        const graded = gradedMoveDestinations(
          queries,
          gameConfig,
          state,
          moves,
          selectedIndex,
          'default',
          disengaged,
        )
        const lookup = destinationGrade(graded, destination)
        if (!lookup) return false
        const move = appendGradedSuffix(base, lookup.path)
        const next = upsertDraftMove(action, slots, key, move)
        setLocalAction(next.action)
        setSlots(next.slots)
        setCargoPick(null)
        setSelectedStack({
          ...selectedStack,
          selectedCount: move.stack.count,
        })
        return true
      }
      return false
    }

    // All units already drafted: extend the primary (possibly truncated) path from its tip.
    // When remaining > 0, fall through to peel so multi-destination drafts still work.
    if (remaining < 1) {
      const primary = primaryStackDraft(
        action,
        slots,
        selectedStack.territoryId,
        selectedStack.stackIndex,
        orderLayer,
      )
      if (!primary || primary.move.path.length === 0) {
        return false
      }
      const base = baseMoveForSelection(state, selectedStack, primary.move, remaining)
      if (!base) return false
      const moves = [...siblings, base]
      const graded = gradedMoveDestinations(
        queries,
        gameConfig,
        state,
        moves,
        siblings.length,
        orderLayer,
        disengaged,
      )
      const lookup = destinationGrade(graded, destination)
      if (!lookup || lookup.path.length === 0) {
        return false
      }
      const move = appendGradedSuffix(base, lookup.path)
      const newKey = draftSlotKey(
        selectedStack.territoryId,
        selectedStack.stackIndex,
        destination,
        orderLayer,
      )
      let next = { action, slots }
      if (primary.key !== newKey) {
        next = removeDraftSlot(next.action, next.slots, primary.key)
      }
      next = upsertDraftMove(next.action, next.slots, newKey, move)
      setLocalAction(next.action)
      setSlots(next.slots)
      setCargoPick(null)
      setSelectedStack({
        ...selectedStack,
        selectedCount: move.stack.count,
      })
      return true
    }

    // Fresh peel: ignore right-clicks outside graded destinations from origin.
    const legal = legalMoveDestinations(
      queries,
      gameConfig,
      state,
      probeMoves,
      siblings.length,
      orderLayer,
      disengaged,
    )
    if (!legal.includes(destination)) {
      return false
    }

    const key = draftSlotKey(
      selectedStack.territoryId,
      selectedStack.stackIndex,
      destination,
      orderLayer,
    )
    const existingIndex = slots[key]
    const existingMove =
      existingIndex === undefined
        ? undefined
        : layerMoves(action, orderLayer)[existingIndex]
    const existingCount = existingMove?.stack.count ?? 0

    const peel = Math.max(1, Math.min(selectedStack.selectedCount, remaining))
    const totalCount = existingCount + peel
    const peelSeed = searchUnitMove(
      selectedStack.territoryId,
      stackWithCount(stack, totalCount),
      [],
      orderLayer,
    )
    const peelMoves = [...siblings, peelSeed]
    const move = draftMoveForDestination(
      queries,
      gameConfig,
      state,
      peelMoves,
      siblings.length,
      destination,
      orderLayer,
      disengaged,
    )
    if (!move) return false

    const next = upsertDraftMove(action, slots, key, move)
    setLocalAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)

    const nextRemaining = Math.max(
      0,
      stack.count -
        draftedCountForStack(
          next.action,
          next.slots,
          selectedStack.territoryId,
          selectedStack.stackIndex,
        ),
    )
    // Always keep selection after a peel so NeedsContinuation tips stay extendable
    // (same as the path-extension branch / selectionAfterRemainingExhausted).
    if (nextRemaining < 1) {
      setSelectedStack({
        ...selectedStack,
        selectedCount: move.stack.count,
      })
    } else {
      setSelectedStack({
        ...selectedStack,
        selectedCount: nextRemaining,
      })
    }
    return true
  }, [state, gameConfig, selectedStack, action, slots, destinationLayer])

  const confirmCargoLoad = useCallback((counts: Record<string, number>): boolean => {
    if (!state || selectedStack === null || action === null || cargoPick === null) return false
    if (!isMovePhase(state.phase)) return false
    const remaining = remainingForStack(
      state,
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
    )
    const primary = primaryStackDraft(
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
      'default',
    )
    const key = primary?.key ?? draftSlotKey(
      selectedStack.territoryId,
      selectedStack.stackIndex,
      cargoPick.landId,
      'default',
    )
    const base = baseMoveForSelection(state, selectedStack, primary?.move, remaining)
    if (!base) return false
    const cargos: UnitStack[] = []
    cargoPick.candidates.forEach((candidate, index) => {
      const id = `${candidate.power}:${candidate.unit}:${candidate.moved ? 1 : 0}:${index}`
      const count = counts[id] ?? 0
      if (count > 0) {
        cargos.push({ ...candidate, count })
      }
    })
    const move = appendLoadsToMove(queries, base, cargoPick.landId, cargos)
    if (!move) return false
    const next = upsertDraftMove(action, slots, key, move)
    setLocalAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)
    setSelectedStack({
      ...selectedStack,
      selectedCount: move.stack.count,
    })
    return true
  }, [state, selectedStack, action, slots, cargoPick])

  const cancelCargoPick = useCallback(() => {
    setCargoPick(null)
  }, [])

  const beginLoadAt = useCallback((landId: TerritoryId): boolean => {
    if (!state || selectedStack === null || !isMovePhase(state.phase)) return false
    const stack = stackAtSelection(state, selectedStack)
    if (!stack || !isCarrierStack(stack) || action === null) return false
    const remaining = remainingForStack(
      state,
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
    )
    const primary = primaryStackDraft(
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
      'default',
    )
    const base = baseMoveForSelection(state, selectedStack, primary?.move, remaining)
    if (!base) return false
    const tip = pathSeaTip(base)
    const carrier = carrierAfterPath(base)
    const candidates = loadCargoCandidates(queries, state, tip, landId, carrier, state.phase)
    if (candidates.length === 0) return false
    setCargoPick({ landId, candidates })
    return true
  }, [state, selectedStack, action, slots])

  const unloadAt = useCallback((landId: TerritoryId): boolean => {
    if (!state || selectedStack === null || action === null || !isMovePhase(state.phase)) {
      return false
    }
    const remaining = remainingForStack(
      state,
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
    )
    const primary = primaryStackDraft(
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
      'default',
    )
    const key = primary?.key ?? draftSlotKey(
      selectedStack.territoryId,
      selectedStack.stackIndex,
      landId,
      'default',
    )
    const base = baseMoveForSelection(state, selectedStack, primary?.move, remaining)
    if (!base) return false
    const siblings = siblingLayerMoves(
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
      'default',
    )
    const moves = [...siblings, base]
    if (!carrierUnloadLands(queries, state, moves, siblings.length, state.phase).includes(landId)) {
      return false
    }
    const move = appendUnloadToMove(base, landId)
    const next = upsertDraftMove(action, slots, key, move)
    setLocalAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)
    setSelectedStack({
      ...selectedStack,
      selectedCount: move.stack.count,
    })
    return true
  }, [state, selectedStack, action, slots])

  const truncateDraftMovesAt = useCallback((keys: readonly DraftSlotKey[], pathIndex: number) => {
    if (action === null || keys.length === 0) return
    let next = { action, slots }
    for (const key of keys) {
      const index = next.slots[key]
      if (index === undefined) continue
      const parsed = parseDraftSlotKey(key)
      const destinationLayer = parsed?.destinationLayer ?? 'default'
      const existing = layerMoves(next.action, destinationLayer)[index]
      if (!existing) continue
      const truncated = truncateMovePathAt(existing, pathIndex)
      if (!truncated) {
        next = removeDraftSlot(next.action, next.slots, key)
      } else {
        next = upsertDraftMove(next.action, next.slots, key, truncated)
      }
    }
    setLocalAction(next.action)
    setSlots(next.slots)
  }, [action, slots])

  const truncateDraftMoveAt = useCallback(
    (key: DraftSlotKey, pathIndex: number) => {
      truncateDraftMovesAt([key], pathIndex)
    },
    [truncateDraftMovesAt],
  )

  const removeLastStep = useCallback((key: DraftSlotKey) => {
    if (action === null) return
    const index = slots[key]
    if (index === undefined) return
    const parsed = parseDraftSlotKey(key)
    const destinationLayer = parsed?.destinationLayer ?? 'default'
    const existing = layerMoves(action, destinationLayer)[index]
    if (!existing || existing.path.length === 0) return
    truncateDraftMovesAt([key], existing.path.length - 1)
  }, [action, slots, truncateDraftMovesAt])

  /** Change how many units from the origin stack are on this draft path (min 1). */
  const adjustDraftMoveCount = useCallback((key: DraftSlotKey, delta: number) => {
    if (!state || action === null || delta === 0) return
    const parsed = parseDraftSlotKey(key)
    if (!parsed) return
    const index = slots[key]
    if (index === undefined) return
    const existing = layerMoves(action, parsed.destinationLayer)[index]
    if (!existing) return
    const stack = stacksAt(state, parsed.origin)[parsed.stackIndex]
    if (!stack) return
    const remaining = remainingForStack(
      state,
      action,
      slots,
      parsed.origin,
      parsed.stackIndex,
    )
    const max = existing.stack.count + remaining
    const nextCount = Math.max(1, Math.min(max, existing.stack.count + delta))
    if (nextCount === existing.stack.count) return
    const move = { ...existing, stack: stackWithCount(stack, nextCount) }
    const next = upsertDraftMove(action, slots, key, move)
    setLocalActionDebouncedPublish(next.action)
    setSlots(next.slots)
    setSelectedStack((prev) => {
      if (
        !prev ||
        prev.territoryId !== parsed.origin ||
        prev.layer !== 'default' ||
        prev.stackIndex !== parsed.stackIndex
      ) {
        return prev
      }
      const nextRemaining = Math.max(
        0,
        stack.count -
          draftedCountForStack(next.action, next.slots, parsed.origin, parsed.stackIndex),
      )
      const nextSelected =
        nextRemaining < 1
          ? nextCount
          : Math.min(Math.max(1, prev.selectedCount), nextRemaining)
      if (nextSelected === prev.selectedCount) return prev
      return { ...prev, selectedCount: nextSelected }
    })
  }, [state, action, slots, setLocalActionDebouncedPublish])

  const removeDraftMoves = useCallback((keys: readonly DraftSlotKey[]) => {
    if (action === null || keys.length === 0) return
    let next = { action, slots }
    for (const key of keys) {
      next = removeDraftSlot(next.action, next.slots, key)
    }
    setLocalAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)

    if (!state) return
    setSelectedStack((prev) => {
      if (!prev || prev.layer !== 'default') return prev
      const touched = keys.some((key) => {
        const parsed = parseDraftSlotKey(key)
        return (
          parsed !== null &&
          parsed.origin === prev.territoryId &&
          parsed.stackIndex === prev.stackIndex
        )
      })
      if (!touched) return prev
      const stack = stacksAt(state, prev.territoryId)[prev.stackIndex]
      if (!stack) return null
      const nextRemaining = Math.max(
        0,
        stack.count - draftedCountForStack(next.action, next.slots, prev.territoryId, prev.stackIndex),
      )
      if (nextRemaining < 1) return null
      return { ...prev, selectedCount: Math.min(prev.selectedCount, nextRemaining) }
    })
  }, [action, slots, state])

  const removeDraftMove = useCallback(
    (key: DraftSlotKey) => {
      removeDraftMoves([key])
    },
    [removeDraftMoves],
  )

  const clearDraft = useCallback(() => {
    if (phase && isMovePhase(phase)) {
      setLocalAction(emptyMoveDraft(phase))
    } else {
      setLocalAction(null)
    }
    setSlots({})
    setCargoPick(null)
    setDestinationLayer('default')
  }, [phase])

  /** Multi-client hydrate from an inbound move Draft (or clear when null). No emit. */
  const replaceDraft = useCallback(
    (next: MoveDraftAction | null) => {
      if (!state || !phase || !isMovePhase(phase)) return
      if (next === null) {
        setActionState(emptyMoveDraft(phase))
        setSlots({})
        setCargoPick(null)
        setSelectedStack(null)
        return
      }
      if (!moveDraftMatchesPhase(phase, next)) return
      const nextSlots = slotsFromMoveDraft(state, next)
      setActionState(next)
      setSlots(nextSlots)
      setCargoPick(null)
      // Preserve selection across hydrate so Incomplete tips stay extendable after a local
      // queue (or a missed own-echo filter). Clear only when the stack has no draft left.
      setSelectedStack((prev) => {
        if (!prev || prev.layer !== 'default') return null
        const remaining = remainingForStack(
          state,
          next,
          nextSlots,
          prev.territoryId,
          prev.stackIndex,
        )
        if (remaining >= 1) {
          return {
            ...prev,
            selectedCount: Math.min(Math.max(1, prev.selectedCount), remaining),
          }
        }
        const preferred: BoardLayer =
          destinationLayer === 'structure_airspace' ? 'structure_airspace' : 'default'
        const fallback: BoardLayer =
          preferred === 'structure_airspace' ? 'default' : 'structure_airspace'
        const primary =
          primaryStackDraft(next, nextSlots, prev.territoryId, prev.stackIndex, preferred) ??
          primaryStackDraft(next, nextSlots, prev.territoryId, prev.stackIndex, fallback)
        return selectionAfterRemainingExhausted(prev, primary)
      })
    },
    [state, phase, destinationLayer],
  )

  const draftedByStack = useMemo(() => {
    const map = new Map<StackDraftKey, number>()
    if (action === null) return map
    for (const [key, index] of Object.entries(slots) as [DraftSlotKey, number][]) {
      const parsed = parseDraftSlotKey(key)
      if (!parsed) continue
      const move = layerMoves(action, parsed.destinationLayer)[index]
      if (!move) continue
      const stackKey = `${parsed.origin}:${parsed.stackIndex}` as StackDraftKey
      map.set(stackKey, (map.get(stackKey) ?? 0) + move.stack.count)
    }
    return map
  }, [action, slots])

  const draftKeys = useMemo(
    () => new Set(draftedByStack.keys()),
    [draftedByStack],
  )

  const draftMoves = useMemo((): UnitMove[] => {
    if (action === null) return []
    return (Object.entries(slots) as [DraftSlotKey, number][])
      .map(([key, index]) => {
        const parsed = parseDraftSlotKey(key)
        if (!parsed) return null
        return layerMoves(action, parsed.destinationLayer)[index] ?? null
      })
      .filter((move): move is UnitMove => move !== null)
  }, [action, slots])

  /**
   * Path/slot identity for movability probes — ignores stack counts so peel ±1 on a
   * queue chip does not re-run WASM graded destinations for every board stack.
   */
  const draftMovabilityKey = useMemo(() => {
    if (action === null) return ''
    return (Object.entries(slots) as [DraftSlotKey, number][])
      .map(([key, index]) => {
        const parsed = parseDraftSlotKey(key)
        const move = parsed
          ? layerMoves(action, parsed.destinationLayer)[index]
          : undefined
        if (!move) return key
        const pathKey = move.path.map((step) => `${step.kind}:${step.territory}`).join('/')
        return `${key}:${pathKey}:${move.destination_layer ?? 'default'}`
      })
      .sort()
      .join('|')
  }, [action, slots])

  const draftMovesRef = useRef(draftMoves)
  draftMovesRef.current = draftMoves

  /**
   * Stacks the active power may still plan moves for. Computed once per state/draft
   * path change — token sync must not re-run WASM legal destinations per chip per paint.
   * Count-only draft tweaks reuse the prior set (see `draftMovabilityKey`).
   */
  const movableStackKeys = useMemo(() => {
    const keys = new Set<StackDraftKey>()
    if (!state || !isMovePhase(state.phase)) {
      return keys
    }
    const currentDraftMoves = draftMovesRef.current
    for (const [tidStr, stacks] of Object.entries(state.board.default)) {
      const territoryId = Number(tidStr)
      if (!Number.isFinite(territoryId)) continue
      stacks.forEach((stack, stackIndex) => {
        const selected = {
          territoryId: territoryId as TerritoryId,
          layer: 'default' as BoardLayer,
          stackIndex,
          selectedCount: 1,
        }
        const seed = searchUnitMove(territoryId as TerritoryId, stack, [], 'default')
        const moves = [...currentDraftMoves, seed]
        if (
          isMovableStack(
            queries,
            gameConfig,
            state,
            selected,
            moves,
            currentDraftMoves.length,
          )
        ) {
          keys.add(stackDraftKey(territoryId as TerritoryId, stackIndex))
        }
      })
    }
    return keys
  }, [state, draftMovabilityKey, queries, gameConfig])

  const draftEntries = useMemo(() => {
    if (action === null) {
      return [] as { key: DraftSlotKey; move: UnitMove }[]
    }
    return (Object.entries(slots) as [DraftSlotKey, number][])
      .map(([key, index]) => {
        const parsed = parseDraftSlotKey(key)
        if (!parsed) return null
        const move = layerMoves(action, parsed.destinationLayer)[index]
        return move ? { key, move } : null
      })
      .filter((entry): entry is { key: DraftSlotKey; move: UnitMove } => entry !== null)
  }, [action, slots])

  const moveForSlot = useCallback((key: DraftSlotKey): UnitMove | undefined => {
    if (action === null) return undefined
    const index = slots[key]
    if (index === undefined) return undefined
    const parsed = parseDraftSlotKey(key)
    return layerMoves(action, parsed?.destinationLayer ?? 'default')[index]
  }, [action, slots])

  const selectedDraftMove = useMemo(() => {
    if (!selectedStack || action === null) return undefined
    return primaryStackDraft(
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
      destinationLayer,
    )?.move
  }, [selectedStack, action, slots, destinationLayer])

  const gradedBatchForSelected = useMemo((): {
    moves: UnitMove[]
    selectedIndex: number
  } => {
    if (!selectedStack || action === null || !state) {
      return { moves: [], selectedIndex: 0 }
    }
    return gradedBatchForSelection(
      state,
      action,
      slots,
      selectedStack,
      destinationLayer,
    )
  }, [selectedStack, action, slots, destinationLayer, state])

  const draftDisengaged = useMemo((): TerritoryId[] => {
    if (action?.kind !== 'CombatMove') return []
    return action.disengaged_territories ?? []
  }, [action])

  const draftMoveGrades = useMemo(() => {
    if (!state || action === null || !isMovePhase(state.phase)) return []
    // Path identity (`draftMovabilityKey`) — count-only peels keep prior grades.
    return gradeDraftMoves(queries, state, draftMovesRef.current, draftDisengaged)
  }, [queries, state, action, draftMovabilityKey, draftDisengaged])

  const allDraftMovesOk = useMemo(
    () => draftMoveGrades.every(({ grade }) => grade.error === null),
    [draftMoveGrades],
  )

  const remainingCount = useCallback((
    origin: TerritoryId,
    stackIndex: number,
  ): number => {
    if (!state || action === null) {
      const stack = state ? stacksAt(state, origin)[stackIndex] : undefined
      return stack ? stack.count : 0
    }
    return remainingForStack(state, action, slots, origin, stackIndex)
  }, [state, action, slots])

  const destinationsForStack = useCallback((
    origin: TerritoryId,
    stackIndex: number,
    destinationLayer?: BoardLayer,
  ): TerritoryId[] => {
    if (action === null) return []
    const dests: TerritoryId[] = []
    for (const { move } of movesForStack(action, slots, origin, stackIndex, destinationLayer)) {
      const dest = unitMoveDestination(move)
      if (dest !== null) dests.push(dest)
    }
    return dests
  }, [action, slots])

  return {
    draft: action,
    draftMoves,
    draftEntries,
    draftKeys,
    draftedByStack,
    movableStackKeys,
    slots,
    moveForSlot,
    remainingCount,
    destinationsForStack,
    selectedStack,
    selectedDraftMove,
    gradedBatchForSelected,
    draftDisengaged,
    draftMoveGrades,
    allDraftMovesOk,
    cargoPick,
    destinationLayer,
    setDestinationLayer: onSetDestinationLayer,
    selectStack,
    setSelectedStack,
    adjustSelectedCount,
    adjustDraftMoveCount,
    setDestination,
    queueToDestination,
    confirmCargoLoad,
    cancelCargoPick,
    beginLoadAt,
    unloadAt,
    removeLastStep,
    truncateDraftMoveAt,
    truncateDraftMovesAt,
    removeDraftMove,
    removeDraftMoves,
    clearDraft,
    replaceDraft,
  }
}

export {
  carrierAfterPath,
  carrierLoadLands,
  carrierTravelLands,
  carrierUnloadLands,
  isCarrierStack,
  canSelectStackAfterDraft,
  stackDraftDisplayCount,
  pathSeaTip,
} from './movePath'
