import type { GameState, PhaseAction, TerritoryId } from '../api/types'
import {
  describeTerritory,
  formatStack,
  stackCount,
  unitName,
} from '../board/catalog'
import {
  describeQueuedMove,
  isMovePhase,
  isMovableStack,
  legalMoveDestinations,
  queueKey,
  stacksAt,
  stackWithCount,
  type QueuedMove,
  type QueueKey,
  type SelectedStack,
  buildMoveAction,
} from './moveQueue'
import './MovementPanel.css'

type MovementPanelProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  selectedStack: SelectedStack | null
  queue: Record<QueueKey, QueuedMove>
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  onSelectStack: (stack: SelectedStack | null) => void
  onSetDestination: (
    origin: TerritoryId,
    stackIndex: number,
    stack: QueuedMove['stack'],
    destination: TerritoryId | '',
  ) => void
  onRemoveQueuedMove: (key: QueueKey) => void
  onClearQueue: () => void
  onMove: (action: PhaseAction) => void | Promise<void>
}

export function MovementPanel({
  state,
  selectedTerritoryId,
  selectedStack,
  queue,
  busy,
  canAct,
  onSelectStack,
  onSetDestination,
  onRemoveQueuedMove,
  onClearQueue,
  onMove,
}: MovementPanelProps) {
  const phase = state.phase
  const inMovePhase = isMovePhase(phase)
  const queuedMoves = Object.values(queue)

  const selectedTerritory =
    selectedTerritoryId === null ? null : describeTerritory(selectedTerritoryId)

  const neighbors =
    selectedTerritoryId === null
      ? []
      : legalMoveDestinations(state, selectedTerritoryId)

  const movableStacks =
    selectedTerritoryId === null
      ? []
      : stacksAt(state, selectedTerritoryId)
          .map((stack, stackIndex) => ({ stack, stackIndex }))
          .filter(({ stackIndex }) =>
            isMovableStack(state, {
              territoryId: selectedTerritoryId,
              stackIndex,
              selectedCount: 1,
            }),
          )

  async function onSubmit() {
    if (!canAct || !inMovePhase) return
    await onMove(buildMoveAction(phase, queuedMoves))
    onClearQueue()
  }

  return (
    <section className="panel movement-panel">
      <div className="panel-header">
        <h2>Move</h2>
        {selectedTerritory ? (
          <span className="movement-territory muted">{selectedTerritory.name}</span>
        ) : null}
      </div>

      {!canAct ? (
        <p className="muted">It&apos;s not your turn.</p>
      ) : !inMovePhase ? (
        <p className="muted">Available during Combat Move and Noncombat Move.</p>
      ) : (
        <>
          <p className="muted movement-hint">
            Click a unit on the map, scroll the wheel over it to peel count, then
            right-click a destination to queue.
          </p>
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
                const isSelected =
                  selectedStack?.territoryId === selectedTerritoryId &&
                  selectedStack.stackIndex === stackIndex
                const labelStack =
                  isSelected && selectedStack.selectedCount < stackCount(stack)
                    ? stackWithCount(stack, selectedStack.selectedCount)
                    : stack

                return (
                  <li
                    key={stackIndex}
                    className={
                      isSelected ? 'movement-row movement-row-selected' : 'movement-row'
                    }
                  >
                    <button
                      type="button"
                      className="movement-unit-select"
                      disabled={busy}
                      aria-pressed={isSelected}
                      onClick={() =>
                        onSelectStack(
                          isSelected
                            ? null
                            : {
                                territoryId: selectedTerritoryId,
                                stackIndex,
                                selectedCount: stackCount(stack),
                              },
                        )
                      }
                    >
                      {formatStack(labelStack)}
                    </button>
                    <select
                      className="movement-select"
                      aria-label={`Destination for ${unitName(stack.unit)}`}
                      disabled={busy}
                      value={queued?.destination ?? ''}
                      onChange={(event) => {
                        const value = event.target.value
                        const moveStack =
                          isSelected && selectedStack
                            ? stackWithCount(stack, selectedStack.selectedCount)
                            : stack
                        onSetDestination(
                          selectedTerritoryId,
                          stackIndex,
                          moveStack,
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
                        onClick={() => onRemoveQueuedMove(key)}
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
            disabled={busy}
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
