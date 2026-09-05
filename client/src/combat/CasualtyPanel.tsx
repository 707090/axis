import { useEffect, useMemo, useState } from 'react'
import type { GameState, PhaseAction } from '../api/types'
import { describeTerritory, powerName, unitName } from '../board/catalog'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import {
  buildCasualtyAction,
  buildCasualtyStacks,
  casualtyPhaseLabel,
  eligibleCasualtyStacks,
  requiredCasualtySelection,
} from './casualties'
import './CasualtyPanel.css'

type CasualtyPanelProps = {
  state: GameState
  busy: boolean
  onSubmit: (action: PhaseAction) => Promise<void>
}

function emptyCounts(keys: string[]): Record<string, number> {
  return Object.fromEntries(keys.map((key) => [key, 0]))
}

export function CasualtyPanel({ state, busy, onSubmit }: CasualtyPanelProps) {
  const selection = requiredCasualtySelection(state)
  const battleTerritoryId = state.active_battle?.territory
  const battleStacks = battleTerritoryId
    ? (state.stacks[String(battleTerritoryId)] ?? [])
    : []

  const eligible = useMemo(() => {
    if (!selection) return []
    return eligibleCasualtyStacks(state)
  }, [selection?.side, state.phase, state.current_power, battleTerritoryId, battleStacks, state.active_battle])

  const eligibleKeys = eligible.map((stack) => stack.key).join('|')

  const [counts, setCounts] = useState<Record<string, number>>(() =>
    emptyCounts(eligible.map((stack) => stack.key)),
  )

  useEffect(() => {
    setCounts(emptyCounts(eligibleKeys.split('|').filter(Boolean)))
  }, [state.phase, battleTerritoryId, state.active_battle?.round, eligibleKeys])

  const selectedTotal = useMemo(() => {
    return Object.values(counts).reduce((sum, count) => sum + count, 0)
  }, [counts])

  if (!selection || !state.active_battle) {
    return null
  }

  const requiredTotal = selection.total
  const remaining = requiredTotal - selectedTotal
  const canSubmit = selectedTotal === requiredTotal
  const battleTerritory = describeTerritory(state.active_battle.territory).name
  const sideLabel = selection.side === 'Attacker' ? 'attacker' : 'defender'

  const rows = eligible.map((stack) => ({
    id: stack.key,
    name: unitName(stack.unit),
    detail: `${powerName(stack.power)} · ${stack.max} available`,
    count: counts[stack.key] ?? 0,
    max: stack.max,
  }))

  function adjustCount(id: string, delta: number) {
    setCounts((prev) => {
      const stack = eligible.find((entry) => entry.key === id)
      if (!stack) return prev

      const current = prev[id] ?? 0
      const nextCount = Math.max(0, Math.min(stack.max, current + delta))
      if (nextCount === current) return prev

      const currentTotal = Object.values(prev).reduce((sum, count) => sum + count, 0)
      if (delta > 0 && currentTotal >= requiredTotal) {
        return prev
      }

      return { ...prev, [id]: nextCount }
    })
  }

  async function onConfirm() {
    if (!canSubmit) return
    const action = buildCasualtyAction(
      state.phase,
      buildCasualtyStacks(eligible, counts),
    )
    if (!action) return
    await onSubmit(action)
  }

  return (
    <section className="panel casualty-panel">
      <div className="panel-header">
        <h2>Casualties</h2>
        <span className="casualty-phase muted">{casualtyPhaseLabel(state.phase)}</span>
      </div>

      <p className="casualty-context">
        Assign <strong>{requiredTotal}</strong> {requiredTotal === 1 ? 'hit' : 'hits'} to{' '}
        {sideLabel} units in <strong>{battleTerritory}</strong>.
      </p>

      {requiredTotal === 0 ? (
        <p className="muted">No casualties to assign.</p>
      ) : eligible.length === 0 ? (
        <p className="muted">No eligible units remain in this battle.</p>
      ) : (
        <UnitCountStepperList
          rows={rows.map((row) => ({
            ...row,
            max: Math.min(
              row.max,
              row.count + Math.max(0, remaining),
            ),
          }))}
          busy={busy}
          onAdjust={adjustCount}
        />
      )}

      <dl className="casualty-summary detail">
        <div>
          <dt>Assigned</dt>
          <dd>
            {selectedTotal} / {requiredTotal}
          </dd>
        </div>
        {requiredTotal > 0 ? (
          <div>
            <dt>Remaining</dt>
            <dd>{remaining}</dd>
          </div>
        ) : null}
      </dl>

      <button
        type="button"
        className="casualty-confirm"
        disabled={busy || !canSubmit}
        onClick={() => void onConfirm()}
      >
        {requiredTotal === 0 ? 'Continue' : 'Confirm casualties'}
      </button>
    </section>
  )
}
