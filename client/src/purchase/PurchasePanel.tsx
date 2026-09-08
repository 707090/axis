import { useEffect, useState } from 'react'
import type { GameState, PhaseAction } from '../api/types'
import { powerName, ruleset, unitCost } from '../board/catalog'
import type { UnitCountItem } from '../units/UnitCountStepperList'
import { UnitCountStepperList } from '../units/UnitCountStepperList'
import './PurchasePanel.css'

type PurchasePanelProps = {
  state: GameState
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  onPurchase: (action: PhaseAction) => void
}

const UNIT_COUNT = ruleset.catalogs.units.length

function emptyCounts(): number[] {
  return Array(UNIT_COUNT).fill(0)
}

export function PurchasePanel({ state, busy, canAct, onPurchase }: PurchasePanelProps) {
  const [counts, setCounts] = useState(emptyCounts)
  const inPurchasePhase = state.phase === 'Purchase'
  const currentPower = state.current_power
  const availableIpc = state.ipc[currentPower] ?? 0

  useEffect(() => {
    setCounts(emptyCounts())
  }, [currentPower, inPurchasePhase])

  const totalCost = counts.reduce((sum, count, unitId) => sum + count * unitCost(unitId), 0)

  const remainingIpc = availableIpc - totalCost

  function onConfirm() {
    if (!canAct || totalCost > availableIpc) return
    onPurchase({
      kind: 'Purchase',
      orders: {
        units: counts.flatMap((count, unitId) => {
          if (count === 0) return []
          return [
            {
              power: currentPower,
              unit: unitId,
              count,
              abilities: {},
            },
          ]
        }),
        structures: [],
        repairs: {},
      },
    })
  }

  const items: UnitCountItem[] = ruleset.catalogs.units.map((unit, unitId) => {
    const count = counts[unitId] ?? 0
    const cost = unit.stats.cost
    const maxAffordable = count + Math.floor(remainingIpc / cost)

    return {
      id: String(unitId),
      name: unit.name,
      detail: `${cost} IPC`,
      max: maxAffordable,
      initialCount: count,
    }
  })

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
            key={`${currentPower}:${inPurchasePhase}`}
            items={items}
            busy={busy}
            onChange={(updatedCounts) => {
              const next = emptyCounts()
              for (const [id, count] of Object.entries(updatedCounts)) {
                next[Number(id)] = count
              }
              setCounts(next)
            }}
          />

          <dl className="purchase-summary detail">
            <div>
              <dt>Total cost</dt>
              <dd>{totalCost} IPC</dd>
            </div>
            <div>
              <dt>Remaining</dt>
              <dd>{remainingIpc} IPC</dd>
            </div>
          </dl>

          <button
            type="button"
            className="purchase-confirm"
            disabled={busy || totalCost > availableIpc}
            onClick={onConfirm}
          >
            Confirm purchase
          </button>
        </>
      )}
    </section>
  )
}
