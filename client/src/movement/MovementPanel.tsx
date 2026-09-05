import { useEffect, useMemo, useState } from 'react'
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
  unitName,
} from '../board/catalog'
import { isTerritoryHostile } from '../engine'
import './MovementPanel.css'

type MovementPanelProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  busy: boolean
  onMove: (action: PhaseAction) => Promise<void>
}

type MovePhase = 'CombatMove' | 'NoncombatMove'

type QueuedMove = {
  origin: TerritoryId
  stackIndex: number
  destination: TerritoryId
  stack: UnitStack
}

type QueueKey = `${TerritoryId}:${number}`

function isMovePhase(phase: GameState['phase']): phase is MovePhase {
  return phase === 'CombatMove' || phase === 'NoncombatMove'
}

function queueKey(origin: TerritoryId, stackIndex: number): QueueKey {
  return `${origin}:${stackIndex}`
}

function stacksAt(state: GameState, territoryId: TerritoryId): UnitStack[] {
  return state.stacks[String(territoryId)] ?? []
}

function buildTravelMove(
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

function describeQueuedMove(move: QueuedMove): string {
  const origin = describeTerritory(move.origin)
  const destination = describeTerritory(move.destination)
  return `${origin.name}: ${formatStack(move.stack)} → ${destination.name}`
}

export function MovementPanel({
  state,
  selectedTerritoryId,
  busy,
  onMove,
}: MovementPanelProps) {
  const phase = state.phase
  const inMovePhase = isMovePhase(phase)
  const currentPower = state.current_power
  const [queue, setQueue] = useState<Record<QueueKey, QueuedMove>>({})

  useEffect(() => {
    setQueue({})
  }, [phase, currentPower])

  const queuedMoves = useMemo(() => Object.values(queue), [queue])

  const selectedTerritory =
    selectedTerritoryId === null ? null : describeTerritory(selectedTerritoryId)

  const neighbors = useMemo(() => {
    if (selectedTerritoryId === null) return []
    const sourceKind = describeTerritory(selectedTerritoryId).kind
    const adjacent = adjacentTerritories(selectedTerritoryId).filter(
      (territoryId) => describeTerritory(territoryId).kind === sourceKind,
    )
    if (phase !== 'CombatMove') return adjacent
    return adjacent.filter((territoryId) =>
      isTerritoryHostile(state, territoryId, currentPower),
    )
  }, [selectedTerritoryId, phase, state, currentPower])

  const movableStacks = useMemo(() => {
    if (selectedTerritoryId === null) return []
    return stacksAt(state, selectedTerritoryId)
      .map((stack, stackIndex) => ({ stack, stackIndex }))
      .filter(({ stack }) => stack.power === currentPower)
  }, [state, selectedTerritoryId, currentPower])

  function setDestination(
    origin: TerritoryId,
    stackIndex: number,
    stack: UnitStack,
    destination: TerritoryId | '',
  ) {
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
  }

  function removeQueuedMove(key: QueueKey) {
    setQueue((prev) => {
      const next = { ...prev }
      delete next[key]
      return next
    })
  }

  async function onSubmit() {
    if (!inMovePhase || queuedMoves.length === 0) return
    const moves = queuedMoves.map((queued) =>
      buildTravelMove(queued.origin, queued.destination, queued.stack),
    )
    if (phase === 'CombatMove') {
      await onMove({
        kind: 'CombatMove',
        moves,
        strategic_bombing_moves: [],
      })
    } else {
      await onMove({
        kind: 'NoncombatMove',
        moves,
      })
    }
    setQueue({})
  }

  return (
    <section className="panel movement-panel">
      <div className="panel-header">
        <h2>Move</h2>
        {selectedTerritory ? (
          <span className="movement-territory muted">{selectedTerritory.name}</span>
        ) : null}
      </div>

      {!inMovePhase ? (
        <p className="muted">Available during Combat Move and Noncombat Move.</p>
      ) : (
        <>
          {selectedTerritoryId === null ? (
            <p className="muted">Click a territory to plan moves from it.</p>
          ) : neighbors.length === 0 ? (
            <p className="muted">
              {phase === 'CombatMove'
                ? 'No adjacent enemy territories from here.'
                : 'No adjacent territories from here.'}
            </p>
          ) : movableStacks.length === 0 ? (
            <p className="muted">No units of yours in this territory.</p>
          ) : (
            <ul className="movement-list">
              {movableStacks.map(({ stack, stackIndex }) => {
                const key = queueKey(selectedTerritoryId, stackIndex)
                const queued = queue[key]

                return (
                  <li key={stackIndex} className="movement-row">
                    <span className="movement-unit-label">{formatStack(stack)}</span>
                    <select
                      className="movement-select"
                      aria-label={`Destination for ${unitName(stack.unit)}`}
                      disabled={busy}
                      value={queued?.destination ?? ''}
                      onChange={(event) => {
                        const value = event.target.value
                        setDestination(
                          selectedTerritoryId,
                          stackIndex,
                          stack,
                          value === '' ? '' : Number(value),
                        )
                      }}
                    >
                      <option value="">—</option>
                      {neighbors.map((neighborId) => {
                        const neighbor = describeTerritory(neighborId)
                        return (
                          <option key={neighborId} value={neighborId}>
                            {neighbor.name}
                          </option>
                        )
                      })}
                    </select>
                  </li>
                )
              })}
            </ul>
          )}

          <div className="movement-queue">
            <h3>Queued moves</h3>
            {queuedMoves.length === 0 ? (
              <p className="muted">No moves queued yet.</p>
            ) : (
              <ul className="movement-queue-list">
                {queuedMoves.map((queued) => {
                  const key = queueKey(queued.origin, queued.stackIndex)
                  return (
                    <li key={key} className="movement-queue-item">
                      <span>{describeQueuedMove(queued)}</span>
                      <button
                        type="button"
                        className="movement-queue-remove"
                        disabled={busy}
                        aria-label={`Remove ${describeQueuedMove(queued)}`}
                        onClick={() => removeQueuedMove(key)}
                      >
                        ×
                      </button>
                    </li>
                  )
                })}
              </ul>
            )}
          </div>

          <button
            type="button"
            className="movement-submit"
            disabled={busy || queuedMoves.length === 0}
            onClick={() => void onSubmit()}
          >
            Submit {queuedMoves.length} queued{' '}
            {queuedMoves.length === 1 ? 'move' : 'moves'}
          </button>
        </>
      )}
    </section>
  )
}
