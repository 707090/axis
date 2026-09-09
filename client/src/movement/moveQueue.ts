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

/** UI key tying a board stack slot to an entry in the draft PhaseAction. */
export type DraftSlotKey = `${TerritoryId}:${number}`

export type MoveDraftAction =
  | Extract<PhaseAction, { kind: 'CombatMove' }>
  | Extract<PhaseAction, { kind: 'NoncombatMove' }>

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
  // Land/sea units that already combat-moved cannot noncombat-move; aircraft use fuel.
  if (state.phase === 'NoncombatMove' && stack.moved === true && stack.abilities?.fuel == null) {
    return false
  }
  // Skip stacks with nowhere legal to go (e.g. inland/friendly in Combat Move, AAA).
  return legalMoveDestinations(state, selected.territoryId, stack).length > 0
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

  // Drop or clamp selection when the live stack changes after a server update.
  useEffect(() => {
    if (!state || selectedStack === null) return
    const stack = stackAtSelection(state, selectedStack)
    if (!stack) {
      setSelectedStack(null)
      return
    }
    const max = stackCount(stack)
    if (selectedStack.selectedCount > max) {
      setSelectedStack({ ...selectedStack, selectedCount: max })
    }
  }, [state, selectedStack])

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
      return
    }
    const move = draftMoveForDestination(state, origin, stack, destination)
    if (!move) return
    const next = upsertDraftMove(action, slots, key, move)
    setAction(next.action)
    setSlots(next.slots)
  }, [state, action, slots])

  const queueToDestination = useCallback((destination: TerritoryId): boolean => {
    if (!state || selectedStack === null || action === null) return false
    if (!isMovableStack(state, selectedStack)) return false
    const stack = stackAtSelection(state, selectedStack)
    if (!stack) return false
    const count = Math.max(1, Math.min(selectedStack.selectedCount, stackCount(stack)))
    const moveStack = stackWithCount(stack, count)
    const move = draftMoveForDestination(
      state,
      selectedStack.territoryId,
      moveStack,
      destination,
    )
    if (!move) return false
    const key = draftSlotKey(selectedStack.territoryId, selectedStack.stackIndex)
    const next = upsertDraftMove(action, slots, key, move)
    setAction(next.action)
    setSlots(next.slots)
    return true
  }, [state, selectedStack, action, slots])

  const removeDraftMove = useCallback((key: DraftSlotKey) => {
    if (action === null) return
    const next = removeDraftSlot(action, slots, key)
    setAction(next.action)
    setSlots(next.slots)
  }, [action, slots])

  const clearDraft = useCallback(() => {
    if (phase && isMovePhase(phase)) {
      setAction(emptyMoveDraft(phase))
    } else {
      setAction(null)
    }
    setSlots({})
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

  return {
    draft: action,
    draftMoves,
    draftEntries,
    draftKeys,
    slots,
    moveForSlot,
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
