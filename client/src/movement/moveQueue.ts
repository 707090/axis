import { useCallback, useEffect, useState } from 'react'
import type {
  GameState,
  PhaseAction,
  TerritoryId,
  UnitMove,
  UnitStack,
} from '../api/types'
import {
  adjacentTerritories,
  describeTerritory,
  formatStack,
  stackCount,
} from '../board/catalog'
import { isTerritoryHostile } from '../engine'

export type MovePhase = 'CombatMove' | 'NoncombatMove'

export type SelectedStack = {
  territoryId: TerritoryId
  stackIndex: number
  selectedCount: number
}

export type QueuedMove = {
  origin: TerritoryId
  stackIndex: number
  destination: TerritoryId
  stack: UnitStack
}

export type QueueKey = `${TerritoryId}:${number}`

export function isMovePhase(phase: GameState['phase']): phase is MovePhase {
  return phase === 'CombatMove' || phase === 'NoncombatMove'
}

export function queueKey(origin: TerritoryId, stackIndex: number): QueueKey {
  return `${origin}:${stackIndex}`
}

export function stacksAt(state: GameState, territoryId: TerritoryId): UnitStack[] {
  return state.stacks[String(territoryId)] ?? []
}

export function stackWithCount(stack: UnitStack, count: number): UnitStack {
  return { ...stack, count }
}

export function buildTravelMove(
  origin: TerritoryId,
  destination: TerritoryId,
  stack: UnitStack,
): UnitMove {
  return {
    origin,
    path: [{ kind: 'Travel', territory: destination }],
    stack,
  }
}

export function describeQueuedMove(move: QueuedMove): string {
  const origin = describeTerritory(move.origin)
  const destination = describeTerritory(move.destination)
  return `${origin.name}: ${formatStack(move.stack)} → ${destination.name}`
}

/** Adjacent same-kind territories legal for the current move phase. */
export function legalMoveDestinations(
  state: GameState,
  origin: TerritoryId,
): TerritoryId[] {
  if (!isMovePhase(state.phase)) return []
  const sourceKind = describeTerritory(origin).kind
  const adjacent = adjacentTerritories(origin).filter(
    (territoryId) => describeTerritory(territoryId).kind === sourceKind,
  )
  if (state.phase !== 'CombatMove') return adjacent
  return adjacent.filter((territoryId) =>
    isTerritoryHostile(state, territoryId, state.current_power),
  )
}

export function stackAtSelection(
  state: GameState,
  selected: SelectedStack,
): UnitStack | undefined {
  return stacksAt(state, selected.territoryId)[selected.stackIndex]
}

/** True if this stack can be planned as a move for the active power. */
export function isMovableStack(state: GameState, selected: SelectedStack): boolean {
  if (!isMovePhase(state.phase)) return false
  const stack = stackAtSelection(state, selected)
  if (stack === undefined || stack.power !== state.current_power) return false
  // Land/sea units that already combat-moved cannot noncombat-move; aircraft use fuel.
  if (state.phase === 'NoncombatMove' && stack.moved === true && stack.abilities?.fuel == null) {
    return false
  }
  return true
}

/**
 * Queue (or re-target) a move for the selected stack to `destination`.
 * Returns null when the destination is not legal.
 */
export function withQueuedDestination(
  queue: Record<QueueKey, QueuedMove>,
  state: GameState,
  selected: SelectedStack,
  destination: TerritoryId,
): Record<QueueKey, QueuedMove> | null {
  if (destination === selected.territoryId) return null
  if (!isMovableStack(state, selected)) return null
  const stack = stackAtSelection(state, selected)
  if (!stack) return null
  if (!legalMoveDestinations(state, selected.territoryId).includes(destination)) {
    return null
  }
  const key = queueKey(selected.territoryId, selected.stackIndex)
  const count = Math.max(1, Math.min(selected.selectedCount, stackCount(stack)))
  return {
    ...queue,
    [key]: {
      origin: selected.territoryId,
      stackIndex: selected.stackIndex,
      destination,
      stack: stackWithCount(stack, count),
    },
  }
}

export function buildMoveAction(
  phase: MovePhase,
  queuedMoves: QueuedMove[],
): PhaseAction {
  const moves = queuedMoves.map((queued) =>
    buildTravelMove(queued.origin, queued.destination, queued.stack),
  )
  if (phase === 'CombatMove') {
    return {
      kind: 'CombatMove',
      moves,
      strategic_bombing_moves: [],
    }
  }
  return {
    kind: 'NoncombatMove',
    moves,
  }
}

export function useMoveQueue(state: GameState | null) {
  const phase = state?.phase
  const currentPower = state?.current_power
  const [queue, setQueue] = useState<Record<QueueKey, QueuedMove>>({})
  const [selectedStack, setSelectedStack] = useState<SelectedStack | null>(null)

  useEffect(() => {
    setQueue({})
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
        prev.stackIndex === next.stackIndex
      ) {
        return null
      }
      return next
    })
  }, [])

  const adjustSelectedCount = useCallback((
    territoryId: TerritoryId,
    stackIndex: number,
    delta: number,
  ) => {
    if (!state || delta === 0) return
    const stack = stacksAt(state, territoryId)[stackIndex]
    if (
      !stack ||
      !isMovableStack(state, { territoryId, stackIndex, selectedCount: 1 })
    ) {
      return
    }
    if (!isMovePhase(state.phase)) return

    const max = stackCount(stack)
    const same =
      selectedStack &&
      selectedStack.territoryId === territoryId &&
      selectedStack.stackIndex === stackIndex
    const base = same ? selectedStack.selectedCount : max
    const nextCount = Math.max(1, Math.min(max, base + delta))

    setSelectedStack({ territoryId, stackIndex, selectedCount: nextCount })

    const key = queueKey(territoryId, stackIndex)
    setQueue((prev) => {
      const queued = prev[key]
      if (!queued || queued.stack.count === nextCount) return prev
      return {
        ...prev,
        [key]: {
          ...queued,
          stack: stackWithCount(queued.stack, nextCount),
        },
      }
    })
  }, [state, selectedStack])

  const setDestination = useCallback((
    origin: TerritoryId,
    stackIndex: number,
    stack: UnitStack,
    destination: TerritoryId | '',
  ) => {
    const key = queueKey(origin, stackIndex)
    setQueue((prev) => {
      const next = { ...prev }
      if (destination === '') {
        delete next[key]
      } else {
        next[key] = { origin, stackIndex, destination, stack }
      }
      return next
    })
  }, [])

  const queueToDestination = useCallback((destination: TerritoryId): boolean => {
    if (!state || selectedStack === null) return false
    const next = withQueuedDestination(queue, state, selectedStack, destination)
    if (!next) return false
    setQueue(next)
    return true
  }, [state, selectedStack, queue])

  const removeQueuedMove = useCallback((key: QueueKey) => {
    setQueue((prev) => {
      const next = { ...prev }
      delete next[key]
      return next
    })
  }, [])

  const clearQueue = useCallback(() => {
    setQueue({})
  }, [])

  return {
    queue,
    queuedMoves: Object.values(queue),
    selectedStack,
    selectStack,
    setSelectedStack,
    adjustSelectedCount,
    setDestination,
    queueToDestination,
    removeQueuedMove,
    clearQueue,
  }
}
