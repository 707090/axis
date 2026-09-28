import { useEffect, useMemo, useState } from 'react'
import type { GameState, PhaseAction, UnitStack } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import type { Geometry } from '../board/geometry'
import { abilityIsActive, enemyHasAbility, submergeSelection } from '../engine'
import { useEngineQueries } from '../engine/EngineQueriesContext'
import { stacksAt } from '../movement/moveQueue'
import { DockBreakout } from '../ui/DockBreakout'
import { Chip, chipFromUnit } from '../ui/Chip'
import { DockHeader } from '../ui/DockHeader'
import { BattleReadoutView } from './BattleReadoutView'
import {
  SUBMERGE_ASW_BLOCKED_TOOLTIP,
  buildSubmergeAction,
  buildSubmergeStacks,
  catalogSubmersibleCandidates,
  classifySubmergeChips,
  eligibleSubmergeStacks,
  emptySubmergeCounts,
  isSubmergePhase,
  submergePhaseLabel,
  type SubmergeChipRow,
} from './submerge'
import './CombatSubmergeSubview.css'

export type CombatSubmergeSubviewProps = {
  gameConfig: GameConfig
  geometry: Geometry
  state: GameState
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onAction: (action: PhaseAction) => void | Promise<void>
}

function powerAlliance(gameConfig: GameConfig, power: number) {
  return gameConfig.catalogs.powers[power]?.alliance
}

function toWireStack(row: SubmergeChipRow): UnitStack {
  return {
    power: row.power,
    unit: row.unit,
    count: row.shipCount,
    abilities: row.abilities,
  }
}

/** Combat-family dock subview for attacker/defender submerge selection. */
export function CombatSubmergeSubview({
  gameConfig,
  geometry,
  state,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onAction,
}: CombatSubmergeSubviewProps) {
  const queries = useEngineQueries()
  const inSubmerge = isSubmergePhase(state.phase)
  const battleTerritoryId = state.active_battle?.territory

  const eligible = useMemo(() => {
    if (!inSubmerge) return []
    return eligibleSubmergeStacks(submergeSelection(queries, state))
  }, [inSubmerge, queries, state])

  const candidates = useMemo(() => {
    if (!inSubmerge || battleTerritoryId === undefined) return []
    return catalogSubmersibleCandidates(
      stacksAt(state, battleTerritoryId, 'default'),
      state.phase,
      state.current_power,
      (power) => powerAlliance(gameConfig, power),
      (unit) => gameConfig.unitHasAbility(unit, 'Submersible'),
    )
  }, [inSubmerge, battleTerritoryId, state, gameConfig])

  const chips = useMemo(() => classifySubmergeChips(candidates, eligible), [candidates, eligible])
  const chipKeys = chips.map((row) => `${row.key}:${row.selectable ? '1' : '0'}`).join('|')
  const selectable = useMemo(() => chips.filter((row) => row.selectable), [chips])

  const [counts, setCounts] = useState<Record<string, number>>(() => emptySubmergeCounts(chips))
  const [focusedId, setFocusedId] = useState<string | null>(null)

  useEffect(() => {
    setCounts(emptySubmergeCounts(chips))
    setFocusedId(null)
  }, [state.phase, battleTerritoryId, chipKeys])

  if (!inSubmerge || !state.active_battle) {
    return null
  }

  const holderSide = state.phase === 'CombatAttackerSubmerge' ? 'Attacker' : 'Defender'
  const aswBlocks = enemyHasAbility(queries, state, holderSide, 'AntiSubmarine')
  const selectedTotal = Object.values(counts).reduce((sum, count) => sum + count, 0)
  const availableTotal = selectable.reduce((sum, stack) => sum + stack.max, 0)
  const battleTerritory = gameConfig.describeTerritory(state.active_battle.territory).name
  const sideLabel = state.phase === 'CombatAttackerSubmerge' ? 'attacker' : 'defender'
  const title = 'Submerge'
  const phaseLabel = submergePhaseLabel(state.phase)
  const chipMode = compact ? 'mobile' : 'desktop'
  const controlsLocked = busy || !canAct

  const chipViews = chips.map((row) => {
    const qty = counts[row.key] ?? 0
    const name = gameConfig.unitName(row.unit)
    const wire = toWireStack(row)
    const submersibleActive = row.selectable && abilityIsActive(queries, state, wire, 'Submersible')
    const selectableNow = row.selectable && submersibleActive
    const blocked = !selectableNow
    const item = chipFromUnit(gameConfig, row.unit, {
      id: row.key,
      costLabel: gameConfig.unitAbbrev(row.unit),
    })
    const tip = blocked
      ? aswBlocks || !row.selectable
        ? `${name}: ${SUBMERGE_ASW_BLOCKED_TOOLTIP}`
        : `${name} can’t submerge`
      : undefined
    return {
      item,
      qty,
      canAdd: selectableNow && qty < row.max,
      canRemove: selectableNow && qty > 0,
      enabled: canAct && selectableNow,
      title: tip,
      blocked,
      detail: `${gameConfig.powerName(row.power)} · ${row.shipCount} available`,
    }
  })

  const focusChip = chipViews.find((c) => c.item.id === focusedId) ?? null

  function adjust(key: string, delta: number) {
    if (!canAct || busy) return
    setCounts((prev) => {
      const row = selectable.find((entry) => entry.key === key)
      if (!row) return prev
      const current = prev[key] ?? 0
      const nextCount = Math.max(0, Math.min(row.max, current + delta))
      if (nextCount === current) return prev
      return { ...prev, [key]: nextCount }
    })
  }

  async function onConfirm() {
    if (!canAct) return
    const action = buildSubmergeAction(state.phase, buildSubmergeStacks(selectable, counts))
    if (!action) return
    await onAction(action)
  }

  const confirmLabel =
    selectedTotal === 0
      ? 'Stay surfaced'
      : `Submerge ${selectedTotal} ${selectedTotal === 1 ? 'sub' : 'subs'}`

  const confirmButton = (
    <button
      type="button"
      className="submerge-confirm"
      disabled={busy || !canAct}
      onClick={(e) => {
        e.stopPropagation()
        void onConfirm()
      }}
    >
      {confirmLabel}
    </button>
  )

  if (collapsed) {
    return (
      <div className="dock-toolbar">
        <span className="dock-meta grow">
          {selectedTotal} / {availableTotal} subs
        </span>
        {confirmButton}
      </div>
    )
  }

  return (
    <>
      {compact ? (
        <DockHeader title={title} meta={phaseLabel} onDone={() => onExpandedChange(false)} />
      ) : (
        <div className="dock-toolbar">
          <strong className="dock-title">{title}</strong>
          <span className="dock-meta grow">{phaseLabel}</span>
        </div>
      )}

      <BattleReadoutView gameConfig={gameConfig} geometry={geometry} state={state} />

      {!canAct ? <p className="muted">It&apos;s not your turn — viewing only.</p> : null}

      <p className="submerge-context">
        Choose how many {sideLabel} submarines to submerge in <strong>{battleTerritory}</strong>.
        Leave all at 0 to stay surfaced.
      </p>

      {chips.length === 0 ? (
        <p className="muted">No submarines in this battle.</p>
      ) : (
        <>
          <div className="submerge-dock-chips">
            {chipViews.map(({ item, qty, canAdd, canRemove, enabled, title: tip }) => (
              <Chip geometry={geometry}
                key={item.id}
                item={item}
                qty={qty}
                canAdd={canAdd}
                canRemove={canRemove}
                enabled={enabled}
                busy={controlsLocked}
                mode={chipMode}
                focused={focusedId === item.id}
                title={tip}
                onAdjust={chipMode === 'desktop' ? (delta) => adjust(item.id, delta) : undefined}
                onFocus={
                  chipMode === 'mobile'
                    ? () => setFocusedId(focusedId === item.id ? null : item.id)
                    : undefined
                }
              />
            ))}
          </div>
          {compact ? (
            <DockBreakout geometry={geometry}
              item={focusChip && !focusChip.blocked ? focusChip.item : null}
              title={
                focusChip && !focusChip.blocked
                  ? `${focusChip.item.name} · ${focusChip.detail}`
                  : undefined
              }
              qty={focusChip?.qty ?? 0}
              canAdd={focusChip?.canAdd ?? false}
              canRemove={focusChip?.canRemove ?? false}
              busy={controlsLocked || Boolean(focusChip?.blocked)}
              onAdjust={(delta) => {
                if (!focusChip || focusChip.blocked) return
                adjust(focusChip.item.id, delta)
              }}
            />
          ) : null}
        </>
      )}

      <dl className="submerge-summary detail">
        <div>
          <dt>Submerging</dt>
          <dd>
            {selectedTotal} / {availableTotal}
          </dd>
        </div>
      </dl>

      {confirmButton}
    </>
  )
}
