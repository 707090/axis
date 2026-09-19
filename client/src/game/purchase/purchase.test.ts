/**
 * Purchase order helpers (no WASM). Run:
 *   npx --yes tsx src/game/purchase/purchase.test.ts
 */
import { structureCost, unitCost } from '../board/catalog'
import {
  buildPurchaseOrders,
  damagedOwnedStructures,
  deployCapsFromSites,
  maxAffordableCount,
<<<<<<< HEAD
  maxPurchasableCount,
=======
  maxPurchasableUnitCount,
>>>>>>> f0215dd (Add purchase dock capacity and category helpers.)
  maxRepairPoints,
  purchaseOrdersCost,
  remainingSharedSlots,
  repairKey,
<<<<<<< HEAD
  seaUnitCount,
  unitCountTotal,
=======
  seaDeployMax,
  unitPurchaseCategory,
>>>>>>> f0215dd (Add purchase dock capacity and category helpers.)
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

<<<<<<< HEAD
const caps = deployCapsFromSites([
  { territory: 0, capacity: 3, damage: 0, can_mobilize_sea: true },
  { territory: 1, capacity: 2, damage: 0, can_mobilize_sea: false },
])
assert(caps.total === 5 && caps.sea === 3, `deploy caps total/sea, got ${caps.total}/${caps.sea}`)

const repairedCaps = deployCapsFromSites(
  [{ territory: 81, capacity: 1, damage: 2, can_mobilize_sea: true }],
  { '81:0': 1 },
)
assert(repairedCaps.total === 2 && repairedCaps.sea === 2, 'repair restores deploy capacity')

assert(unitCountTotal([2, 0, 1]) === 3, 'unit count total')
assert(seaUnitCount([2, 0, 1], (id) => (id === 2 ? 'Sea' : 'Land')) === 1, 'sea unit count')

assert(maxPurchasableCount(0, 30, 3, 2, 5, false) === 2, 'land capped by total slots')
assert(maxPurchasableCount(0, 30, 3, 5, 1, true) === 1, 'sea capped by sea slots')
assert(maxPurchasableCount(1, 0, 3, 2, 2, false) === 1, 'keep current when unaffordable')
=======
assert(unitPurchaseCategory(0) === 'land', 'infantry land')
assert(unitPurchaseCategory(4) === 'air', 'fighter air')
assert(unitPurchaseCategory(6) === 'sea', 'transport sea')

assert(seaDeployMax({} as never) === null, 'sea max stub until engine query')

assert(remainingSharedSlots(8, 6, 2) === 4, 'room = cap - (ordered - this)')
assert(remainingSharedSlots(8, 8, 0) === 0, 'full deploy cap')

assert(maxPurchasableUnitCount(0, 30, 3, 2, null, false) === 2, 'deploy slots beat IPC')
assert(maxPurchasableUnitCount(0, 3, 3, 10, null, false) === 1, 'IPC beats deploy')
assert(maxPurchasableUnitCount(1, 30, 7, 10, 0, true) === 1, 'sea slots block add')
assert(maxPurchasableUnitCount(0, 30, 7, 10, 2, true) === 2, 'sea slots allow two')
assert(maxPurchasableUnitCount(0, 30, 7, 10, null, true) === 4, 'null sea max ignores sea cap')
>>>>>>> f0215dd (Add purchase dock capacity and category helpers.)

console.log('purchase.test.ts: ok')
