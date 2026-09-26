import { useEffect, useMemo, useState } from 'react'
import type { BoardLayer, GameState, PhaseAction, TerritoryId, UnitMove } from '../api/types'
import {
  describeTerritory,
  stackCount,
  stackUnit,
  unitAbbrev,
  unitIsStrategicBomber,
  unitName,
} from '../board/catalog'
import type { Geometry } from '../board/geometry'
import { formatTurnPhase } from '../turnPhase'
import { DockBreakout } from '../ui/DockBreakout'
import { DockChip, type DockChipItem } from '../ui/DockChip'
import { DockHeader } from '../ui/DockHeader'
import { MoveRemainingBadge } from './MoveRemainingBadge'
import {
  filterDraftEntries,
  listFilterActive,
  listFilterLabel,
  type ListFilter,
} from './listFilter'
import { cargoStepperId, moveTravelBudget } from './movePath'
import { PathMinis } from './PathMinis'
import {
  isCarrierStack,
  isMovePhase,
  parseDraftSlotKey,
  stacksAt,
  type CargoPickState,
  type CombatOrderKind,
  type DraftSlotKey,
  type MoveDraftAction,
  type SelectedStack,
} from './moveQueue'
import './MovementSubview.css'

export type MovementSubviewProps = {
  geometry: Geometry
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
  cargoPick: CargoPickState | null
  draft: MoveDraftAction | null
  draftEntries: readonly { key: DraftSlotKey; move: UnitMove; channel: CombatOrderKind }[]
  remainingCount: (origin: TerritoryId, stackIndex: number) => number
  combatOrderKind: CombatOrderKind
  onSelectStack: (stack: SelectedStack | null) => void
  onAdjustSelectedCount: (
    territoryId: TerritoryId,
    layer: BoardLayer,
    stackIndex: number,
    delta: number,
  ) => void
  onSetCombatOrderKind: (kind: CombatOrderKind) => void
  onRemoveDraftMove: (key: DraftSlotKey) => void
  onTruncateDraftMoveAt: (key: DraftSlotKey, pathIndex: number) => void
  onConfirmCargoLoad: (counts: Record<string, number>) => boolean
  onCancelCargoPick: () => void
  onClearDraft: () => void
  listFilter: ListFilter
  onClearListFilter: () => void
}

function queuedCount(draft: MoveDraftAction | null): number {
  if (!draft) return 0
  const assault = draft.moves.length
  const sbr = draft.kind === 'CombatMove' ? draft.strategic_bombing_moves.length : 0
  return assault + sbr
}

function chipWide(geometry: Geometry, name: string): boolean {
  return geometry.unitSilhouetteByName(name)?.aspect === 2
}

function confirmLabel(phase: GameState['phase'], count: number): string {
  if (phase === 'StrandedAircraftLanding') {
    if (count === 0) return 'Confirm landings'
    return `Confirm ${count} landing${count === 1 ? '' : 's'}`
  }
  if (count === 0) return 'End move (no orders)'
  return `Confirm ${count} move${count === 1 ? '' : 's'}`
}

/**
 * Bottom-dock subview for Combat Move / Noncombat / Stranded:
 * peel chip, Assault/SBR, cargo pick, queued path chips, confirm.
 */
export function MovementSubview({
  geometry,
  state,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onMove,
  selectedTerritoryId,
  selectedStack,
  cargoPick,
  draft,
  draftEntries,
  remainingCount,
  combatOrderKind,
  onSelectStack,
  onAdjustSelectedCount,
  onSetCombatOrderKind,
  onRemoveDraftMove,
  onTruncateDraftMoveAt,
  onConfirmCargoLoad,
  onCancelCargoPick,
  onClearDraft,
  listFilter,
  onClearListFilter,
}: MovementSubviewProps) {
  const [cargoCounts, setCargoCounts] = useState<Record<string, number>>({})
  const [focusedPeel, setFocusedPeel] = useState(false)
  const [focusedCargoId, setFocusedCargoId] = useState<string | null>(null)

  const phase = state.phase
  const inMovePhase = isMovePhase(phase)
  const title = formatTurnPhase(phase)
  const count = queuedCount(draft)
  const mode = compact ? 'mobile' : 'desktop'
  const visibleEntries = useMemo(
    () => filterDraftEntries(draftEntries, listFilter),
    [draftEntries, listFilter],
  )
  const filterOn = listFilterActive(listFilter)

  useEffect(() => {
    setCargoCounts({})
    setFocusedCargoId(null)
  }, [cargoPick?.landId, cargoPick?.candidates])

  useEffect(() => {
    setFocusedPeel(false)
  }, [selectedStack?.territoryId, selectedStack?.stackIndex])

  const selectedUnit = useMemo(() => {
    if (!selectedStack) return null
    const stack = stacksAt(state, selectedStack.territoryId, selectedStack.layer)[
      selectedStack.stackIndex
    ]
    if (!stack) return null
    const remaining = remainingCount(selectedStack.territoryId, selectedStack.stackIndex)
    return { stack, remaining }
  }, [state, selectedStack, remainingCount])

  const selectedIsBomber =
    phase === 'CombatMove' &&
    selectedUnit !== null &&
    unitIsStrategicBomber(stackUnit(selectedUnit.stack)) &&
    !isCarrierStack(selectedUnit.stack)

  const peelItem: DockChipItem | null = selectedUnit
    ? {
        id: `peel:${selectedStack!.territoryId}:${selectedStack!.stackIndex}`,
        name: unitName(stackUnit(selectedUnit.stack)),
        costLabel: unitAbbrev(stackUnit(selectedUnit.stack)),
        wide: chipWide(geometry, unitName(stackUnit(selectedUnit.stack))),
      }
    : null

  const peelQty = selectedStack?.selectedCount ?? 0
  const peelMax = selectedUnit
    ? Math.max(selectedUnit.remaining, peelQty, 1)
    : 0
  const peelCanAdd = selectedUnit !== null && peelQty < Math.max(selectedUnit.remaining, 1)

  const cargoChips = useMemo(() => {
    if (!cargoPick) return [] as { item: DockChipItem; max: number }[]
    return cargoPick.candidates.map((stack, index) => {
      const name = unitName(stack.unit)
      return {
        item: {
          id: cargoStepperId(stack, index),
          name,
          costLabel: unitAbbrev(stack.unit),
          wide: chipWide(geometry, name),
        },
        max: stack.count,
      }
    })
  }, [cargoPick])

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

  const label = confirmLabel(phase, count)
  const confirmButton = (
    <button
      type="button"
      className="movement-dock-confirm"
      disabled={busy || !canAct}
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
        {visibleEntries.map(({ key, move, channel }) => {
          const budget = moveTravelBudget(move)
          const parsed = parseDraftSlotKey(key)
          const isRowSel =
            selectedStack !== null &&
            parsed !== null &&
            selectedStack.territoryId === parsed.origin &&
            selectedStack.stackIndex === parsed.stackIndex
          return (
            <li key={key}>
              <div
                className={
                  isRowSel ? 'movement-dock-row is-selected' : 'movement-dock-row'
                }
                role={canAct ? 'button' : undefined}
                tabIndex={canAct ? 0 : undefined}
                title={canAct ? 'Select this stack on the board' : undefined}
                onClick={() => {
                  selectQueuedRow(key, move)
                }}
                onKeyDown={(e) => {
                  if (e.key !== 'Enter' && e.key !== ' ') return
                  e.preventDefault()
                  selectQueuedRow(key, move)
                }}
              >
                <div className="movement-dock-row-path">
                  <span className="movement-dock-row-unit" title={unitName(stackUnit(move.stack))}>
                    <DockChip geometry={geometry}
                      item={{
                        id: `queued:${key}`,
                        name: unitName(stackUnit(move.stack)),
                        costLabel: unitAbbrev(stackUnit(move.stack)),
                        wide: chipWide(geometry, unitName(stackUnit(move.stack))),
                      }}
                      qty={stackCount(move.stack)}
                      canAdd={false}
                      canRemove={false}
                      busy={busy}
                      mode="desktop"
                      title={`${unitName(stackUnit(move.stack))} ×${stackCount(move.stack)}`}
                    />
                  </span>
                  <PathMinis geometry={geometry}
                    state={state}
                    move={move}
                    channel={channel}
                    onTruncateAt={
                      canAct && !busy
                        ? (pathIndex) => {
                            onTruncateDraftMoveAt(key, pathIndex)
                          }
                        : undefined
                    }
                  />
                </div>
                <MoveRemainingBadge left={budget.left} max={budget.max} />
                {canAct ? (
                  <button
                    type="button"
                    className="movement-dock-row-remove"
                    disabled={busy}
                    aria-label="Remove move"
                    title="Remove"
                    onClick={(e) => {
                      e.stopPropagation()
                      onRemoveDraftMove(key)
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
              ? describeTerritory(selectedTerritoryId).name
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
                {filterOn ? listFilterLabel(listFilter) : count === 0 ? 'None' : `${count}`}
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
                  combatOrderKind === 'assault'
                    ? 'movement-dock-pill is-active'
                    : 'movement-dock-pill'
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
                    ? 'movement-dock-pill is-active'
                    : 'movement-dock-pill'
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
            <div className="movement-dock-cargo">
              <div className="dock-toolbar">
                <strong className="dock-title">
                  Load from {describeTerritory(cargoPick.landId).name}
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
                      <DockChip geometry={geometry}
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
                <DockBreakout geometry={geometry}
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
                      ? `${focusCargo.item.name} → ${describeTerritory(cargoPick.landId).name}`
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
                      Peel · {describeTerritory(selectedStack.territoryId).name}
                    </span>
                    <div className="movement-dock-chips">
                      <DockChip geometry={geometry}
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
                      <DockBreakout geometry={geometry}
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
                  </p>
                )}
              </div>

              <div className="movement-dock-queue-section">
                <div className="dock-toolbar">
                  <strong className="dock-title">Queued</strong>
                  <span
                    className={
                      filterOn ? 'dock-meta grow movement-dock-filter-active' : 'dock-meta grow'
                    }
                  >
                    {filterOn
                      ? listFilterLabel(listFilter)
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
