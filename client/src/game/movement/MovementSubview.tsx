import { useEffect, useMemo, useState } from 'react'
import type { BoardLayer, GameState, PhaseAction, TerritoryId, UnitMove } from '../api/types'
import type { GradeUnitMoveResult } from '../engine'
import { useGame } from '../GameContext'
import { formatTurnPhase, isStrandedAircraftLandingPhase } from '../turnPhase'
import { DockBreakout } from '../ui/DockBreakout'
import { Chip, chipFromUnit, type ChipItem } from '../ui/Chip'
import { DockHeader } from '../ui/DockHeader'
import { MoveRemainingBadge } from './MoveRemainingBadge'
import {
  filterDraftEntries,
  groupDraftEntriesByPath,
  listFilterActive,
  listFilterLabel,
  type ListFilter,
} from './listFilter'
import {
  cargoStepperId,
  carrierAfterPath,
  carrierLoadLands,
  carrierUnloadLands,
  moveTravelBudget,
  pathSeaTip,
  searchUnitMove,
} from './movePath'
import { PathMinis } from './PathMinis'
import {
  isCarrierStack,
  isMovePhase,
  parseDraftSlotKey,
  stackAtSelection,
  stacksAt,
  type CargoPickState,
  type DraftSlotKey,
  type MoveDraftAction,
  type SelectedStack,
} from './moveQueue'
import './MovementSubview.css'

export type MovementSubviewProps = {
  state: GameState
  busy: boolean
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onMove: (action: PhaseAction) => void | Promise<void>
} & DockMovementProps

/** Props Dock needs for the move subview (everything except state/busy/canAct/chrome). */
export type DockMovementProps = {
  selectedTerritoryId: TerritoryId | null
  selectedStack: SelectedStack | null
  /** Primary draft path for the selected stack (tip / cargo after path). */
  selectedDraftMove?: UnitMove
  /** Full graded draft batch for the selected stack (`moves` includes the selected seed). */
  gradedBatchForSelected?: { moves: UnitMove[]; selectedIndex: number }
  cargoPick: CargoPickState | null
  draft: MoveDraftAction | null
  draftEntries: readonly { key: DraftSlotKey; move: UnitMove }[]
  remainingCount: (origin: TerritoryId, stackIndex: number) => number
  destinationLayer: BoardLayer
  onSelectStack: (stack: SelectedStack | null) => void
  onAdjustSelectedCount: (
    territoryId: TerritoryId,
    layer: BoardLayer,
    stackIndex: number,
    delta: number,
  ) => void
  /** Change unit count on a queued path chip (capped by undrafted origin units). */
  onAdjustDraftMoveCount: (key: DraftSlotKey, delta: number) => void
  onSetDestinationLayer: (layer: BoardLayer) => void
  onRemoveDraftMove: (keys: readonly DraftSlotKey[]) => void
  onTruncateDraftMoveAt: (keys: readonly DraftSlotKey[], pathIndex: number) => void
  onConfirmCargoLoad: (counts: Record<string, number>) => boolean
  onCancelCargoPick: () => void
  onBeginLoadAt: (landId: TerritoryId) => boolean
  onUnloadAt: (landId: TerritoryId) => boolean
  onClearDraft: () => void
  listFilter: ListFilter
  onClearListFilter: () => void
  /** Per-move re-grade results for dock badges / confirm gate. */
  draftMoveGrades?: readonly { move: UnitMove; grade: GradeUnitMoveResult }[]
  allDraftMovesOk?: boolean
}

function queuedCount(draft: MoveDraftAction | null): number {
  if (!draft) return 0
  return draft.moves.length
}

function confirmLabel(
  phase: GameState['phase'],
  count: number,
  unresolved: { continuation: number; companion: number },
): string {
  if (unresolved.continuation + unresolved.companion > 0) {
    const parts: string[] = []
    if (unresolved.continuation > 0) parts.push(`${unresolved.continuation} incomplete`)
    if (unresolved.companion > 0) parts.push(`${unresolved.companion} need companion`)
    return `Resolve ${parts.join(', ')}`
  }
  if (isStrandedAircraftLandingPhase(phase)) {
    if (count === 0) return 'Confirm landings'
    return `Confirm ${count} landing${count === 1 ? '' : 's'}`
  }
  if (count === 0) return 'End move (no orders)'
  return `Confirm ${count} move${count === 1 ? '' : 's'}`
}

/**
 * Bottom-dock subview for Combat Move / Noncombat / Stranded:
 * peel chip, Assault/SBR, transport load/unload, cargo pick, queued path chips, confirm.
 */
export function MovementSubview({
  state,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onMove,
  selectedTerritoryId,
  selectedStack,
  selectedDraftMove,
  gradedBatchForSelected,
  cargoPick,
  draft,
  draftEntries,
  remainingCount,
  destinationLayer,
  onSelectStack,
  onAdjustSelectedCount,
  onAdjustDraftMoveCount,
  onSetDestinationLayer,
  onRemoveDraftMove,
  onTruncateDraftMoveAt,
  onConfirmCargoLoad,
  onCancelCargoPick,
  onBeginLoadAt,
  onUnloadAt,
  onClearDraft,
  listFilter,
  onClearListFilter,
  draftMoveGrades = [],
  allDraftMovesOk = true,
}: MovementSubviewProps) {
  const { config: gameConfig, queries } = useGame()
  const [cargoCounts, setCargoCounts] = useState<Record<string, number>>({})
  const [focusedPeel, setFocusedPeel] = useState(false)
  const [focusedCargoId, setFocusedCargoId] = useState<string | null>(null)
  const [focusedQueuedKey, setFocusedQueuedKey] = useState<DraftSlotKey | null>(null)

  const phase = state.phase
  const inMovePhase = isMovePhase(phase)
  const title = formatTurnPhase(phase)
  const count = queuedCount(draft)
  const mode = compact ? 'mobile' : 'desktop'
  const visibleEntries = useMemo(
    () => filterDraftEntries(draftEntries, listFilter),
    [draftEntries, listFilter],
  )
  const pathGroups = useMemo(
    () => groupDraftEntriesByPath(visibleEntries),
    [visibleEntries],
  )
  const filterOn = listFilterActive(listFilter)

  useEffect(() => {
    setCargoCounts({})
    setFocusedCargoId(null)
  }, [cargoPick?.landId, cargoPick?.candidates])

  useEffect(() => {
    setFocusedPeel(false)
  }, [selectedStack?.territoryId, selectedStack?.stackIndex])

  useEffect(() => {
    if (
      focusedQueuedKey !== null &&
      !draftEntries.some((entry) => entry.key === focusedQueuedKey)
    ) {
      setFocusedQueuedKey(null)
    }
  }, [draftEntries, focusedQueuedKey])

  const selectedUnit = useMemo(() => {
    if (!selectedStack) return null
    const stack = stacksAt(state, selectedStack.territoryId, selectedStack.layer)[
      selectedStack.stackIndex
    ]
    if (!stack) return null
    const remaining = remainingCount(selectedStack.territoryId, selectedStack.stackIndex)
    return { stack, remaining }
  }, [state, selectedStack, remainingCount])

  // Do not call isMovableStack here — board selection already gated on it, and repeating
  // WASM legalMoveDestinations on every dock render was a hang contributor.
  const selectedCarrier =
    selectedStack && selectedStack.layer === 'default'
      ? stackAtSelection(state, selectedStack)
      : undefined
  const tip =
    selectedDraftMove !== undefined
      ? pathSeaTip(selectedDraftMove)
      : selectedStack?.territoryId
  const carrierForActions =
    selectedDraftMove !== undefined && isCarrierStack(selectedDraftMove.stack)
      ? carrierAfterPath(selectedDraftMove)
      : selectedCarrier && isCarrierStack(selectedCarrier)
        ? selectedCarrier
        : undefined
  const loadLands = useMemo(() => {
    if (!inMovePhase || tip === undefined || !carrierForActions) return [] as TerritoryId[]
    const batch =
      gradedBatchForSelected && gradedBatchForSelected.moves.length > 0
        ? gradedBatchForSelected
        : {
            moves: [searchUnitMove(tip, carrierForActions, [], 'default')],
            selectedIndex: 0,
          }
    return carrierLoadLands(queries, state, batch.moves, batch.selectedIndex, phase)
  }, [inMovePhase, tip, carrierForActions, gradedBatchForSelected, queries, state, phase])
  const unloadLands = useMemo(() => {
    if (!inMovePhase || tip === undefined || !carrierForActions) return [] as TerritoryId[]
    const batch =
      gradedBatchForSelected && gradedBatchForSelected.moves.length > 0
        ? gradedBatchForSelected
        : {
            moves: [searchUnitMove(tip, carrierForActions, [], 'default')],
            selectedIndex: 0,
          }
    return carrierUnloadLands(queries, state, batch.moves, batch.selectedIndex, phase)
  }, [inMovePhase, tip, carrierForActions, gradedBatchForSelected, queries, state, phase])
  const showTransportActions =
    carrierForActions !== undefined &&
    !cargoPick &&
    (loadLands.length > 0 || unloadLands.length > 0)

  const selectedIsBomber =
    phase.kind === 'CombatMove' &&
    selectedUnit !== null &&
    gameConfig.unitCanStrategicBomb(selectedUnit.stack.unit, gameConfig.sbrEscortsInterceptors) &&
    !isCarrierStack(selectedUnit.stack)

  const peelItem: ChipItem | null = selectedUnit
    ? chipFromUnit(gameConfig, selectedUnit.stack.unit, {
        id: `peel:${selectedStack!.territoryId}:${selectedStack!.stackIndex}`,
        costLabel: gameConfig.unitAbbrev(selectedUnit.stack.unit),
      })
    : null

  const peelQty = selectedStack?.selectedCount ?? 0
  const peelMax = selectedUnit
    ? Math.max(selectedUnit.remaining, peelQty, 1)
    : 0
  const peelCanAdd = selectedUnit !== null && peelQty < Math.max(selectedUnit.remaining, 1)

  const cargoChips = useMemo(() => {
    if (!cargoPick) return [] as { item: ChipItem; max: number }[]
    return cargoPick.candidates.map((stack, index) => ({
      item: chipFromUnit(gameConfig, stack.unit, {
        id: cargoStepperId(stack, index),
        costLabel: gameConfig.unitAbbrev(stack.unit),
      }),
      max: stack.count,
    }))
  }, [cargoPick, gameConfig])

  if (!inMovePhase) return null

  async function onSubmit() {
    if (!canAct || !draft) return
    await onMove(draft)
    onClearDraft()
  }

  function adjustPeel(delta: number) {
    if (!canAct || !selectedStack || busy) return
    onAdjustSelectedCount(
      selectedStack.territoryId,
      selectedStack.layer,
      selectedStack.stackIndex,
      delta,
    )
  }

  function adjustCargo(id: string, delta: number, max: number) {
    if (!canAct || busy) return
    setCargoCounts((prev) => {
      const cur = prev[id] ?? 0
      const next = Math.max(0, Math.min(max, cur + delta))
      return { ...prev, [id]: next }
    })
  }

  function onConfirmCargo() {
    if (!onConfirmCargoLoad(cargoCounts)) return
    setCargoCounts({})
    setFocusedCargoId(null)
  }

  function selectQueuedRow(key: DraftSlotKey, move: UnitMove) {
    if (!canAct || busy) return
    const parsed = parseDraftSlotKey(key)
    if (!parsed) return
    const remaining = remainingCount(parsed.origin, parsed.stackIndex)
    onSelectStack({
      territoryId: parsed.origin,
      layer: 'default',
      stackIndex: parsed.stackIndex,
      selectedCount: Math.max(1, remaining > 0 ? remaining : move.stack.count),
    })
  }

  const unresolvedCounts = useMemo(() => {
    let continuation = 0
    let companion = 0
    for (const { grade } of draftMoveGrades) {
      if (grade.error === null) continue
      if (grade.error.kind === 'NeedsCompanion') companion += 1
      else continuation += 1
    }
    return { continuation, companion }
  }, [draftMoveGrades])

  const label = confirmLabel(phase, count, unresolvedCounts)
  const confirmButton = (
    <button
      type="button"
      className="movement-dock-confirm"
      disabled={busy || !canAct || (count > 0 && !allDraftMovesOk)}
      onClick={(e) => {
        e.stopPropagation()
        void onSubmit()
      }}
    >
      {label}
    </button>
  )

  const queueList =
    draftEntries.length === 0 ? (
      <p className="movement-dock-empty muted">No moves yet.</p>
    ) : visibleEntries.length === 0 ? (
      <p className="movement-dock-empty muted">No moves match this filter.</p>
    ) : (
      <ul className="movement-dock-queue">
        {pathGroups.map((group) => {
          const budgets = group.entries.map(({ move }) => moveTravelBudget(gameConfig, move))
          const sharedBudget =
            budgets.length > 0 &&
            budgets.every((b) => b.left === budgets[0]!.left && b.max === budgets[0]!.max)
              ? budgets[0]!
              : null
          const isRowSel =
            selectedStack !== null &&
            group.entries.some(({ key }) => {
              const parsed = parseDraftSlotKey(key)
              return (
                parsed !== null &&
                selectedStack.territoryId === parsed.origin &&
                selectedStack.stackIndex === parsed.stackIndex
              )
            })
          const first = group.entries[0]!
          const rowGrade =
            draftMoveGrades.find(
              ({ move }) =>
                move.origin === first.move.origin &&
                move.stack.unit === first.move.stack.unit &&
                move.path.length === first.move.path.length &&
                JSON.stringify(move.path) === JSON.stringify(first.move.path),
            )?.grade ?? null
          const rowStatusClass =
            rowGrade === null
              ? ''
              : rowGrade.error === null
                ? ' is-legal'
                : rowGrade.error.kind === 'NeedsCompanion'
                  ? ' is-needs-companion'
                  : ' is-needs-continuation'
          return (
            <li key={group.key}>
              <div
                className={
                  (isRowSel ? 'movement-dock-row is-selected' : 'movement-dock-row') +
                  rowStatusClass
                }
                role={canAct ? 'button' : undefined}
                tabIndex={canAct ? 0 : undefined}
                title={canAct ? 'Select a stack on this path' : undefined}
                onClick={() => {
                  selectQueuedRow(first.key, first.move)
                }}
                onContextMenu={(e) => {
                  // Chip / path RMB gestures; never show the browser menu on a queue row.
                  e.preventDefault()
                }}
                onKeyDown={(e) => {
                  if (e.key !== 'Enter' && e.key !== ' ') return
                  e.preventDefault()
                  selectQueuedRow(first.key, first.move)
                }}
              >
                <div className="movement-dock-row-path">
                  <span className="movement-dock-row-units">
                    {group.entries.map(({ key, move }) => {
                      const parsed = parseDraftSlotKey(key)
                      const isChipSel =
                        selectedStack !== null &&
                        parsed !== null &&
                        selectedStack.territoryId === parsed.origin &&
                        selectedStack.stackIndex === parsed.stackIndex
                      const remaining =
                        parsed !== null ? remainingCount(parsed.origin, parsed.stackIndex) : 0
                      const pathMax = move.stack.count + remaining
                      const canAdd = canAct && remaining > 0
                      const canRemove = canAct && move.stack.count > 1
                      const unitName = gameConfig.unitName(move.stack.unit)
                      const chipItem = chipFromUnit(gameConfig, move.stack.unit, {
                        id: `queued:${key}`,
                        costLabel: gameConfig.unitAbbrev(move.stack.unit),
                      })
                      return (
                        <span
                          key={key}
                          className={
                            isChipSel
                              ? 'movement-dock-row-unit is-selected'
                              : 'movement-dock-row-unit'
                          }
                          onClick={(e) => {
                            e.stopPropagation()
                            selectQueuedRow(key, move)
                          }}
                          onContextMenu={(e) => {
                            e.preventDefault()
                            e.stopPropagation()
                          }}
                        >
                          <Chip
                            item={chipItem}
                            qty={move.stack.count}
                            canAdd={canAdd}
                            canRemove={canRemove}
                            busy={busy || !canAct}
                            mode={mode}
                            focused={focusedQueuedKey === key}
                            title={
                              canAct
                                ? `${unitName}: path count (max ${pathMax}) · click +1 · right-click −1 · scroll/drag`
                                : `${unitName} ×${move.stack.count}`
                            }
                            onAdjust={
                              mode === 'desktop' && canAct
                                ? (delta) => onAdjustDraftMoveCount(key, delta)
                                : undefined
                            }
                            onFocus={
                              mode === 'mobile' && canAct
                                ? () =>
                                    setFocusedQueuedKey((prev) => (prev === key ? null : key))
                                : undefined
                            }
                          />
                          {compact && focusedQueuedKey === key ? (
                            <DockBreakout
                              item={chipItem}
                              qty={move.stack.count}
                              canAdd={canAdd}
                              canRemove={canRemove}
                              busy={busy || !canAct}
                              title={`${unitName} · path count`}
                              onAdjust={(delta) => onAdjustDraftMoveCount(key, delta)}
                            />
                          ) : null}
                        </span>
                      )
                    })}
                  </span>
                  <PathMinis
                    state={state}
                    move={first.move}
                    onTruncateAt={
                      canAct && !busy
                        ? (pathIndex) => {
                            onTruncateDraftMoveAt(
                              group.entries.map((entry) => entry.key),
                              pathIndex,
                            )
                          }
                        : undefined
                    }
                  />
                </div>
                {sharedBudget ? (
                  <MoveRemainingBadge left={sharedBudget.left} max={sharedBudget.max} />
                ) : null}
                {canAct ? (
                  <button
                    type="button"
                    className="movement-dock-row-remove"
                    disabled={busy}
                    aria-label={
                      group.entries.length > 1 ? 'Remove moves on this path' : 'Remove move'
                    }
                    title={group.entries.length > 1 ? 'Remove all on this path' : 'Remove'}
                    onClick={(e) => {
                      e.stopPropagation()
                      onRemoveDraftMove(group.entries.map((entry) => entry.key))
                    }}
                  >
                    ×
                  </button>
                ) : null}
              </div>
            </li>
          )
        })}
      </ul>
    )

  if (collapsed) {
    return (
      <>
        <div className="dock-toolbar">
          <strong className="dock-title">{title}</strong>
          <span className="dock-meta grow">
            {count === 0 ? 'No moves yet' : `${count} queued`}
          </span>
          {confirmButton}
        </div>
      </>
    )
  }

  const focusCargo = cargoChips.find((c) => c.item.id === focusedCargoId) ?? null

  return (
    <div className="movement-dock">
      {compact ? (
        <DockHeader
          title={title}
          meta={count === 0 ? 'No moves yet' : `${count} queued`}
          onDone={() => onExpandedChange(false)}
        />
      ) : (
        <div className="dock-toolbar">
          <strong className="dock-title">{title}</strong>
          <span className="dock-meta grow">
            {selectedTerritoryId !== null
              ? gameConfig.describeTerritory(selectedTerritoryId).name
              : count === 0
                ? 'Select a stack on the board'
                : `${count} queued`}
          </span>
        </div>
      )}

      {!canAct ? (
        <>
          <p className="muted movement-dock-hint">Observing queued moves.</p>
          <div className="movement-dock-queue-section">
            <div className="dock-toolbar">
              <strong className="dock-title">Queued</strong>
              <span
                className={
                  filterOn ? 'dock-meta grow movement-dock-filter-active' : 'dock-meta grow'
                }
              >
                {filterOn ? listFilterLabel(gameConfig, listFilter) : count === 0 ? 'None' : `${count}`}
              </span>
              {filterOn ? (
                <button
                  type="button"
                  className="movement-dock-filter-clear"
                  onClick={onClearListFilter}
                >
                  Clear filter
                </button>
              ) : null}
            </div>
            {queueList}
          </div>
        </>
      ) : (
        <>
          {selectedIsBomber ? (
            <div className="movement-dock-pills" role="group" aria-label="Combat move order type">
              <button
                type="button"
                className={
                  destinationLayer === 'default'
                    ? 'movement-dock-pill is-active'
                    : 'movement-dock-pill'
                }
                disabled={busy}
                aria-pressed={destinationLayer === 'default'}
                onClick={() => onSetDestinationLayer('default')}
              >
                Assault
              </button>
              <button
                type="button"
                className={
                  destinationLayer === 'structure_airspace'
                    ? 'movement-dock-pill is-active'
                    : 'movement-dock-pill'
                }
                disabled={busy}
                aria-pressed={destinationLayer === 'structure_airspace'}
                onClick={() => onSetDestinationLayer('structure_airspace')}
              >
                Strategic bombing
              </button>
            </div>
          ) : null}

          {cargoPick ? (
            <div className="movement-dock-cargo">
              <div className="dock-toolbar">
                <strong className="dock-title">
                  Load from {gameConfig.describeTerritory(cargoPick.landId).name}
                </strong>
                <span className="dock-meta grow" />
                <button
                  type="button"
                  className="movement-dock-cargo-cancel"
                  disabled={busy}
                  onClick={() => {
                    onCancelCargoPick()
                    setCargoCounts({})
                    setFocusedCargoId(null)
                  }}
                >
                  Cancel
                </button>
              </div>
              {cargoChips.length === 0 ? (
                <p className="muted">No legal cargo here.</p>
              ) : (
                <div className="movement-dock-chips">
                  {cargoChips.map(({ item, max }) => {
                    const qty = cargoCounts[item.id] ?? 0
                    return (
                      <Chip
                        key={item.id}
                        item={item}
                        qty={qty}
                        canAdd={qty < max}
                        canRemove={qty > 0}
                        busy={busy}
                        mode={mode}
                        focused={focusedCargoId === item.id}
                        onAdjust={
                          mode === 'desktop' ? (delta) => adjustCargo(item.id, delta, max) : undefined
                        }
                        onFocus={
                          mode === 'mobile'
                            ? () =>
                                setFocusedCargoId(focusedCargoId === item.id ? null : item.id)
                            : undefined
                        }
                      />
                    )
                  })}
                </div>
              )}
              {compact ? (
                <DockBreakout
                  item={focusCargo?.item ?? null}
                  qty={focusCargo ? (cargoCounts[focusCargo.item.id] ?? 0) : 0}
                  canAdd={
                    focusCargo
                      ? (cargoCounts[focusCargo.item.id] ?? 0) < focusCargo.max
                      : false
                  }
                  busy={busy}
                  title={
                    focusCargo
                      ? `${focusCargo.item.name} → ${gameConfig.describeTerritory(cargoPick.landId).name}`
                      : undefined
                  }
                  onAdjust={(delta) => {
                    if (!focusCargo) return
                    adjustCargo(focusCargo.item.id, delta, focusCargo.max)
                  }}
                />
              ) : null}
              <button
                type="button"
                className="movement-dock-confirm"
                disabled={busy || cargoChips.length === 0}
                onClick={onConfirmCargo}
              >
                Confirm load
              </button>
            </div>
          ) : (
            <>
              <div className="movement-dock-peel">
                {peelItem && selectedStack ? (
                  <>
                    <span className="movement-dock-peel-label muted">
                      Peel · {gameConfig.describeTerritory(selectedStack.territoryId).name}
                    </span>
                    <div className="movement-dock-chips">
                      <Chip
                        item={peelItem}
                        qty={peelQty}
                        canAdd={peelCanAdd}
                        canRemove={peelQty > 1}
                        busy={busy}
                        mode={mode}
                        focused={focusedPeel}
                        title={`${peelItem.name}: peel count (max ${peelMax})`}
                        onAdjust={mode === 'desktop' ? adjustPeel : undefined}
                        onFocus={
                          mode === 'mobile' ? () => setFocusedPeel((v) => !v) : undefined
                        }
                      />
                    </div>
                    {compact ? (
                      <DockBreakout
                        item={peelItem}
                        qty={peelQty}
                        canAdd={peelCanAdd}
                        canRemove={peelQty > 1}
                        busy={busy}
                        title={`${peelItem.name} · peel`}
                        onAdjust={adjustPeel}
                      />
                    ) : null}
                  </>
                ) : (
                  <p className="muted movement-dock-hint">
                    Select a stack on the board, peel count, then right-click a destination.
                    Transports can also Load/Unload from the dock.
                  </p>
                )}
              </div>

              {showTransportActions ? (
                <div className="movement-dock-transport" role="group" aria-label="Transport load and unload">
                  {loadLands.length > 0 ? (
                    <div className="movement-dock-transport-label">
                      <span>Load</span>
                      {/* Native <select> popups crash/hang Chromium + WebGL here; use buttons. */}
                      <div className="movement-dock-pills" role="group" aria-label="Load from land">
                        {loadLands.map((id) => (
                          <button
                            key={id}
                            type="button"
                            className="movement-dock-pill"
                            disabled={busy}
                            onClick={() => onBeginLoadAt(id)}
                          >
                            {gameConfig.describeTerritory(id).name}
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : null}
                  {unloadLands.length > 0 ? (
                    <div className="movement-dock-transport-label">
                      <span>Unload</span>
                      <div className="movement-dock-pills" role="group" aria-label="Unload to land">
                        {unloadLands.map((id) => (
                          <button
                            key={id}
                            type="button"
                            className="movement-dock-pill"
                            disabled={busy}
                            onClick={() => onUnloadAt(id)}
                          >
                            {gameConfig.describeTerritory(id).name}
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : null}
                </div>
              ) : null}

              <div className="movement-dock-queue-section">
                <div className="dock-toolbar">
                  <strong className="dock-title">Queued</strong>
                  <span
                    className={
                      filterOn ? 'dock-meta grow movement-dock-filter-active' : 'dock-meta grow'
                    }
                  >
                    {filterOn
                      ? listFilterLabel(gameConfig, listFilter)
                      : count === 0
                        ? 'None'
                        : `${count}`}
                  </span>
                  {filterOn ? (
                    <button
                      type="button"
                      className="movement-dock-filter-clear"
                      disabled={busy}
                      onClick={onClearListFilter}
                    >
                      Clear filter
                    </button>
                  ) : null}
                </div>
                {queueList}
              </div>

              {confirmButton}
            </>
          )}
        </>
      )}
    </div>
  )
}
