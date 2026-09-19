import { useState } from 'react'
import type { MobilizationSite, PhaseAction, PowerId, StructureOrder, TerritoryId, UnitStack } from '../api/types'
import { describeTerritory, powerName, structureName, unitName } from '../board/catalog'
import type { UnitCountItem } from '../units/UnitCountStepperList'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import {
  applyPlacementSelection,
  assignedAtTerritory,
  assignedForUnit,
  buildMobilizationPlacements,
  buildStructurePlacements,
  displayedPlacementRows,
  mobilizationIsComplete,
  optionsForPlacementRow,
  pendingStructureSlots,
  placementKey,
  structurePlacementsComplete,
} from './mobilization'
import './MobilizationPanel.css'

type MobilizationPanelProps = {
  readonly currentPower: PowerId
  readonly territories: readonly MobilizationSite[]
  readonly pendingUnits: readonly UnitStack[]
  readonly pendingStructures: readonly StructureOrder[]
  readonly pendingStructuresCount: number
  readonly eligibleStructureTerritories: readonly TerritoryId[]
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
      // Land-only panel: factory land is both producer and destination.
      counts[placementKey(territory.territory, territory.territory, stack)] = 0
    }
  }
  return counts
}

export function MobilizationPanel({
  currentPower,
  territories,
  pendingUnits,
  pendingStructures,
  pendingStructuresCount,
  eligibleStructureTerritories,
  busy,
  canAct,
  onMobilize,
}: MobilizationPanelProps) {
  const [counts, setCounts] = useState<Record<string, number>>(() =>
    emptyPlacementCounts(territories, pendingUnits),
  )
  const [structureSelections, setStructureSelections] = useState<TerritoryId[]>([])

  const assignedTotal = Object.values(counts).reduce((sum, count) => sum + count, 0)
  const pendingTotal = pendingUnits.reduce((sum, stack) => sum + stack.count, 0)
  const structureSlots = pendingStructureSlots(pendingStructures)
  const placementRows = displayedPlacementRows(structureSelections, pendingStructuresCount)

  const unitsComplete = pendingTotal === 0 || (mobilizationIsComplete(pendingUnits, counts) && assignedTotal === pendingTotal)
  const structuresComplete = structurePlacementsComplete(structureSelections, pendingStructuresCount)
  const canSubmit = canAct && unitsComplete && structuresComplete

  async function onConfirm() {
    if (!canSubmit) return
    await onMobilize({
      kind: 'Mobilization',
      placements: buildMobilizationPlacements(territories, pendingUnits, counts),
      structure_placements: buildStructurePlacements(structureSlots, structureSelections),
    })
  }

  const hasWork = pendingTotal > 0 || pendingStructuresCount > 0

  return (
    <section className="panel mobilization-panel">
      <div className="panel-header">
        <h2>Mobilization</h2>
        <span className="mobilization-power muted">{powerName(currentPower)}</span>
      </div>

      {!canAct ? (
        <p className="muted">It&apos;s not your turn.</p>
      ) : (
        <>
          {!hasWork ? (
            <p className="muted">No units or structures to place.</p>
          ) : (
            <>
              {pendingStructuresCount > 0 ? (
                <section className="mobilization-structures">
                  <p className="mobilization-summary-line">
                    Place <strong>{pendingStructuresCount}</strong> purchased{' '}
                    {pendingStructuresCount === 1 ? 'structure' : 'structures'} on eligible land.
                  </p>
                  {eligibleStructureTerritories.length === 0 ? (
                    <p className="muted">No eligible territories remain for new structures.</p>
                  ) : (
                    <ol className="mobilization-structure-list">
                      {placementRows.map((selected, index) => {
                        const structureId = structureSlots[index] ?? structureSlots[0] ?? 0
                        const options = optionsForPlacementRow(
                          eligibleStructureTerritories,
                          structureSelections,
                          index,
                        )
                        return (
                          <li key={index} className="mobilization-structure-row">
                            <label className="mobilization-structure-label">
                              <span className="mobilization-structure-name">
                                {structureName(structureId)} {index + 1}
                              </span>
                              <select
                                className="mobilization-structure-select"
                                value={selected ?? ''}
                                disabled={busy}
                                onChange={(event) => {
                                  const raw = event.target.value
                                  const value = raw === '' ? null : (Number(raw) as TerritoryId)
                                  setStructureSelections(
                                    applyPlacementSelection(
                                      structureSelections,
                                      index,
                                      value,
                                      pendingStructuresCount,
                                    ),
                                  )
                                }}
                              >
                                <option value="">Select territory…</option>
                                {options.map((territoryId) => (
                                  <option key={territoryId} value={territoryId}>
                                    {describeTerritory(territoryId).name}
                                  </option>
                                ))}
                              </select>
                            </label>
                          </li>
                        )
                      })}
                    </ol>
                  )}
                </section>
              ) : null}

              {pendingTotal > 0 && territories.length === 0 ? (
                <p className="muted">No industrial complexes are available to mobilize from.</p>
              ) : null}

              {pendingUnits.length > 0 && territories.length > 0 ? (
                <>
                  <p className="mobilization-summary-line">
                    Place <strong>{pendingTotal}</strong> purchased{' '}
                    {pendingTotal === 1 ? 'unit' : 'units'} across your industrial complexes.
                  </p>

                  <div className="mobilization-territories">
                    {territories.map((territory) => {
                      const territoryAssigned = assignedAtTerritory(territory.territory, counts)
                      const territoryRemaining = territory.capacity - territoryAssigned
                      const territoryName = describeTerritory(territory.territory).name

                      const items: UnitCountItem[] = pendingUnits.map((stack) => {
                        const key = placementKey(territory.territory, territory.territory, stack)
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
                        </section>
                      )
                    })}
                  </div>

                  <dl className="mobilization-totals detail">
                    <div>
                      <dt>Placed</dt>
                      <dd>
                        {assignedTotal} / {pendingTotal}
                      </dd>
                    </div>
                  </dl>
                </>
              ) : null}
            </>
          )}

          <button
            type="button"
            className="mobilization-confirm"
            disabled={busy || !canSubmit}
            onClick={() => void onConfirm()}
          >
            {!hasWork ? 'Done — nothing to place' : 'Confirm mobilization'}
          </button>
        </>
      )}
    </section>
  )
}
