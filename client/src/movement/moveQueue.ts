import { useCallback, useEffect, useMemo, useState } from 'react'
import type {
  BoardLayer,
  GameState,
  PhaseAction,
  TerritoryId,
  UnitMove,
  UnitStack,
} from '../api/types'
import { stackCount } from '../board/catalog'
import {
  legalTravelDestinations,
  type MovePhase,
} from '../engine'
import {
  appendLoadsToMove,
  appendTravelToMove,
  appendUnloadToMove,
  carrierAfterPath,
  carrierLoadLands,
  carrierTravelLands,
  carrierUnloadLands,
  classifyCarrierDestination,
  describeUnitMovePath,
  emptyUnitMove,
  isCarrierStack,
  loadCargoCandidates,
  pathHasTransportStep,
  pathSeaTip,
  popLastMoveStep,
  replaceTravelMove,
} from './movePath'

export type { MovePhase }

export type SelectedStack = {
  territoryId: TerritoryId
  layer: BoardLayer
  stackIndex: number
  selectedCount: number
}

/** UI key tying a board stack slot to an entry in the draft PhaseAction. */
export type DraftSlotKey = `${TerritoryId}:${number}`

export type MoveDraftAction =
  | Extract<PhaseAction, { kind: 'CombatMove' }>
  | Extract<PhaseAction, { kind: 'NoncombatMove' }>

export type CargoPickState = {
  landId: TerritoryId
  candidates: UnitStack[]
}

export function isMovePhase(phase: GameState['phase']): phase is MovePhase {
  return phase === 'CombatMove' || phase === 'NoncombatMove'
}

export function draftSlotKey(origin: TerritoryId, stackIndex: number): DraftSlotKey {
  return `${origin}:${stackIndex}`
}

export function emptyMoveDraft(phase: MovePhase): MoveDraftAction {
  if (phase === 'CombatMove') {
    return { kind: 'CombatMove', moves: [], strategic_bombing_moves: [] }
  }
  return { kind: 'NoncombatMove', moves: [] }
}

export const BOARD_LAYERS: readonly BoardLayer[] = [
  'default',
  'beaches',
  'structure_airspace',
  'submerged',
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
export function isMovableStack(state: GameState, selected: SelectedStack): boolean {
  if (selected.layer !== 'default') return false
  if (!isMovePhase(state.phase)) return false
  const stack = stackAtSelection(state, selected)
  if (stack === undefined || stack.power !== state.current_power) return false
  if (state.phase === 'NoncombatMove' && stack.moved === true && stack.abilities?.fuel == null) {
    return false
  }
  // Skip stacks with nowhere legal to go (e.g. inland/friendly in Combat Move, AAA).
  return legalMoveDestinations(state, selected.territoryId, stack).length > 0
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

export function describeUnitMove(move: UnitMove): string {
  return describeUnitMovePath(move)
}

/** Combined travel / load / unload destinations from the draft tip (or origin). */
export function legalMoveDestinations(
  state: GameState,
  origin: TerritoryId,
  stack: UnitStack,
  existing?: UnitMove | null,
): TerritoryId[] {
  if (!isMovePhase(state.phase)) return []
  if (existing && existing.path.length > 0) {
    const tip = pathSeaTip(existing)
    const carrier = carrierAfterPath(existing)
    const travel = carrierTravelLands(state, existing, state.phase)
    if (!isCarrierStack(stack)) return travel
    const loads = carrierLoadLands(state, tip, carrier, state.phase)
    const unloads = carrierUnloadLands(state, tip, carrier, state.phase)
    return [...new Set([...travel, ...loads, ...unloads])]
  }
  const travel = legalTravelDestinations(state, origin, stack, state.phase)
  if (!isCarrierStack(stack)) return travel
  const loads = carrierLoadLands(state, origin, stack, state.phase)
  const unloads = carrierUnloadLands(state, origin, stack, state.phase)
  return [...new Set([...travel, ...loads, ...unloads])]
}

/** Build a wire UnitMove from an engine path that includes `origin`. */
export function unitMoveFromTravelPath(
  origin: TerritoryId,
  pathIncludingOrigin: TerritoryId[],
  stack: UnitStack,
): UnitMove | null {
  if (pathIncludingOrigin.length < 2 || pathIncludingOrigin[0] !== origin) return null
  const hops = pathIncludingOrigin.slice(1)
  if (hops.length === 0) return null
  return {
    origin,
    path: hops.map((territory) => ({ kind: 'Travel' as const, territory })),
    stack,
  }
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
  const moves = [...action.moves]
  const existing = slots[key]
  const nextSlots = { ...slots }
  if (existing !== undefined) {
    moves[existing] = move
  } else {
    nextSlots[key] = moves.length
    moves.push(move)
  }
  return {
    action: { ...action, moves },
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
  const moves = action.moves.filter((_, i) => i !== index)
  const nextSlots: Record<DraftSlotKey, number> = {}
  for (const [slotKey, slotIndex] of Object.entries(slots) as [DraftSlotKey, number][]) {
    if (slotKey === key) continue
    nextSlots[slotKey] = slotIndex > index ? slotIndex - 1 : slotIndex
  }
  return { action: { ...action, moves }, slots: nextSlots }
}

function draftMoveForDestination(
  state: GameState,
  origin: TerritoryId,
  stack: UnitStack,
  destination: TerritoryId,
): UnitMove | null {
  if (!isMovePhase(state.phase) || destination === origin) return null
  return replaceTravelMove(state, origin, stack, destination, state.phase)
}

function baseMoveForSelection(
  state: GameState,
  selected: SelectedStack,
  existing: UnitMove | undefined,
): UnitMove | null {
  const stack = stackAtSelection(state, selected)
  if (!stack) return null
  const count = Math.max(1, Math.min(selected.selectedCount, stackCount(stack)))
  const moveStack = stackWithCount(stack, count)
  if (existing) {
    return { ...existing, stack: moveStack }
  }
  return emptyUnitMove(selected.territoryId, moveStack)
}

export function useMoveDraft(state: GameState | null) {
  const phase = state?.phase
  const currentPower = state?.current_power
  const [action, setAction] = useState<MoveDraftAction | null>(null)
  const [slots, setSlots] = useState<Record<DraftSlotKey, number>>({})
  const [selectedStack, setSelectedStack] = useState<SelectedStack | null>(null)
  const [cargoPick, setCargoPick] = useState<CargoPickState | null>(null)

  useEffect(() => {
    if (phase && isMovePhase(phase)) {
      setAction(emptyMoveDraft(phase))
    } else {
      setAction(null)
    }
    setSlots({})
    setSelectedStack(null)
    setCargoPick(null)
  }, [phase, currentPower])

  useEffect(() => {
    if (!state || selectedStack === null) return
    const stack = stackAtSelection(state, selectedStack)
    if (!stack) {
      setSelectedStack(null)
      setCargoPick(null)
      return
    }
    const max = stackCount(stack)
    if (selectedStack.selectedCount > max) {
      setSelectedStack({ ...selectedStack, selectedCount: max })
    }
  }, [state, selectedStack])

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

  const adjustSelectedCount = useCallback((
    territoryId: TerritoryId,
    layer: BoardLayer,
    stackIndex: number,
    delta: number,
  ) => {
    if (!state || delta === 0 || action === null) return
    const stack = stacksAt(state, territoryId, layer)[stackIndex]
    if (
      !stack ||
      !isMovableStack(state, { territoryId, layer, stackIndex, selectedCount: 1 })
    ) {
      return
    }

    const max = stackCount(stack)
    const same =
      selectedStack &&
      selectedStack.territoryId === territoryId &&
      selectedStack.layer === layer &&
      selectedStack.stackIndex === stackIndex
    const base = same ? selectedStack.selectedCount : max
    const nextCount = Math.max(1, Math.min(max, base + delta))

    setSelectedStack({ territoryId, layer, stackIndex, selectedCount: nextCount })

    const key = draftSlotKey(territoryId, stackIndex)
    const index = slots[key]
    if (index === undefined) return
    const existing = action.moves[index]
    if (!existing || existing.stack.count === nextCount) return
    const moves = [...action.moves]
    moves[index] = {
      ...existing,
      stack: stackWithCount(existing.stack, nextCount),
    }
    setAction({ ...action, moves })
  }, [state, selectedStack, action, slots])

  const setDestination = useCallback((
    origin: TerritoryId,
    stackIndex: number,
    stack: UnitStack,
    destination: TerritoryId | '',
  ) => {
    if (!state || action === null || !isMovePhase(state.phase)) return
    const key = draftSlotKey(origin, stackIndex)
    if (destination === '') {
      const next = removeDraftSlot(action, slots, key)
      setAction(next.action)
      setSlots(next.slots)
      setCargoPick(null)
      return
    }
    const existing = slots[key] !== undefined ? action.moves[slots[key]!] : undefined

    if (isCarrierStack(stack)) {
      const tip = existing ? pathSeaTip(existing) : origin
      const carrier = existing ? carrierAfterPath(existing) : stack
      const kind = classifyCarrierDestination(state, tip, carrier, destination, state.phase)
      if (kind === 'load') {
        const candidates = loadCargoCandidates(state, tip, destination, carrier, state.phase)
        setCargoPick({ landId: destination, candidates })
        setSelectedStack({
          territoryId: origin,
          layer: 'default',
          stackIndex,
          selectedCount: stack.count,
        })
        return
      }
      if (kind === 'unload') {
        const base = existing ?? emptyUnitMove(origin, stack)
        const move = appendUnloadToMove(base, destination)
        const next = upsertDraftMove(action, slots, key, move)
        setAction(next.action)
        setSlots(next.slots)
        setCargoPick(null)
        return
      }
      if (kind === 'travel' && existing && pathHasTransportStep(existing)) {
        const move = appendTravelToMove(state, existing, destination, state.phase)
        if (!move) return
        const next = upsertDraftMove(action, slots, key, move)
        setAction(next.action)
        setSlots(next.slots)
        setCargoPick(null)
        return
      }
    }

    const move = draftMoveForDestination(state, origin, stack, destination)
    if (!move) return
    const next = upsertDraftMove(action, slots, key, move)
    setAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)
  }, [state, action, slots])

  const queueToDestination = useCallback((destination: TerritoryId): boolean => {
    if (!state || selectedStack === null || action === null) return false
    if (!isMovableStack(state, selectedStack)) return false
    if (!isMovePhase(state.phase)) return false
    const stack = stackAtSelection(state, selectedStack)
    if (!stack) return false
    const key = draftSlotKey(selectedStack.territoryId, selectedStack.stackIndex)
    const existing = slots[key] !== undefined ? action.moves[slots[key]!] : undefined
    const base = baseMoveForSelection(state, selectedStack, existing)
    if (!base) return false

    if (isCarrierStack(stack)) {
      const tip = pathSeaTip(base)
      const carrier = carrierAfterPath(base)
      const kind = classifyCarrierDestination(state, tip, carrier, destination, state.phase)
      if (kind === 'load') {
        const candidates = loadCargoCandidates(state, tip, destination, carrier, state.phase)
        if (candidates.length === 0) return false
        setCargoPick({ landId: destination, candidates })
        return true
      }
      if (kind === 'unload') {
        const move = appendUnloadToMove(base, destination)
        const next = upsertDraftMove(action, slots, key, move)
        setAction(next.action)
        setSlots(next.slots)
        setCargoPick(null)
        return true
      }
      if (kind === 'travel') {
        let move: UnitMove | null
        if (existing && pathHasTransportStep(existing)) {
          move = appendTravelToMove(state, base, destination, state.phase)
        } else if (existing && existing.path.length > 0 && !pathHasTransportStep(existing)) {
          move = replaceTravelMove(
            state,
            selectedStack.territoryId,
            base.stack,
            destination,
            state.phase,
          )
        } else {
          move = appendTravelToMove(state, base, destination, state.phase)
            ?? replaceTravelMove(
              state,
              selectedStack.territoryId,
              base.stack,
              destination,
              state.phase,
            )
        }
        if (!move) return false
        const next = upsertDraftMove(action, slots, key, move)
        setAction(next.action)
        setSlots(next.slots)
        setCargoPick(null)
        return true
      }
      return false
    }

    const move = draftMoveForDestination(
      state,
      selectedStack.territoryId,
      base.stack,
      destination,
    )
    if (!move) return false
    const next = upsertDraftMove(action, slots, key, move)
    setAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)
    return true
  }, [state, selectedStack, action, slots])

  const confirmCargoLoad = useCallback((counts: Record<string, number>): boolean => {
    if (!state || selectedStack === null || action === null || cargoPick === null) return false
    if (!isMovePhase(state.phase)) return false
    const key = draftSlotKey(selectedStack.territoryId, selectedStack.stackIndex)
    const existing = slots[key] !== undefined ? action.moves[slots[key]!] : undefined
    const base = baseMoveForSelection(state, selectedStack, existing)
    if (!base) return false
    const cargos: UnitStack[] = []
    cargoPick.candidates.forEach((candidate, index) => {
      const id = `${candidate.power}:${candidate.unit}:${candidate.moved ? 1 : 0}:${index}`
      const count = counts[id] ?? 0
      if (count > 0) {
        cargos.push({ ...candidate, count })
      }
    })
    const move = appendLoadsToMove(base, cargoPick.landId, cargos)
    if (!move) return false
    const next = upsertDraftMove(action, slots, key, move)
    setAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)
    return true
  }, [state, selectedStack, action, slots, cargoPick])

  const cancelCargoPick = useCallback(() => {
    setCargoPick(null)
  }, [])

  const beginLoadAt = useCallback((landId: TerritoryId): boolean => {
    if (!state || selectedStack === null || !isMovePhase(state.phase)) return false
    const stack = stackAtSelection(state, selectedStack)
    if (!stack || !isCarrierStack(stack)) return false
    const key = draftSlotKey(selectedStack.territoryId, selectedStack.stackIndex)
    const existing = action && slots[key] !== undefined ? action.moves[slots[key]!] : undefined
    const base = baseMoveForSelection(state, selectedStack, existing)
    if (!base) return false
    const tip = pathSeaTip(base)
    const carrier = carrierAfterPath(base)
    const candidates = loadCargoCandidates(state, tip, landId, carrier, state.phase)
    if (candidates.length === 0) return false
    setCargoPick({ landId, candidates })
    return true
  }, [state, selectedStack, action, slots])

  const unloadAt = useCallback((landId: TerritoryId): boolean => {
    if (!state || selectedStack === null || action === null || !isMovePhase(state.phase)) {
      return false
    }
    const key = draftSlotKey(selectedStack.territoryId, selectedStack.stackIndex)
    const existing = slots[key] !== undefined ? action.moves[slots[key]!] : undefined
    const base = baseMoveForSelection(state, selectedStack, existing)
    if (!base) return false
    const tip = pathSeaTip(base)
    const carrier = carrierAfterPath(base)
    if (!carrierUnloadLands(state, tip, carrier, state.phase).includes(landId)) return false
    const move = appendUnloadToMove(base, landId)
    const next = upsertDraftMove(action, slots, key, move)
    setAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)
    return true
  }, [state, selectedStack, action, slots])

  const removeLastStep = useCallback((key: DraftSlotKey) => {
    if (action === null) return
    const index = slots[key]
    if (index === undefined) return
    const existing = action.moves[index]
    if (!existing) return
    const popped = popLastMoveStep(existing)
    if (!popped) {
      const next = removeDraftSlot(action, slots, key)
      setAction(next.action)
      setSlots(next.slots)
      return
    }
    const next = upsertDraftMove(action, slots, key, popped)
    setAction(next.action)
    setSlots(next.slots)
  }, [action, slots])

  const removeDraftMove = useCallback((key: DraftSlotKey) => {
    if (action === null) return
    const next = removeDraftSlot(action, slots, key)
    setAction(next.action)
    setSlots(next.slots)
    setCargoPick(null)
  }, [action, slots])

  const clearDraft = useCallback(() => {
    if (phase && isMovePhase(phase)) {
      setAction(emptyMoveDraft(phase))
    } else {
      setAction(null)
    }
    setSlots({})
    setCargoPick(null)
  }, [phase])

  const draftKeys = useMemo(
    () => new Set(Object.keys(slots) as DraftSlotKey[]),
    [slots],
  )

  const draftMoves = action?.moves ?? []

  const draftEntries = useMemo(() => {
    if (action === null) return [] as { key: DraftSlotKey; move: UnitMove }[]
    return (Object.entries(slots) as [DraftSlotKey, number][])
      .map(([key, index]) => {
        const move = action.moves[index]
        return move ? { key, move } : null
      })
      .filter((entry): entry is { key: DraftSlotKey; move: UnitMove } => entry !== null)
  }, [action, slots])

  const moveForSlot = useCallback((key: DraftSlotKey): UnitMove | undefined => {
    if (action === null) return undefined
    const index = slots[key]
    if (index === undefined) return undefined
    return action.moves[index]
  }, [action, slots])

  const selectedDraftMove = useMemo(() => {
    if (!selectedStack || action === null) return undefined
    const key = draftSlotKey(selectedStack.territoryId, selectedStack.stackIndex)
    return moveForSlot(key)
  }, [selectedStack, action, moveForSlot])

  return {
    draft: action,
    draftMoves,
    draftEntries,
    draftKeys,
    slots,
    moveForSlot,
    selectedStack,
    selectedDraftMove,
    cargoPick,
    selectStack,
    setSelectedStack,
    adjustSelectedCount,
    setDestination,
    queueToDestination,
    confirmCargoLoad,
    cancelCargoPick,
    beginLoadAt,
    unloadAt,
    removeLastStep,
    removeDraftMove,
    clearDraft,
  }
}

export {
  carrierAfterPath,
  carrierLoadLands,
  carrierTravelLands,
  carrierUnloadLands,
  isCarrierStack,
  pathSeaTip,
} from './movePath'
