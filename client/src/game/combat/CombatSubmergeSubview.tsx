import { useEffect, useState } from 'react'
import type { GameState, PhaseAction } from '../api/types'
import { describeTerritory, powerName, unitName } from '../board/catalog'
import type { UnitCountItem } from '../units/UnitCountStepperList'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import { DockShell } from '../ui/DockShell'
import {
  buildSubmergeAction,
  buildSubmergeStacks,
  eligibleSubmergeStacks,
  isSubmergePhase,
  submergePhaseLabel,
} from './submerge'
import './CombatSubmergeSubview.css'

export type CombatSubmergeSubviewProps = {
  state: GameState
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  compact: boolean
  expanded: boolean
  onExpandedChange: (expanded: boolean) => void
  onAction: (action: PhaseAction) => void | Promise<void>
}

function emptyCounts(keys: string[]): Record<string, number> {
  return Object.fromEntries(keys.map((key) => [key, 0]))
}

/** Combat-family dock subview for attacker/defender submerge selection. */
export function CombatSubmergeSubview({
  state,
  busy,
  canAct,
  compact,
  expanded,
  onExpandedChange,
  onAction,
}: CombatSubmergeSubviewProps) {
  const inSubmerge = isSubmergePhase(state.phase)
  const battleTerritoryId = state.active_battle?.territory
  const eligible = inSubmerge ? eligibleSubmergeStacks(state) : []
  const eligibleKeys = eligible.map((stack) => stack.key).join('|')

  const [counts, setCounts] = useState<Record<string, number>>(() =>
    emptyCounts(eligible.map((stack) => stack.key)),
  )

  useEffect(() => {
    setCounts(emptyCounts(eligibleKeys.split('|').filter(Boolean)))
  }, [state.phase, battleTerritoryId, eligibleKeys])

  if (!inSubmerge || !state.active_battle) {
    return null
  }

  const selectedTotal = Object.values(counts).reduce((sum, count) => sum + count, 0)
  const availableTotal = eligible.reduce((sum, stack) => sum + stack.max, 0)
  const battleTerritory = describeTerritory(state.active_battle.territory).name
  const sideLabel = state.phase === 'CombatAttackerSubmerge' ? 'attacker' : 'defender'
  const title = 'Submerge'
  const phaseLabel = submergePhaseLabel(state.phase)

  const items: UnitCountItem[] = eligible.map((stack) => {
    const currentCount = counts[stack.key] ?? 0
    return {
      id: stack.key,
      name: unitName(stack.unit),
      detail: `${powerName(stack.power)} · ${stack.max} available`,
      max: stack.max,
      initialCount: currentCount,
    }
  })

  async function onConfirm() {
    if (!canAct) return
    const action = buildSubmergeAction(state.phase, buildSubmergeStacks(eligible, counts))
    if (!action) return
    await onAction(action)
  }

  const collapsedContent = (
    <div className="dock-shell-toolbar">
      <span className="dock-shell-meta grow">
        {selectedTotal} / {availableTotal} subs
      </span>
    </div>
  )

  return (
    <DockShell
      className="submerge-panel"
      dataAttr="data-submerge-panel"
      compact={compact}
      expanded={expanded}
      onExpandedChange={onExpandedChange}
      collapseTitle="Tap to open submerge panel"
      collapsedContent={collapsedContent}
      headerTitle={title}
      headerMeta={phaseLabel}
    >
      {!compact ? (
        <div className="dock-shell-toolbar">
          <strong className="dock-shell-title">{title}</strong>
          <span className="dock-shell-meta grow">{phaseLabel}</span>
        </div>
      ) : null}

      {!canAct ? (
        <p className="muted">It&apos;s not your turn.</p>
      ) : (
        <>
          <p className="submerge-context">
            Choose how many eligible {sideLabel} submarines to submerge in{' '}
            <strong>{battleTerritory}</strong>. Leave all at 0 to stay surfaced.
          </p>

          {availableTotal === 0 ? (
            <p className="muted">No eligible submarines.</p>
          ) : (
            <UnitCountStepperList
              key={eligibleKeys}
              items={items}
              busy={busy}
              onChange={(updatedCounts) => setCounts(updatedCounts)}
            />
          )}

          <dl className="submerge-summary detail">
            <div>
              <dt>Submerging</dt>
              <dd>
                {selectedTotal} / {availableTotal}
              </dd>
            </div>
          </dl>

          <button
            type="button"
            className="submerge-confirm"
            disabled={busy}
            onClick={() => void onConfirm()}
          >
            {selectedTotal === 0
              ? 'Stay surfaced'
              : `Submerge ${selectedTotal} ${selectedTotal === 1 ? 'sub' : 'subs'}`}
          </button>
        </>
      )}
    </DockShell>
  )
}
