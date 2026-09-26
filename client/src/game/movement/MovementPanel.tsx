import { useMemo, useState } from 'react'
import type { GameState, PhaseAction, TerritoryId, UnitMove, UnitStack } from '../api/types'
import {
  describeTerritory,
  formatStack,
  stackCount,
  unitIsStrategicBomber,
  unitName,
} from '../board/catalog'
import type { UnitCountItem } from '../units/UnitCountStepperList'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import {
  describeMoveStep,
  cargoStepperId,
} from './movePath'
import {
  canSelectStackAfterDraft,
  carrierLoadLands,
  carrierUnloadLands,
  carrierAfterPath,
  describeUnitMove,
  isCarrierStack,
  isMovePhase,
  isMovableStack,
  legalMoveDestinations,
  pathSeaTip,
  stacksAt,
  stackDraftDisplayCount,
  stackWithCount,
  type CargoPickState,
  type CombatOrderKind,
  type DraftSlotKey,
  type MoveDraftAction,
  type SelectedStack,
} from './moveQueue'
import './MovementPanel.css'

export type MovementPanelProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  selectedStack: SelectedStack | null
  selectedDraftMove?: UnitMove
  cargoPick: CargoPickState | null
  draft: MoveDraftAction | null
  draftEntries: readonly { key: DraftSlotKey; move: UnitMove; channel: CombatOrderKind }[]
  remainingCount: (origin: TerritoryId, stackIndex: number) => number
  destinationsForStack: (
    origin: TerritoryId,
    stackIndex: number,
    channel?: CombatOrderKind,
  ) => TerritoryId[]
  combatOrderKind: CombatOrderKind
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  onSelectStack: (stack: SelectedStack | null) => void
  onSetCombatOrderKind: (kind: CombatOrderKind) => void
  onSetDestination: (
    origin: TerritoryId,
    stackIndex: number,
    stack: UnitStack,
    destination: TerritoryId | '',
  ) => void
  onRemoveDraftMove: (key: DraftSlotKey) => void
  onRemoveLastStep: (key: DraftSlotKey) => void
  /** Truncate path at `pathIndex` (keep `path.slice(0, pathIndex)`); empty clears the move. */
  onTruncateDraftMoveAt: (key: DraftSlotKey, pathIndex: number) => void
  onConfirmCargoLoad: (counts: Record<string, number>) => boolean
  onCancelCargoPick: () => void
  onBeginLoadAt: (landId: TerritoryId) => boolean
  onUnloadAt: (landId: TerritoryId) => boolean
  onClearDraft: () => void
  onMove: (action: PhaseAction) => void | Promise<void>
}

export function MovementPanel({
  state,
  selectedTerritoryId,
  selectedStack,
  selectedDraftMove,
  cargoPick,
  draft,
  draftEntries,
  remainingCount,
  destinationsForStack,
  combatOrderKind,
  busy,
  canAct,
  onSelectStack,
  onSetCombatOrderKind,
  onSetDestination,
  onRemoveDraftMove,
  onRemoveLastStep,
  onTruncateDraftMoveAt,
  onConfirmCargoLoad,
  onCancelCargoPick,
  onBeginLoadAt,
  onUnloadAt,
  onClearDraft,
  onMove,
}: MovementPanelProps) {
  const phase = state.phase
  const inMovePhase = isMovePhase(phase)
  const movePhase = inMovePhase ? phase : null
  const assaultCount = draft?.moves.length ?? 0
  const sbrCount =
    draft?.kind === 'CombatMove' ? draft.strategic_bombing_moves.length : 0
  const queuedCount = assaultCount + sbrCount
  const [cargoCounts, setCargoCounts] = useState<Record<string, number>>({})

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

  const cargoItems: UnitCountItem[] = useMemo(() => {
    if (!cargoPick) return []
    return cargoPick.candidates.map((stack, index) => ({
      id: cargoStepperId(stack, index),
      name: unitName(stack.unit),
      detail: formatStack(stack),
      max: stack.count,
      initialCount: 0,
    }))
  }, [cargoPick])

  const cargoItemsKey = cargoItems.map((item) => `${item.id}:${item.max}`).join('|')

  const selectedCarrier =
    selectedStack && isMovableStack(state, selectedStack)
      ? stackAtSelectionSafe(state, selectedStack)
      : undefined
  const tip =
    selectedDraftMove
      ? pathSeaTip(selectedDraftMove)
      : selectedStack?.territoryId
  const carrierForActions =
    selectedDraftMove && isCarrierStack(selectedDraftMove.stack)
      ? carrierAfterPath(selectedDraftMove)
      : selectedCarrier && isCarrierStack(selectedCarrier)
        ? selectedCarrier
        : undefined
  const loadLands =
    movePhase && tip !== undefined && carrierForActions
      ? carrierLoadLands(state, tip, carrierForActions, movePhase)
      : []
  const unloadLands =
    movePhase && tip !== undefined && carrierForActions
      ? carrierUnloadLands(state, tip, carrierForActions, movePhase)
      : []

  const selectedIsBomber =
    phase === 'CombatMove' &&
    selectedStack !== null &&
    (() => {
      const stack = stackAtSelectionSafe(state, selectedStack)
      return stack !== undefined && unitIsStrategicBomber(stack.unit) && !isCarrierStack(stack)
    })()

  async function onSubmit() {
    if (!canAct || !inMovePhase || !draft) return
    await onMove(draft)
    onClearDraft()
  }

  function onConfirmCargo() {
    if (!onConfirmCargoLoad(cargoCounts)) return
    setCargoCounts({})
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
        <>
          <p className="muted">It&apos;s not your turn.</p>
          {inMovePhase ? (
            <div className="movement-queue">
              <h3>Queued moves</h3>
              {draftEntries.length === 0 ? (
                <p className="muted">No moves queued yet.</p>
              ) : (
                <ul className="movement-queue-list">
                  {draftEntries.map(({ key, move, channel }) => (
                    <li key={key} className="movement-queue-item">
                      <div className="movement-queue-body">
                        <span>
                          {channel === 'sbr' ? 'SBR: ' : ''}
                          {describeUnitMove(move)}
                        </span>
                        {move.path.length > 0 ? (
                          <ol className="movement-step-list">
                            {move.path.map((step, stepIndex) => (
                              <li key={`${key}-${stepIndex}`}>
                                {describeMoveStep(step)}
                              </li>
                            ))}
                          </ol>
                        ) : null}
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          ) : null}
        </>
      ) : !inMovePhase ? (
        <p className="muted">Available during Combat Move, Stranded Aircraft Landing, and Noncombat Move.</p>
      ) : (
        <>
          <p className="muted movement-hint">
            {phase === 'StrandedAircraftLanding'
              ? 'Land stranded defending fighters up to one space onto friendly land or a friendly carrier, then end the phase. Fighters left at sea are destroyed.'
              : 'Click a unit on the map, scroll the wheel over it to peel count, then right-click a destination within movement range to queue. Remaining units stay selectable for another destination. For transports, right-click adjacent land to load or unload. The transport stays selected so you can load more, move, and unload in any order.'}
            {phase === 'CombatMove'
              ? ' Bombers can assault enemy units or strategically bomb a hostile factory — switch order type below, peel count, and queue each channel separately.'
              : ''}
          </p>

          {selectedIsBomber ? (
            <div className="movement-order-kind" role="group" aria-label="Combat move order type">
              <button
                type="button"
                className={
                  combatOrderKind === 'assault'
                    ? 'movement-order-kind-btn is-active'
                    : 'movement-order-kind-btn'
                }
                disabled={busy}
                aria-pressed={combatOrderKind === 'assault'}
                onClick={() => onSetCombatOrderKind('assault')}
              >
                Assault
              </button>
              <button
                type="button"
                className={
                  combatOrderKind === 'sbr'
                    ? 'movement-order-kind-btn is-active'
                    : 'movement-order-kind-btn'
                }
                disabled={busy}
                aria-pressed={combatOrderKind === 'sbr'}
                onClick={() => onSetCombatOrderKind('sbr')}
              >
                Strategic bombing
              </button>
            </div>
          ) : null}

          {cargoPick ? (
            <div className="movement-cargo-pick" key={cargoItemsKey}>
              <h3>
                Load from {describeTerritory(cargoPick.landId).name}
              </h3>
              {cargoItems.length === 0 ? (
                <p className="muted">No legal cargo here.</p>
              ) : (
                <UnitCountStepperList
                  key={cargoItemsKey}
                  items={cargoItems}
                  busy={busy}
                  onChange={setCargoCounts}
                />
              )}
              <div className="movement-cargo-actions">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    onCancelCargoPick()
                    setCargoCounts({})
                  }}
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={busy || cargoItems.length === 0}
                  onClick={onConfirmCargo}
                >
                  Confirm load
                </button>
              </div>
            </div>
          ) : null}

          {selectedCarrier && isCarrierStack(selectedCarrier) && !cargoPick ? (
            <div className="movement-transport-actions">
              {loadLands.length > 0 ? (
                <label className="movement-transport-label">
                  Load
                  <select
                    className="movement-select"
                    disabled={busy}
                    defaultValue=""
                    onChange={(event) => {
                      const value = event.target.value
                      if (value === '') return
                      onBeginLoadAt(Number(value))
                      event.target.value = ''
                    }}
                  >
                    <option value="">—</option>
                    {loadLands.map((id) => (
                      <option key={id} value={id}>
                        {describeTerritory(id).name}
                      </option>
                    ))}
                  </select>
                </label>
              ) : null}
              {unloadLands.length > 0 ? (
                <label className="movement-transport-label">
                  Unload
                  <select
                    className="movement-select"
                    disabled={busy}
                    defaultValue=""
                    onChange={(event) => {
                      const value = event.target.value
                      if (value === '') return
                      onUnloadAt(Number(value))
                      event.target.value = ''
                    }}
                  >
                    <option value="">—</option>
                    {unloadLands.map((id) => (
                      <option key={id} value={id}>
                        {describeTerritory(id).name}
                      </option>
                    ))}
                  </select>
                </label>
              ) : null}
            </div>
          ) : null}

          {selectedTerritoryId === null ? (
            <p className="muted">Click a territory to plan moves from it.</p>
          ) : movableStacks.length === 0 ? (
            <p className="muted">No units of yours to move in this territory.</p>
          ) : (
            <ul className="movement-list">
              {movableStacks.map(({ stack, stackIndex }) => {
                const remaining = remainingCount(selectedTerritoryId, stackIndex)
                const drafted = stackCount(stack) - remaining
                const canSelect = canSelectStackAfterDraft(stack, remaining, drafted)
                const rowChannel: CombatOrderKind =
                  phase === 'CombatMove' &&
                  combatOrderKind === 'sbr' &&
                  unitIsStrategicBomber(stack.unit) &&
                  !isCarrierStack(stack)
                    ? 'sbr'
                    : 'assault'
                const stackDests = destinationsForStack(
                  selectedTerritoryId,
                  stackIndex,
                  rowChannel,
                )
                const soleEntry =
                  stackDests.length === 1
                    ? draftEntries.find((entry) => {
                        const prefix = `${selectedTerritoryId}:${stackIndex}:`
                        return (
                          entry.key.startsWith(prefix) && entry.channel === rowChannel
                        )
                      })
                    : undefined
                const soleDraft = soleEntry?.move
                const destinations = legalMoveDestinations(
                  state,
                  selectedTerritoryId,
                  stack,
                  soleDraft,
                  rowChannel,
                )
                const isSelected =
                  selectedStack?.territoryId === selectedTerritoryId &&
                  selectedStack.layer === 'default' &&
                  selectedStack.stackIndex === stackIndex
                const labelCount = isSelected
                  ? selectedStack.selectedCount
                  : stackDraftDisplayCount(stack, remaining, drafted)
                const labelStack = stackWithCount(stack, Math.max(labelCount, 0))
                const draftedDest =
                  stackDests.length === 1 ? stackDests[0]! : undefined
                const carrierRow = isCarrierStack(stack)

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
                      disabled={busy || !canSelect}
                      aria-pressed={isSelected}
                      onClick={() =>
                        onSelectStack(
                          isSelected
                            ? null
                            : !canSelect
                              ? null
                              : {
                                  territoryId: selectedTerritoryId,
                                  layer: 'default',
                                  stackIndex,
                                  selectedCount: stackDraftDisplayCount(
                                    stack,
                                    remaining,
                                    drafted,
                                  ),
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
                      disabled={
                        busy ||
                        destinations.length === 0 ||
                        !canSelect ||
                        Boolean(cargoPick)
                      }
                      value={carrierRow ? '' : (draftedDest ?? '')}
                      onChange={(event) => {
                        const value = event.target.value
                        const moveCount =
                          isSelected && selectedStack
                            ? selectedStack.selectedCount
                            : stackDraftDisplayCount(stack, remaining, drafted)
                        const moveStack = stackWithCount(stack, Math.max(moveCount, 1))
                        onSetDestination(
                          selectedTerritoryId,
                          stackIndex,
                          moveStack,
                          value === '' ? '' : Number(value),
                        )
                      }}
                    >
                      <option value="">
                        {carrierRow
                          ? soleDraft
                            ? '— add —'
                            : '—'
                          : stackDests.length > 1
                            ? '— multiple —'
                            : '—'}
                      </option>
                      {destinations.map((destId) => {
                        const dest = describeTerritory(destId)
                        const label =
                          rowChannel === 'sbr'
                            ? `${dest.name} (factory)`
                            : dest.name
                        return (
                          <option key={destId} value={destId}>
                            {label}
                          </option>
                        )
                      })}
                    </select>
                    {soleEntry && soleDraft && soleDraft.path.length > 0 ? (
                      <ol className="movement-step-list">
                        {soleDraft.path.map((step, stepIndex) => (
                          <li
                            key={`${step.kind}-${stepIndex}`}
                            title="Right-click to truncate path here"
                            onContextMenu={(e) => {
                              e.preventDefault()
                              onTruncateDraftMoveAt(soleEntry.key, stepIndex)
                            }}
                          >
                            {describeMoveStep(step)}
                          </li>
                        ))}
                      </ol>
                    ) : null}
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
                {draftEntries.map(({ key, move, channel }) => (
                  <li key={key} className="movement-queue-item">
                    <div className="movement-queue-body">
                      <span>
                        {channel === 'sbr' ? 'SBR: ' : ''}
                        {describeUnitMove(move)}
                      </span>
                      {move.path.length > 0 ? (
                        <ol className="movement-step-list">
                          {move.path.map((step, stepIndex) => (
                            <li
                              key={`${step.kind}-${stepIndex}`}
                              title="Right-click to truncate path here"
                              onContextMenu={(e) => {
                                e.preventDefault()
                                if (!canAct || busy) return
                                onTruncateDraftMoveAt(key, stepIndex)
                              }}
                            >
                              {describeMoveStep(step)}
                            </li>
                          ))}
                        </ol>
                      ) : null}
                    </div>
                    <div className="movement-queue-buttons">
                      <button
                        type="button"
                        className="movement-queue-remove"
                        disabled={busy || move.path.length === 0}
                        aria-label={`Remove last step of ${describeUnitMove(move)}`}
                        title="Remove last step"
                        onClick={() => onRemoveLastStep(key)}
                      >
                        ↩
                      </button>
                      <button
                        type="button"
                        className="movement-queue-remove"
                        disabled={busy}
                        aria-label={`Remove ${describeUnitMove(move)}`}
                        onClick={() => onRemoveDraftMove(key)}
                      >
                        ×
                      </button>
                    </div>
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
            {queuedCount === 0
              ? 'Done — no moves'
              : `Submit ${queuedCount} queued ${
                  queuedCount === 1 ? 'move' : 'moves'
                }`}
          </button>
        </>
      )}
    </section>
  )
}

function stackAtSelectionSafe(
  state: GameState,
  selected: SelectedStack,
): UnitStack | undefined {
  return stacksAt(state, selected.territoryId, selected.layer)[selected.stackIndex]
}
