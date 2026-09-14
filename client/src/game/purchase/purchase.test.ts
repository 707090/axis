/**
 * Purchase order helpers (no WASM). Run:
 *   npx --yes tsx src/game/purchase/purchase.test.ts
 */
import { structureCost, unitCost } from '../board/catalog'
import {
  buildPurchaseOrders,
  damagedOwnedStructures,
  maxAffordableCount,
  maxRepairPoints,
  purchaseOrdersCost,
  repairKey,
} from './purchase'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

assert(repairKey(81, 0) === '81:0', 'repair key format')
assert(unitCost(0) === 3, 'infantry cost')
assert(structureCost(0) === 15, 'IC cost')

const mixedCost = purchaseOrdersCost([1, 0, 0], [1], { '81:0': 2 })
assert(mixedCost === 3 + 15 + 2, `mixed units/IC/repairs cost, got ${mixedCost}`)

const remaining = 24 - mixedCost
assert(remaining === 4, 'remaining IPC after mixed order')

const emptyUnits = Array(12).fill(0) as number[]
emptyUnits[0] = 1
const orders = buildPurchaseOrders(0, emptyUnits, [1, 0], { '81:0': 2, '90:0': 0 })
assert(orders.units.length === 1, 'omit zero unit rows')
assert(orders.units[0]?.unit === 0 && orders.units[0]?.count === 1, 'infantry order')
assert(orders.structures.length === 1, 'omit zero structure rows')
assert(orders.structures[0]?.structure === 0 && orders.structures[0]?.count === 1, 'IC order')
assert(orders.repairs['81:0'] === 2, 'keep positive repairs')
assert(orders.repairs['90:0'] === undefined, 'omit zero repairs')

assert(maxAffordableCount(0, 14, 15) === 0, 'cannot afford IC')
assert(maxAffordableCount(0, 15, 15) === 1, 'exactly one IC')
assert(maxAffordableCount(1, 14, 15) === 1, 'keep current when unaffordable')
assert(maxAffordableCount(0, 30, 15) === 2, 'two ICs')

assert(maxRepairPoints(0, 5, 2) === 2, 'repair capped by remaining IPC')
assert(maxRepairPoints(2, 5, 0) === 2, 'cannot increase repair with 0 IPC')
assert(maxRepairPoints(0, 5, 8) === 5, 'repair capped by damage')
assert(maxRepairPoints(4, 4, 10) === 4, 'cannot over-repair')

const damaged = damagedOwnedStructures({
  current_power: 0,
  control: { 81: 0, 90: 1, 101: 0 },
  structures: {
    81: { structure: 0, damage: 3 },
    90: { structure: 0, damage: 2 },
    101: { structure: 0, damage: 0 },
  },
})
assert(damaged.length === 1, 'only owned damaged ICs')
assert(damaged[0]?.territory === 81 && damaged[0]?.damage === 3, 'Russia IC is the repair target')

console.log('purchase.test.ts: ok')
