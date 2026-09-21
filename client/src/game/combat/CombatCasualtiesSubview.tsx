import { useEffect, useMemo, useState } from 'react'
import type { AttackOrder, GameState, PhaseAction, TerritoryId } from '../api/types'
import { describeTerritory, powerName, unitName } from '../board/catalog'
import { legalRetreatDestinations } from '../engine'
import type { UnitCountItem } from '../units/UnitCountStepperList'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import { DockShell } from '../ui/DockShell'
import {
  buildCasualtyAction,
  buildCasualtyStacks,
  casualtyPhaseLabel,
  eligibleCasualtyStacks,
  maxCountsForEligible,
  pressOrder,
  requiredAssignableCasualties,
  requiredCasualtySelection,
  retreatOrder,
} from './casualties'
import './CombatCasualtiesSubview.css'

export type CombatCasualtiesSubviewProps = {
  state: GameState
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  compact: boolean
  expanded: boolean
  onExpandedChange: (expanded: boolean) => void
  onAction: (action: PhaseAction) => void | Promise<void>
}

type OrderKind = 'Press' | 'Retreat'

function emptyCounts(keys: string[]): Record<string, number> {
  return Object.fromEntries(keys.map((key) => [key, 0]))
}

/** Combat-family dock subview for casualty assignment (AAA/bombard/first-strike/regular) and the press/retreat decision. */
export function CombatCasualtiesSubview({
  state,
  busy,
  canAct,
  compact,
  expanded,
  onExpandedChange,
  onAction,
}: CombatCasualtiesSubviewProps) {
  const isDecision = state.phase === 'CombatAttackerDecision'
  const selection = requiredCasualtySelection(state)
  const battleTerritoryId = state.active_battle?.territory

  const eligible = selection ? eligibleCasualtyStacks(state) : []
  const eligibleKeys = eligible.map((stack) => stack.key).join('|')
  const hitTotal = selection?.total ?? 0
  const assignTotal = requiredAssignableCasualties(hitTotal, eligible)
  const overkill = hitTotal > assignTotal
  const mustTakeAll = overkill && assignTotal > 0

  const retreatDestinations = useMemo(
    () => (isDecision ? legalRetreatDestinations(state) : []),
    [isDecision, state],
  )
  const retreatDestKey = retreatDestinations.join('|')

  const [counts, setCounts] = useState<Record<string, number>>(() => {
    if (mustTakeAll) return maxCountsForEligible(eligible)
    if (assignTotal === 0) return {}
    return emptyCounts(eligible.map((stack) => stack.key))
  })
  const [orderKind, setOrderKind] = useState<OrderKind>('Press')
  const [retreatTerritory, setRetreatTerritory] = useState<TerritoryId | null>(null)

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
    eligibleKeys,
    mustTakeAll,
    assignTotal,
  ])

  useEffect(() => {
    setOrderKind('Press')
    setRetreatTerritory(null)
  }, [state.phase, battleTerritoryId, retreatDestKey])

  const selectedTotal = Object.values(counts).reduce((sum, count) => sum + count, 0)

  if (!state.active_battle) {
    return null
  }
  if (!isDecision && !selection) {
    return null
  }

  const remaining = assignTotal - selectedTotal
  const casualtiesReady = isDecision || selectedTotal === assignTotal
  const orderReady =
    !isDecision ||
    orderKind === 'Press' ||
    (retreatTerritory !== null && retreatDestinations.includes(retreatTerritory))
  const canSubmit = casualtiesReady && orderReady
  const battleTerritory = describeTerritory(state.active_battle.territory).name
  const sideLabel = selection?.side === 'Attacker' || isDecision ? 'attacker' : 'defender'
  const wastedHits = hitTotal - assignTotal
  const title = isDecision ? 'Combat decision' : 'Casualties'
  const phaseLabel = casualtyPhaseLabel(state.phase)

  const items: UnitCountItem[] = eligible.map((stack) => {
    const currentCount = counts[stack.key] ?? 0
    const maxAllowed = mustTakeAll
      ? stack.max
      : Math.min(stack.max, currentCount + Math.max(0, remaining))
    const damaged = stack.abilities.sustain_damage === true
    const undamagedSustain = stack.abilities.sustain_damage === false
    const sustainNote = damaged
      ? ' · damaged'
      : undamagedSustain
        ? ' · 2 hits to sink'
        : ''

    return {
      id: stack.key,
      name: unitName(stack.unit),
      detail: `${powerName(stack.power)} · ${stack.shipCount} available${sustainNote}`,
      max: maxAllowed,
      initialCount: currentCount,
    }
  })

  function chosenOrder(): AttackOrder {
    if (orderKind === 'Retreat' && retreatTerritory !== null) {
      return retreatOrder(retreatTerritory)
    }
    return pressOrder()
  }

  async function onConfirm() {
    if (!canAct || !canSubmit) return
    const action = buildCasualtyAction(
      state.phase,
      isDecision ? {} : buildCasualtyStacks(eligible, counts),
      isDecision ? chosenOrder() : pressOrder(),
    )
    if (!action) return
    await onAction(action)
  }

  function onSelectOrder(kind: OrderKind) {
    setOrderKind(kind)
    if (kind === 'Press') {
      setRetreatTerritory(null)
    } else if (retreatDestinations.length === 1) {
      setRetreatTerritory(retreatDestinations[0] ?? null)
    }
  }

  const collapsedSummary = isDecision
    ? 'Press or retreat'
    : assignTotal > 0
      ? `${selectedTotal} / ${assignTotal} hits`
      : hitTotal > 0
        ? 'No eligible units'
        : 'No casualties'

  const collapsedContent = (
    <div className="dock-shell-toolbar">
      <span className="dock-shell-meta grow">{collapsedSummary}</span>
    </div>
  )

  return (
    <DockShell
      className="casualty-panel"
      dataAttr="data-casualty-panel"
      compact={compact}
      expanded={expanded}
      onExpandedChange={onExpandedChange}
      collapseTitle="Tap to open casualties panel"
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
          {!isDecision && assignTotal === 0 && hitTotal === 0 ? (
            <p className="muted">No casualties to assign.</p>
          ) : !isDecision ? (
            <p className="casualty-context">
              {assignTotal === 0 && hitTotal > 0 ? (
                <>
                  No eligible {sideLabel} units remain in <strong>{battleTerritory}</strong> to
                  take {hitTotal === 1 ? 'the hit' : `${hitTotal} hits`}; excess hits are
                  wasted.
                </>
              ) : overkill ? (
                <>
                  Assign all <strong>{assignTotal}</strong> remaining {sideLabel}{' '}
                  {assignTotal === 1 ? 'unit' : 'units'} in <strong>{battleTerritory}</strong>{' '}
                  ({wastedHits} excess {wastedHits === 1 ? 'hit' : 'hits'} wasted).
                </>
              ) : assignTotal > 0 ? (
                <>
                  Assign <strong>{assignTotal}</strong> {assignTotal === 1 ? 'hit' : 'hits'} to{' '}
                  {sideLabel} units in <strong>{battleTerritory}</strong>.
                </>
              ) : null}
            </p>
          ) : (
            <p className="casualty-context">
              Choose whether to press the attack in <strong>{battleTerritory}</strong> or retreat.
            </p>
          )}

          {!isDecision && assignTotal === 0 ? (
            hitTotal > 0 ? (
              <p className="muted">Nothing left to remove.</p>
            ) : null
          ) : !isDecision ? (
            <UnitCountStepperList
              key={eligibleKeys}
              items={items}
              busy={busy || mustTakeAll}
              onChange={(updatedCounts) => setCounts(updatedCounts)}
            />
          ) : null}

          {!isDecision && (assignTotal > 0 || hitTotal > 0) ? (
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
          ) : null}

          {isDecision ? (
            <div className="casualty-order">
              <p className="casualty-order-label">Attack order</p>
              <div className="casualty-order-options" role="group" aria-label="Attack order">
                <button
                  type="button"
                  className={
                    orderKind === 'Press'
                      ? 'casualty-order-button selected'
                      : 'casualty-order-button'
                  }
                  disabled={busy}
                  onClick={() => onSelectOrder('Press')}
                >
                  Press the attack
                </button>
                <button
                  type="button"
                  className={
                    orderKind === 'Retreat'
                      ? 'casualty-order-button selected'
                      : 'casualty-order-button'
                  }
                  disabled={busy || retreatDestinations.length === 0}
                  onClick={() => onSelectOrder('Retreat')}
                >
                  Retreat
                </button>
              </div>

              {orderKind === 'Retreat' ? (
                retreatDestinations.length === 0 ? (
                  <p className="muted casualty-retreat-hint">
                    No valid retreat destinations (beach-only attackers stay in place).
                  </p>
                ) : (
                  <ul className="casualty-retreat-list">
                    {retreatDestinations.map((territory) => {
                      const selected = territory === retreatTerritory
                      return (
                        <li key={territory}>
                          <button
                            type="button"
                            className={
                              selected
                                ? 'casualty-retreat-button selected'
                                : 'casualty-retreat-button'
                            }
                            disabled={busy}
                            onClick={() => setRetreatTerritory(territory)}
                          >
                            {describeTerritory(territory).name}
                          </button>
                        </li>
                      )
                    })}
                  </ul>
                )
              ) : null}
            </div>
          ) : null}

          <button
            type="button"
            className="casualty-confirm"
            disabled={busy || !canSubmit}
            onClick={() => void onConfirm()}
          >
            {isDecision
              ? orderKind === 'Retreat'
                ? 'Confirm retreat'
                : 'Confirm and press'
              : assignTotal === 0
                ? 'Continue'
                : 'Confirm casualties'}
          </button>
        </>
      )}
    </DockShell>
  )
}
