import { useEffect, useMemo, useState } from 'react'
import type { GameState, PhaseAction, UnitId } from '../api/types'
import { powerName, ruleset, unitCost } from '../board/catalog'
import './PurchasePanel.css'

type PurchasePanelProps = {
  state: GameState
  busy: boolean
  onPurchase: (action: PhaseAction) => void
}

const UNIT_COUNT = ruleset.catalogs.units.length

function emptyCounts(): number[] {
  return Array(UNIT_COUNT).fill(0)
}

export function PurchasePanel({ state, busy, onPurchase }: PurchasePanelProps) {
  const [counts, setCounts] = useState(emptyCounts)
  const inPurchasePhase = state.phase === 'Purchase'
  const currentPower = state.current_power
  const availableIpc = state.ipc[currentPower] ?? 0

  useEffect(() => {
    setCounts(emptyCounts())
  }, [currentPower, inPurchasePhase])

  const totalCost = useMemo(() => {
    return counts.reduce((sum, count, unitId) => sum + count * unitCost(unitId), 0)
  }, [counts])

  const remainingIpc = availableIpc - totalCost
  const hasOrders = counts.some((count) => count > 0)

  function adjustCount(unitId: UnitId, delta: number) {
    setCounts((prev) => {
      const next = [...prev]
      const current = next[unitId] ?? 0
      const updated = Math.max(0, current + delta)
      if (delta > 0) {
        const costDelta = unitCost(unitId)
        const newTotal =
          totalCost - current * costDelta + updated * costDelta
        if (newTotal > availableIpc) {
          return prev
        }
      }
      next[unitId] = updated
      return next
    })
  }

  function onConfirm() {
    if (!hasOrders || totalCost > availableIpc) return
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

  return (
    <section className="panel purchase-panel">
      <div className="panel-header">
        <h2>Purchase</h2>
        <span className="purchase-power muted">{powerName(currentPower)}</span>
      </div>

      {!inPurchasePhase ? (
        <p className="muted">Available during the Purchase phase.</p>
      ) : (
        <>
          <ul className="purchase-list">
            {ruleset.catalogs.units.map((unit, unitId) => {
              const count = counts[unitId] ?? 0
              const cost = unit.stats.cost
              const canIncrease = remainingIpc >= cost

              return (
                <li key={unitId} className="purchase-row">
                  <span className="purchase-unit-label">
                    <span className="purchase-unit-name">{unit.name}</span>
                    <span className="purchase-unit-cost muted">{cost} IPC</span>
                  </span>
                  <div className="purchase-stepper">
                    <button
                      type="button"
                      className="purchase-step"
                      aria-label={`Remove ${unit.name}`}
                      disabled={busy || count === 0}
                      onClick={() => adjustCount(unitId, -1)}
                    >
                      −
                    </button>
                    <span className="purchase-count" aria-label={`${unit.name} count`}>
                      {count}
                    </span>
                    <button
                      type="button"
                      className="purchase-step"
                      aria-label={`Add ${unit.name}`}
                      disabled={busy || !canIncrease}
                      onClick={() => adjustCount(unitId, 1)}
                    >
                      +
                    </button>
                  </div>
                </li>
              )
            })}
          </ul>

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
            disabled={busy || !hasOrders || totalCost > availableIpc}
            onClick={onConfirm}
          >
            Confirm purchase
          </button>
        </>
      )}
    </section>
  )
}
