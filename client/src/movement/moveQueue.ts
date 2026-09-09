import { useCallback, useEffect, useMemo, useState } from 'react'
import type {
  BoardLayer,
  GameState,
  PhaseAction,
  TerritoryId,
  UnitMove,
  UnitStack,
} from '../api/types'
import { describeTerritory, formatStack, stackCount } from '../board/catalog'
import {
  legalTravelDestinations,
  shortestTravelPath,
  type MovePhase,
} from '../engine'

export type { MovePhase }

export type SelectedStack = {
  territoryId: TerritoryId
  layer: BoardLayer
  stackIndex: number
  selectedCount: number
}

/** Board stack identity for queued styling / remaining counts. */
export type StackDraftKey = `${TerritoryId}:${number}`

/** One draft move: origin stack slot + destination. */
export type DraftSlotKey = `${TerritoryId}:${number}:${TerritoryId}`

export type MoveDraftAction =
  | Extract<PhaseAction, { kind: 'CombatMove' }>
  | Extract<PhaseAction, { kind: 'NoncombatMove' }>

export function isMovePhase(phase: GameState['phase']): phase is MovePhase {
  return phase === 'CombatMove' || phase === 'NoncombatMove'
}

export function stackDraftKey(origin: TerritoryId, stackIndex: number): StackDraftKey {
  return `${origin}:${stackIndex}`
}

export function draftSlotKey(
  origin: TerritoryId,
  stackIndex: number,
  destination: TerritoryId,
): DraftSlotKey {
  return `${origin}:${stackIndex}:${destination}`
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
  // Land/sea units that already combat-moved cannot noncombat-move; aircraft use fuel.
  if (state.phase === 'NoncombatMove' && stack.moved === true && stack.abilities?.fuel == null) {
    return false
  }
  return true
}

/** Destination territory of a Travel-only UnitMove (last Travel step). */
export function unitMoveDestination(move: UnitMove): TerritoryId | null {
  for (let i = move.path.length - 1; i >= 0; i--) {
    const step = move.path[i]
    if (step && step.kind === 'Travel') return step.territory
  }
  return null
}

export function describeUnitMove(move: UnitMove): string {
  const origin = describeTerritory(move.origin)
  const destId = unitMoveDestination(move)
  const destination = destId === null ? '—' : describeTerritory(destId).name
  return `${origin.name}: ${formatStack(move.stack)} → ${destination}`
}

/** Engine-backed Travel destinations for this stack in the current move phase. */
export function legalMoveDestinations(
  state: GameState,
  origin: TerritoryId,
  stack: UnitStack,
): TerritoryId[] {
  if (!isMovePhase(state.phase)) return []
  return legalTravelDestinations(state, origin, stack, state.phase)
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
    const move = action.moves[index]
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
  return Math.max(0, stackCount(stack) - draftedCountForStack(action, slots, origin, stackIndex))
}

function upsertDraftMove(
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  key: DraftSlotKey,
  move: UnitMove,
): { action: MoveDraftAction; slots: Record<DraftSlotKey, number> } {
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
  state: GameState,
  origin: TerritoryId,
  stack: UnitStack,
  destination: TerritoryId,
): UnitMove | null {
  if (!isMovePhase(state.phase) || destination === origin) return null
  const path = shortestTravelPath(state, origin, destination, stack, state.phase)
  if (!path) return null
  return unitMoveFromTravelPath(origin, path, stack)
}

function movesForStack(
  action: MoveDraftAction,
  slots: Record<DraftSlotKey, number>,
  origin: TerritoryId,
  stackIndex: number,
): { key: DraftSlotKey; move: UnitMove }[] {
  const prefix = `${origin}:${stackIndex}:`
  const out: { key: DraftSlotKey; move: UnitMove }[] = []
  for (const [key, index] of Object.entries(slots) as [DraftSlotKey, number][]) {
    if (!key.startsWith(prefix)) continue
    const move = action.moves[index]
    if (move) out.push({ key, move })
  }
  return out
}

export function useMoveDraft(state: GameState | null) {
  const phase = state?.phase
  const currentPower = state?.current_power
  const [action, setAction] = useState<MoveDraftAction | null>(null)
  const [slots, setSlots] = useState<Record<DraftSlotKey, number>>({})
  const [selectedStack, setSelectedStack] = useState<SelectedStack | null>(null)

  useEffect(() => {
    if (phase && isMovePhase(phase)) {
      setAction(emptyMoveDraft(phase))
    } else {
      setAction(null)
    }
    setSlots({})
    setSelectedStack(null)
  }, [phase, currentPower])

  // Drop or clamp selection when the live stack / remaining pool changes.
  useEffect(() => {
    if (!state || selectedStack === null || action === null) return
    const stack = stackAtSelection(state, selectedStack)
    if (!stack) {
      setSelectedStack(null)
      return
    }
    const remaining = remainingForStack(
      state,
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
    )
    if (remaining < 1) {
      setSelectedStack(null)
      return
    }
    if (selectedStack.selectedCount > remaining) {
      setSelectedStack({ ...selectedStack, selectedCount: remaining })
    }
  }, [state, selectedStack, action, slots])

  const selectStack = useCallback((next: SelectedStack | null) => {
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

    const max = remainingForStack(state, action, slots, territoryId, stackIndex)
    if (max < 1) return

    const same =
      selectedStack &&
      selectedStack.territoryId === territoryId &&
      selectedStack.layer === layer &&
      selectedStack.stackIndex === stackIndex
    const base = same ? selectedStack.selectedCount : max
    const nextCount = Math.max(1, Math.min(max, base + delta))

    setSelectedStack({ territoryId, layer, stackIndex, selectedCount: nextCount })
  }, [state, selectedStack, action, slots])

  const setDestination = useCallback((
    origin: TerritoryId,
    stackIndex: number,
    stack: UnitStack,
    destination: TerritoryId | '',
  ) => {
    if (!state || action === null || !isMovePhase(state.phase)) return
    if (destination === '') {
      const next = removeDraftSlotsForStack(action, slots, origin, stackIndex)
      setAction(next.action)
      setSlots(next.slots)
      const remaining = stackCount(stack)
      setSelectedStack((prev) => {
        if (
          !prev ||
          prev.territoryId !== origin ||
          prev.layer !== 'default' ||
          prev.stackIndex !== stackIndex
        ) {
          return prev
        }
        return { ...prev, selectedCount: remaining }
      })
      return
    }

    const remaining = remainingForStack(state, action, slots, origin, stackIndex)
    const stackMoves = movesForStack(action, slots, origin, stackIndex)

    // Dropdown change with nothing left unassigned: retarget the sole draft.
    if (stackMoves.length === 1 && remaining === 0) {
      const only = stackMoves[0]!
      const onlyDest = unitMoveDestination(only.move)
      if (onlyDest !== null && onlyDest !== destination) {
        let next = removeDraftSlot(action, slots, only.key)
        const move = draftMoveForDestination(
          state,
          origin,
          stackWithCount(stack, only.move.stack.count),
          destination,
        )
        if (!move) return
        next = upsertDraftMove(
          next.action,
          next.slots,
          draftSlotKey(origin, stackIndex, destination),
          move,
        )
        setAction(next.action)
        setSlots(next.slots)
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

    const key = draftSlotKey(origin, stackIndex, destination)
    const existingIndex = slots[key]
    const existingMove =
      existingIndex === undefined ? undefined : action.moves[existingIndex]
    const existingCount = existingMove?.stack.count ?? 0
    const count = existingCount + peel
    const move = draftMoveForDestination(
      state,
      origin,
      stackWithCount(stack, count),
      destination,
    )
    if (!move) return
    const next = upsertDraftMove(action, slots, key, move)
    setAction(next.action)
    setSlots(next.slots)

    const nextRemaining = Math.max(
      0,
      stackCount(stack) - draftedCountForStack(next.action, next.slots, origin, stackIndex),
    )
    setSelectedStack((prev) => {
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
    })
  }, [state, action, slots, selectedStack])

  const queueToDestination = useCallback((destination: TerritoryId): boolean => {
    if (!state || selectedStack === null || action === null) return false
    if (!isMovableStack(state, selectedStack)) return false
    const stack = stackAtSelection(state, selectedStack)
    if (!stack) return false

    const remaining = remainingForStack(
      state,
      action,
      slots,
      selectedStack.territoryId,
      selectedStack.stackIndex,
    )
    if (remaining < 1) return false

    const key = draftSlotKey(
      selectedStack.territoryId,
      selectedStack.stackIndex,
      destination,
    )
    const existingIndex = slots[key]
    const existingMove =
      existingIndex === undefined ? undefined : action.moves[existingIndex]
    const existingCount = existingMove?.stack.count ?? 0

    const peel = Math.max(1, Math.min(selectedStack.selectedCount, remaining))
    const totalCount = existingCount + peel
    const moveStack = stackWithCount(stack, totalCount)
    const move = draftMoveForDestination(
      state,
      selectedStack.territoryId,
      moveStack,
      destination,
    )
    if (!move) return false

    const next = upsertDraftMove(action, slots, key, move)
    setAction(next.action)
    setSlots(next.slots)

    const nextRemaining = Math.max(
      0,
      stackCount(stack) -
        draftedCountForStack(
          next.action,
          next.slots,
          selectedStack.territoryId,
          selectedStack.stackIndex,
        ),
    )
    if (nextRemaining < 1) {
      setSelectedStack(null)
    } else {
      setSelectedStack({
        ...selectedStack,
        selectedCount: nextRemaining,
      })
    }
    return true
  }, [state, selectedStack, action, slots])

  const removeDraftMove = useCallback((key: DraftSlotKey) => {
    if (action === null) return
    const next = removeDraftSlot(action, slots, key)
    setAction(next.action)
    setSlots(next.slots)

    const match = /^(\d+):(\d+):(\d+)$/.exec(key)
    if (!match || !state) return
    const origin = Number(match[1]) as TerritoryId
    const stackIndex = Number(match[2])
    const stack = stacksAt(state, origin)[stackIndex]
    if (!stack) return
    const nextRemaining = Math.max(
      0,
      stackCount(stack) - draftedCountForStack(next.action, next.slots, origin, stackIndex),
    )
    setSelectedStack((prev) => {
      if (
        !prev ||
        prev.territoryId !== origin ||
        prev.layer !== 'default' ||
        prev.stackIndex !== stackIndex
      ) {
        return prev
      }
      if (nextRemaining < 1) return null
      return { ...prev, selectedCount: Math.min(prev.selectedCount, nextRemaining) }
    })
  }, [action, slots, state])

  const clearDraft = useCallback(() => {
    if (phase && isMovePhase(phase)) {
      setAction(emptyMoveDraft(phase))
    } else {
      setAction(null)
    }
    setSlots({})
  }, [phase])

  const draftedByStack = useMemo(() => {
    const map = new Map<StackDraftKey, number>()
    if (action === null) return map
    for (const [key, index] of Object.entries(slots) as [DraftSlotKey, number][]) {
      const move = action.moves[index]
      if (!move) continue
      const sep = key.indexOf(':')
      const sep2 = key.indexOf(':', sep + 1)
      if (sep < 0 || sep2 < 0) continue
      const stackKey = key.slice(0, sep2) as StackDraftKey
      map.set(stackKey, (map.get(stackKey) ?? 0) + move.stack.count)
    }
    return map
  }, [action, slots])

  const draftKeys = useMemo(
    () => new Set(draftedByStack.keys()),
    [draftedByStack],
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

  const remainingCount = useCallback((
    origin: TerritoryId,
    stackIndex: number,
  ): number => {
    if (!state || action === null) {
      const stack = state ? stacksAt(state, origin)[stackIndex] : undefined
      return stack ? stackCount(stack) : 0
    }
    return remainingForStack(state, action, slots, origin, stackIndex)
  }, [state, action, slots])

  const destinationsForStack = useCallback((
    origin: TerritoryId,
    stackIndex: number,
  ): TerritoryId[] => {
    if (action === null) return []
    const dests: TerritoryId[] = []
    for (const { move } of movesForStack(action, slots, origin, stackIndex)) {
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
    slots,
    moveForSlot,
    remainingCount,
    destinationsForStack,
    selectedStack,
    selectStack,
    setSelectedStack,
    adjustSelectedCount,
    setDestination,
    queueToDestination,
    removeDraftMove,
    clearDraft,
  }
}
