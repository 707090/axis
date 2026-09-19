import { useEffect, useState } from 'react'
import type { GameState, PhaseAction } from '../api/types'
import { describeTerritory, powerName, ruleset, structureCost, structureName, unitCost } from '../board/catalog'
import { mobilizationSites } from '../engine'
import type { UnitCountItem } from '../units/UnitCountStepperList'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import {
  buildPurchaseOrders,
  damagedOwnedStructures,
  deployCapsFromSites,
  maxAffordableCount,
  maxPurchasableCount,
  maxRepairPoints,
  purchaseOrdersCost,
  repairKey,
  seaUnitCount,
  unitCountTotal,
} from './purchase'
import './PurchasePanel.css'

type PurchasePanelProps = {
  state: GameState
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  onPurchase: (action: PhaseAction) => void
}

const UNIT_COUNT = ruleset.catalogs.units.length
const STRUCTURE_COUNT = ruleset.catalogs.structures.length

function emptyUnitCounts(): number[] {
  return Array(UNIT_COUNT).fill(0)
}

function emptyStructureCounts(): number[] {
  return Array(STRUCTURE_COUNT).fill(0)
}

function unitDomain(unitId: number): 'Land' | 'Air' | 'Sea' | undefined {
  return ruleset.catalogs.units[unitId]?.domain
}

export function PurchasePanel({ state, busy, canAct, onPurchase }: PurchasePanelProps) {
  const [unitCounts, setUnitCounts] = useState(emptyUnitCounts)
  const [structureCounts, setStructureCounts] = useState(emptyStructureCounts)
  const [repairs, setRepairs] = useState<Record<string, number>>({})
  const inPurchasePhase = state.phase === 'Purchase'
  const currentPower = state.current_power
  const availableIpc = state.ipc[currentPower] ?? 0
  const repairTargets = damagedOwnedStructures(state)

  useEffect(() => {
    setUnitCounts(emptyUnitCounts())
    setStructureCounts(emptyStructureCounts())
    setRepairs({})
  }, [currentPower, inPurchasePhase])

  const totalCost = purchaseOrdersCost(unitCounts, structureCounts, repairs)
  const remainingIpc = availableIpc - totalCost
  const deployCaps = inPurchasePhase
    ? deployCapsFromSites(mobilizationSites(state), repairs)
    : { total: 0, sea: 0 }
  const remainingTotalSlots = deployCaps.total - unitCountTotal(unitCounts)
  const remainingSeaSlots = deployCaps.sea - seaUnitCount(unitCounts, unitDomain)

  function onConfirm() {
    if (!canAct || totalCost > availableIpc) return
    if (unitCountTotal(unitCounts) > deployCaps.total) return
    if (seaUnitCount(unitCounts, unitDomain) > deployCaps.sea) return
    onPurchase({
      kind: 'Purchase',
      orders: buildPurchaseOrders(currentPower, unitCounts, structureCounts, repairs),
    })
  }

  const unitItems: UnitCountItem[] = ruleset.catalogs.units.map((unit, unitId) => {
    const count = unitCounts[unitId] ?? 0
    const cost = unitCost(unitId)
    return {
      id: String(unitId),
      name: unit.name,
      detail: `${cost} IPC`,
      max: maxPurchasableCount(
        count,
        remainingIpc,
        cost,
        remainingTotalSlots,
        remainingSeaSlots,
        unit.domain === 'Sea',
      ),
      initialCount: count,
    }
  })

  const structureItems: UnitCountItem[] = ruleset.catalogs.structures.map((_, structureId) => {
    const count = structureCounts[structureId] ?? 0
    const cost = structureCost(structureId)
    return {
      id: String(structureId),
      name: structureName(structureId),
      detail: `${cost} IPC`,
      max: maxAffordableCount(count, remainingIpc, cost),
      initialCount: count,
    }
  })

  const repairItems: UnitCountItem[] = repairTargets.map((target) => {
    const key = repairKey(target.territory, target.structure)
    const count = repairs[key] ?? 0
    return {
      id: key,
      name: `${structureName(target.structure)} — ${describeTerritory(target.territory).name}`,
      detail: `${count} / ${target.damage} damage · 1 IPC each`,
      max: maxRepairPoints(count, target.damage, remainingIpc),
      initialCount: count,
    }
  })

  const stepperKey = `${currentPower}:${inPurchasePhase}`

  return (
    <section className="panel purchase-panel">
      <div className="panel-header">
        <h2>Purchase</h2>
        <span className="purchase-power muted">{powerName(currentPower)}</span>
      </div>

      {!canAct ? (
        <p className="muted">It&apos;s not your turn.</p>
      ) : !inPurchasePhase ? (
        <p className="muted">Available during the Purchase phase.</p>
      ) : (
        <>
          <UnitCountStepperList
            key={`${stepperKey}:units`}
            items={unitItems}
            busy={busy}
            onChange={(updatedCounts) => {
              const next = emptyUnitCounts()
              for (const [id, count] of Object.entries(updatedCounts)) {
                next[Number(id)] = count
              }
              setUnitCounts(next)
            }}
          />

          {structureItems.length > 0 ? (
            <>
              <h3 className="purchase-section-heading">Structures</h3>
              <UnitCountStepperList
                key={`${stepperKey}:structures`}
                items={structureItems}
                busy={busy}
                onChange={(updatedCounts) => {
                  const next = emptyStructureCounts()
                  for (const [id, count] of Object.entries(updatedCounts)) {
                    next[Number(id)] = count
                  }
                  setStructureCounts(next)
                }}
              />
            </>
          ) : null}

          {repairItems.length > 0 ? (
            <>
              <h3 className="purchase-section-heading">Repairs</h3>
              <UnitCountStepperList
                key={`${stepperKey}:repairs:${repairItems.map((item) => item.id).join(',')}`}
                items={repairItems}
                busy={busy}
                onChange={setRepairs}
              />
            </>
          ) : null}

          <dl className="purchase-summary detail">
            <div>
              <dt>Total cost</dt>
              <dd>{totalCost} IPC</dd>
            </div>
            <div>
              <dt>Remaining</dt>
              <dd>{remainingIpc} IPC</dd>
            </div>
            <div>
              <dt>Deploy</dt>
              <dd>
                {unitCountTotal(unitCounts)} / {deployCaps.total}
                {deployCaps.sea < deployCaps.total
                  ? ` · sea ${seaUnitCount(unitCounts, unitDomain)} / ${deployCaps.sea}`
                  : ''}
              </dd>
            </div>
          </dl>

          <button
            type="button"
            className="purchase-confirm"
            disabled={
              busy ||
              totalCost > availableIpc ||
              unitCountTotal(unitCounts) > deployCaps.total ||
              seaUnitCount(unitCounts, unitDomain) > deployCaps.sea
            }
            onClick={onConfirm}
          >
            Confirm purchase
          </button>
        </>
      )}
    </section>
  )
}
