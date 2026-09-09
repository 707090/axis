import type { GameState, PhaseAction, TerritoryId, UnitMove, UnitStack } from '../api/types'
import {
  describeTerritory,
  formatStack,
  unitName,
} from '../board/catalog'
import {
  describeUnitMove,
  isMovePhase,
  isMovableStack,
  legalMoveDestinations,
  stacksAt,
  stackWithCount,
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
  remainingCount: (origin: TerritoryId, stackIndex: number) => number
  destinationsForStack: (origin: TerritoryId, stackIndex: number) => TerritoryId[]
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
  remainingCount,
  destinationsForStack,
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
            right-click a destination within movement range to queue. Remaining
            units stay selectable for another destination.
          </p>
          {selectedTerritoryId === null ? (
            <p className="muted">Click a territory to plan moves from it.</p>
          ) : movableStacks.length === 0 ? (
            <p className="muted">No units of yours to move in this territory.</p>
          ) : (
            <ul className="movement-list">
              {movableStacks.map(({ stack, stackIndex }) => {
                const remaining = remainingCount(selectedTerritoryId, stackIndex)
                const stackDests = destinationsForStack(
                  selectedTerritoryId,
                  stackIndex,
                )
                const destinations = legalMoveDestinations(
                  state,
                  selectedTerritoryId,
                  stack,
                )
                const isSelected =
                  selectedStack?.territoryId === selectedTerritoryId &&
                  selectedStack.layer === 'default' &&
                  selectedStack.stackIndex === stackIndex
                const labelCount = isSelected
                  ? selectedStack.selectedCount
                  : remaining
                const labelStack = stackWithCount(stack, Math.max(labelCount, 0))
                const draftedDest =
                  stackDests.length === 1 ? stackDests[0]! : undefined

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
                      disabled={busy || remaining < 1}
                      aria-pressed={isSelected}
                      onClick={() =>
                        onSelectStack(
                          isSelected
                            ? null
                            : remaining < 1
                              ? null
                              : {
                                  territoryId: selectedTerritoryId,
                                  layer: 'default',
                                  stackIndex,
                                  selectedCount: remaining,
                                },
                        )
                      }
                    >
                      {formatStack(labelStack)}
                      {stackDests.length > 1 ? (
                        <span className="muted"> ({stackDests.length} queued)</span>
                      ) : null}
                    </button>
                    <select
                      className="movement-select"
                      aria-label={`Destination for ${unitName(stack.unit)}`}
                      disabled={busy || destinations.length === 0 || remaining < 1}
                      value={draftedDest ?? ''}
                      onChange={(event) => {
                        const value = event.target.value
                        const moveStack =
                          isSelected && selectedStack
                            ? stackWithCount(stack, selectedStack.selectedCount)
                            : stackWithCount(stack, remaining)
                        onSetDestination(
                          selectedTerritoryId,
                          stackIndex,
                          moveStack,
                          value === '' ? '' : Number(value),
                        )
                      }}
                    >
                      <option value="">
                        {stackDests.length > 1 ? '— multiple —' : '—'}
                      </option>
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
            disabled={busy || draftMoves.length === 0}
            onClick={() => void onSubmit()}
          >
            Submit {draftMoves.length} queued{' '}
            {draftMoves.length === 1 ? 'move' : 'moves'}
          </button>
        </>
      )}
    </section>
  )
}
