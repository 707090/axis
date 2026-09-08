import { useState } from 'react'
import type { MobilizationSite, PhaseAction, PowerId, UnitStack } from '../api/types'
import { describeTerritory, powerName, unitName } from '../board/catalog'
import type { UnitCountItem } from '../units/UnitCountStepperList'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import {
  assignedAtTerritory,
  assignedForUnit,
  buildMobilizationPlacements,
  mobilizationIsComplete,
  placementKey,
} from './mobilization'
import './MobilizationPanel.css'

type MobilizationPanelProps = {
  readonly currentPower: PowerId
  readonly territories: readonly MobilizationSite[]
  readonly pendingUnits: readonly UnitStack[]
  readonly pendingStructuresCount: number
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  onMobilize: (action: PhaseAction) => void | Promise<void>
}

function emptyPlacementCounts(
  territories: readonly MobilizationSite[],
  pendingUnits: readonly UnitStack[],
): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const territory of territories) {
    for (const stack of pendingUnits) {
      counts[placementKey(territory.territory, stack)] = 0
    }
  }
  return counts
}

export function MobilizationPanel({
  currentPower,
  territories,
  pendingUnits,
  pendingStructuresCount,
  busy,
  canAct,
  onMobilize,
}: MobilizationPanelProps) {
  const [counts, setCounts] = useState<Record<string, number>>(() =>
    emptyPlacementCounts(territories, pendingUnits),
  )

  const assignedTotal = Object.values(counts).reduce((sum, count) => sum + count, 0)
  const pendingTotal = pendingUnits.reduce((sum, stack) => sum + stack.count, 0)

  const isComplete = mobilizationIsComplete(pendingUnits, counts)
  const canSubmit =
    canAct &&
    pendingStructuresCount === 0 &&
    (pendingTotal === 0 || isComplete) &&
    assignedTotal === pendingTotal

  async function onConfirm() {
    if (!canSubmit) return
    await onMobilize({
      kind: 'Mobilization',
      placements: buildMobilizationPlacements(territories, pendingUnits, counts),
      structure_placements: {},
    })
  }

  return (
    <section className="panel mobilization-panel">
      <div className="panel-header">
        <h2>Mobilization</h2>
        <span className="mobilization-power muted">{powerName(currentPower)}</span>
      </div>

      {!canAct ? (
        <p className="muted">It&apos;s not your turn.</p>
      ) : territories.length === 0 ? (
        <p className="muted">No industrial complexes are available to mobilize from.</p>
      ) : pendingTotal === 0 && pendingStructuresCount === 0 ? (
        <p className="muted">No units or structures to place.</p>
      ) : (
        <>
          {pendingStructuresCount > 0 ? (
            <p className="mobilization-warning" role="status">
              {pendingStructuresCount} purchased structure
              {pendingStructuresCount === 1 ? '' : 's'} still need placement (not supported in this
              panel yet).
            </p>
          ) : null}

          {pendingUnits.length > 0 ? (
            <p className="mobilization-summary-line">
              Place <strong>{pendingTotal}</strong> purchased{' '}
              {pendingTotal === 1 ? 'unit' : 'units'} across your industrial complexes.
            </p>
          ) : null}

          <div className="mobilization-territories">
            {territories.map((territory) => {
              const territoryAssigned = assignedAtTerritory(territory.territory, counts)
              const territoryRemaining = territory.capacity - territoryAssigned
              const territoryName = describeTerritory(territory.territory).name

              const items: UnitCountItem[] = pendingUnits.map((stack) => {
                const key = placementKey(territory.territory, stack)
                const count = counts[key] ?? 0
                const unitAssigned = assignedForUnit(stack, counts)
                const unitRemaining = stack.count - unitAssigned

                return {
                  id: key,
                  name: unitName(stack.unit),
                  detail: `${unitAssigned} / ${stack.count} assigned globally`,
                  max: count + Math.min(territoryRemaining, unitRemaining),
                  initialCount: count,
                }
              })

              return (
                <section key={territory.territory} className="mobilization-territory">
                  <div className="mobilization-territory-header">
                    <h3>{territoryName}</h3>
                    <span className="muted">
                      {territoryAssigned} / {territory.capacity} capacity
                      {territory.damage > 0 ? ` (${territory.damage} damage)` : ''}
                    </span>
                  </div>

                  {pendingUnits.length === 0 ? (
                    <p className="muted">No units to place.</p>
                  ) : (
                    <UnitCountStepperList
                      key={territory.territory}
                      items={items}
                      busy={busy}
                      onChange={(territoryCounts) => {
                        setCounts((prev) => ({
                          ...prev,
                          ...territoryCounts,
                        }))
                      }}
                    />
                  )}
                </section>
              )
            })}
          </div>

          {pendingUnits.length > 0 ? (
            <dl className="mobilization-totals detail">
              <div>
                <dt>Placed</dt>
                <dd>
                  {assignedTotal} / {pendingTotal}
                </dd>
              </div>
            </dl>
          ) : null}

          <button
            type="button"
            className="mobilization-confirm"
            disabled={busy || !canSubmit}
            onClick={() => void onConfirm()}
          >
            Confirm mobilization
          </button>
        </>
      )}
    </section>
  )
}
