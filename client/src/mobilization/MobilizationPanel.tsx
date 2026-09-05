import { useEffect, useMemo, useState } from 'react'
import type { GameState, PhaseAction, TerritoryId } from '../api/types'
import { describeTerritory, powerName, unitName } from '../board/catalog'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import {
  assignedAtTerritory,
  assignedForUnit,
  buildMobilizationPlacements,
  mobilizationIsComplete,
  mobilizationTerritories,
  mobilizationTerritoriesSignature,
  pendingPurchaseUnits,
  pendingUnitsSignature,
  placementKey,
} from './mobilization'
import './MobilizationPanel.css'

type MobilizationPanelProps = {
  state: GameState
  busy: boolean
  onMobilize: (action: PhaseAction) => Promise<void>
}

function emptyPlacementCounts(
  territories: ReturnType<typeof mobilizationTerritories>,
  pending: ReturnType<typeof pendingPurchaseUnits>,
): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const territory of territories) {
    for (const unit of pending) {
      counts[placementKey(territory.territoryId, unit.power, unit.unit)] = 0
    }
  }
  return counts
}

export function MobilizationPanel({ state, busy, onMobilize }: MobilizationPanelProps) {
  const inMobilizationPhase = state.phase === 'Mobilization'
  const pendingSignature = pendingUnitsSignature(state)
  const territorySignature = mobilizationTerritoriesSignature(state)
  const placementSignature = `${pendingSignature}::${territorySignature}`

  const territories = useMemo(
    () => mobilizationTerritories(state),
    [state.current_power, state.structures, state.control, territorySignature],
  )
  const pending = useMemo(
    () => pendingPurchaseUnits(state),
    [pendingSignature, state.pending_purchases.units],
  )
  const pendingStructures = state.pending_purchases.structures.length

  const [counts, setCounts] = useState<Record<string, number>>(() =>
    emptyPlacementCounts(territories, pending),
  )

  useEffect(() => {
    setCounts(emptyPlacementCounts(territories, pending))
  }, [inMobilizationPhase, placementSignature])

  const assignedTotal = useMemo(() => {
    return Object.values(counts).reduce((sum, count) => sum + count, 0)
  }, [counts])

  const pendingTotal = useMemo(() => {
    return pending.reduce((sum, unit) => sum + unit.total, 0)
  }, [pending])

  const isComplete = mobilizationIsComplete(pending, counts)
  const canSubmit =
    pendingStructures === 0 &&
    (pendingTotal === 0 || isComplete) &&
    assignedTotal === pendingTotal

  function adjustCount(territoryId: TerritoryId, unitKey: string, delta: number) {
    const unit = pending.find((entry) => entry.key === unitKey)
    const territory = territories.find((entry) => entry.territoryId === territoryId)
    if (!unit || !territory) return

    const key = placementKey(territoryId, unit.power, unit.unit)
    setCounts((prev) => {
      const current = prev[key] ?? 0
      const nextCount = Math.max(0, Math.min(unit.total, current + delta))
      if (nextCount === current) return prev

      const territoryAssigned = assignedAtTerritory(territoryId, prev) - current + nextCount
      if (territoryAssigned > territory.capacity) {
        return prev
      }

      const unitAssigned = assignedForUnit(unit.key, prev) - current + nextCount
      if (unitAssigned > unit.total) {
        return prev
      }

      return { ...prev, [key]: nextCount }
    })
  }

  async function onConfirm() {
    if (!canSubmit) return
    await onMobilize({
      kind: 'Mobilization',
      placements: buildMobilizationPlacements(territories, pending, counts),
      structure_placements: {},
    })
  }

  return (
    <section className="panel mobilization-panel">
      <div className="panel-header">
        <h2>Mobilization</h2>
        <span className="mobilization-power muted">{powerName(state.current_power)}</span>
      </div>

      {!inMobilizationPhase ? (
        <p className="muted">Available during the Mobilization phase.</p>
      ) : territories.length === 0 ? (
        <p className="muted">No industrial complexes are available to mobilize from.</p>
      ) : pendingTotal === 0 && pendingStructures === 0 ? (
        <p className="muted">No units or structures to place.</p>
      ) : (
        <>
          {pendingStructures > 0 ? (
            <p className="mobilization-warning" role="status">
              {pendingStructures} purchased structure
              {pendingStructures === 1 ? '' : 's'} still need placement (not supported in this
              panel yet).
            </p>
          ) : null}

          {pending.length > 0 ? (
            <p className="mobilization-summary-line">
              Place <strong>{pendingTotal}</strong> purchased{' '}
              {pendingTotal === 1 ? 'unit' : 'units'} across your industrial complexes.
            </p>
          ) : null}

          <div className="mobilization-territories">
            {territories.map((territory) => {
              const territoryAssigned = assignedAtTerritory(territory.territoryId, counts)
              const territoryRemaining = territory.capacity - territoryAssigned
              const territoryName = describeTerritory(territory.territoryId).name

              const rows = pending.map((unit) => {
                const count =
                  counts[placementKey(territory.territoryId, unit.power, unit.unit)] ?? 0
                const unitAssigned = assignedForUnit(unit.key, counts)
                const unitRemaining = unit.total - unitAssigned

                return {
                  id: unit.key,
                  name: unitName(unit.unit),
                  detail: `${unitAssigned} / ${unit.total} assigned globally`,
                  count,
                  max: count + Math.min(territoryRemaining, unitRemaining),
                }
              })

              return (
                <section key={territory.territoryId} className="mobilization-territory">
                  <div className="mobilization-territory-header">
                    <h3>{territoryName}</h3>
                    <span className="muted">
                      {territoryAssigned} / {territory.capacity} capacity
                      {territory.damage > 0 ? ` (${territory.damage} damage)` : ''}
                    </span>
                  </div>

                  {pending.length === 0 ? (
                    <p className="muted">No units to place.</p>
                  ) : (
                    <UnitCountStepperList
                      rows={rows}
                      busy={busy}
                      onAdjust={(unitKey, delta) =>
                        adjustCount(territory.territoryId, unitKey, delta)
                      }
                    />
                  )}
                </section>
              )
            })}
          </div>

          {pending.length > 0 ? (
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
