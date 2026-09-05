import { useEffect, useMemo, useState } from 'react'
import type { GameState, PhaseAction } from '../api/types'
import { describeTerritory, powerName, unitName } from '../board/catalog'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import {
  buildCasualtyAction,
  buildCasualtyStacks,
  casualtyPhaseLabel,
  eligibleCasualtyStacks,
  maxCountsForEligible,
  requiredAssignableCasualties,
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
  const hitTotal = selection?.total ?? 0
  const assignTotal = requiredAssignableCasualties(hitTotal, eligible)
  const overkill = hitTotal > assignTotal
  const mustTakeAll = overkill && assignTotal > 0

  const [counts, setCounts] = useState<Record<string, number>>(() => {
    if (mustTakeAll) return maxCountsForEligible(eligible)
    if (assignTotal === 0) return {}
    return emptyCounts(eligible.map((stack) => stack.key))
  })

  useEffect(() => {
    if (mustTakeAll) {
      setCounts(maxCountsForEligible(eligible))
      return
    }
    if (assignTotal === 0) {
      setCounts({})
      return
    }
    setCounts(emptyCounts(eligibleKeys.split('|').filter(Boolean)))
  }, [
    state.phase,
    battleTerritoryId,
    state.active_battle?.round,
    eligibleKeys,
    mustTakeAll,
    assignTotal,
  ])

  const selectedTotal = useMemo(() => {
    return Object.values(counts).reduce((sum, count) => sum + count, 0)
  }, [counts])

  if (!selection || !state.active_battle) {
    return null
  }

  const remaining = assignTotal - selectedTotal
  const canSubmit = selectedTotal === assignTotal
  const battleTerritory = describeTerritory(state.active_battle.territory).name
  const sideLabel = selection.side === 'Attacker' ? 'attacker' : 'defender'
  const wastedHits = hitTotal - assignTotal

  const rows = eligible.map((stack) => ({
    id: stack.key,
    name: unitName(stack.unit),
    detail: `${powerName(stack.power)} · ${stack.max} available`,
    count: counts[stack.key] ?? 0,
    max: stack.max,
  }))

  function adjustCount(id: string, delta: number) {
    if (mustTakeAll) return
    setCounts((prev) => {
      const stack = eligible.find((entry) => entry.key === id)
      if (!stack) return prev

      const current = prev[id] ?? 0
      const nextCount = Math.max(0, Math.min(stack.max, current + delta))
      if (nextCount === current) return prev

      const currentTotal = Object.values(prev).reduce((sum, count) => sum + count, 0)
      if (delta > 0 && currentTotal >= assignTotal) {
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
        {assignTotal === 0 && hitTotal > 0 ? (
          <>
            No eligible {sideLabel} units remain in <strong>{battleTerritory}</strong> to take{' '}
            {hitTotal === 1 ? 'the hit' : `${hitTotal} hits`}; excess hits are wasted.
          </>
        ) : overkill ? (
          <>
            Assign all <strong>{assignTotal}</strong> remaining {sideLabel}{' '}
            {assignTotal === 1 ? 'unit' : 'units'} in <strong>{battleTerritory}</strong> (
            {wastedHits} excess {wastedHits === 1 ? 'hit' : 'hits'} wasted).
          </>
        ) : (
          <>
            Assign <strong>{assignTotal}</strong> {assignTotal === 1 ? 'hit' : 'hits'} to{' '}
            {sideLabel} units in <strong>{battleTerritory}</strong>.
          </>
        )}
      </p>

      {assignTotal === 0 ? (
        <p className="muted">
          {hitTotal === 0 ? 'No casualties to assign.' : 'Nothing left to remove.'}
        </p>
      ) : (
        <UnitCountStepperList
          rows={
            mustTakeAll
              ? rows
              : rows.map((row) => ({
                  ...row,
                  max: Math.min(
                    row.max,
                    row.count + Math.max(0, remaining),
                  ),
                }))
          }
          busy={busy || mustTakeAll}
          onAdjust={adjustCount}
        />
      )}

      <dl className="casualty-summary detail">
        <div>
          <dt>Assigned</dt>
          <dd>
            {selectedTotal} / {assignTotal}
          </dd>
        </div>
        {hitTotal > 0 ? (
          <div>
            <dt>Hits</dt>
            <dd>
              {hitTotal}
              {wastedHits > 0 ? ` (${wastedHits} wasted)` : ''}
            </dd>
          </div>
        ) : null}
        {assignTotal > 0 && !mustTakeAll ? (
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
        {assignTotal === 0 ? 'Continue' : 'Confirm casualties'}
      </button>
    </section>
  )
}
