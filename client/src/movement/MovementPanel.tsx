import type { GameState, PhaseAction, TerritoryId, UnitMove, UnitStack } from '../api/types'
import {
  describeTerritory,
  formatStack,
  stackCount,
  unitName,
} from '../board/catalog'
import {
  describeUnitMove,
  draftSlotKey,
  isMovePhase,
  isMovableStack,
  legalMoveDestinations,
  stacksAt,
  stackWithCount,
  unitMoveDestination,
  type DraftSlotKey,
  type MoveDraftAction,
  type SelectedStack,
} from './moveQueue'
import './MovementPanel.css'

type MovementPanelProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  selectedStack: SelectedStack | null
  draft: MoveDraftAction | null
  draftEntries: readonly { key: DraftSlotKey; move: UnitMove }[]
  moveForSlot: (key: DraftSlotKey) => UnitMove | undefined
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  onSelectStack: (stack: SelectedStack | null) => void
  onSetDestination: (
    origin: TerritoryId,
    stackIndex: number,
    stack: UnitStack,
    destination: TerritoryId | '',
  ) => void
  onRemoveDraftMove: (key: DraftSlotKey) => void
  onClearDraft: () => void
  onMove: (action: PhaseAction) => void | Promise<void>
}

export function MovementPanel({
  state,
  selectedTerritoryId,
  selectedStack,
  draft,
  draftEntries,
  moveForSlot,
  busy,
  canAct,
  onSelectStack,
  onSetDestination,
  onRemoveDraftMove,
  onClearDraft,
  onMove,
}: MovementPanelProps) {
  const phase = state.phase
  const inMovePhase = isMovePhase(phase)
  const draftMoves = draft?.moves ?? []

  const selectedTerritory =
    selectedTerritoryId === null ? null : describeTerritory(selectedTerritoryId)

  const movableStacks =
    selectedTerritoryId === null
      ? []
      : stacksAt(state, selectedTerritoryId)
          .map((stack, stackIndex) => ({ stack, stackIndex }))
          .filter(({ stackIndex }) =>
            isMovableStack(state, {
              territoryId: selectedTerritoryId,
              layer: 'default',
              stackIndex,
              selectedCount: 1,
            }),
          )

  async function onSubmit() {
    if (!canAct || !inMovePhase || !draft) return
    await onMove(draft)
    onClearDraft()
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
            right-click a destination within movement range to queue.
          </p>
          {selectedTerritoryId === null ? (
            <p className="muted">Click a territory to plan moves from it.</p>
          ) : movableStacks.length === 0 ? (
            <p className="muted">No units of yours to move in this territory.</p>
          ) : (
            <ul className="movement-list">
              {movableStacks.map(({ stack, stackIndex }) => {
                const key = draftSlotKey(selectedTerritoryId, stackIndex)
                const drafted = moveForSlot(key)
                const destinations = legalMoveDestinations(
                  state,
                  selectedTerritoryId,
                  stack,
                )
                const isSelected =
                  selectedStack?.territoryId === selectedTerritoryId &&
                  selectedStack.layer === 'default' &&
                  selectedStack.stackIndex === stackIndex
                const labelStack =
                  isSelected && selectedStack.selectedCount < stackCount(stack)
                    ? stackWithCount(stack, selectedStack.selectedCount)
                    : stack
                const draftedDest = drafted ? unitMoveDestination(drafted) : null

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
                                layer: 'default',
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
                      disabled={busy || destinations.length === 0}
                      value={draftedDest ?? ''}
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
                      {destinations.map((destId) => {
                        const dest = describeTerritory(destId)
                        return (
                          <option key={destId} value={destId}>
                            {dest.name}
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
            {draftEntries.length === 0 ? (
              <p className="muted">No moves queued yet.</p>
            ) : (
              <ul className="movement-queue-list">
                {draftEntries.map(({ key, move }) => (
                  <li key={key} className="movement-queue-item">
                    <span>{describeUnitMove(move)}</span>
                    <button
                      type="button"
                      className="movement-queue-remove"
                      disabled={busy}
                      aria-label={`Remove ${describeUnitMove(move)}`}
                      onClick={() => onRemoveDraftMove(key)}
                    >
                      ×
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <button
            type="button"
            className="movement-submit"
            disabled={busy}
            onClick={() => void onSubmit()}
          >
            {draftMoves.length === 0
              ? 'Done — no moves'
              : `Submit ${draftMoves.length} queued ${
                  draftMoves.length === 1 ? 'move' : 'moves'
                }`}
          </button>
        </>
      )}
    </section>
  )
}
