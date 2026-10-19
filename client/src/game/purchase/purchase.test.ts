/**
 * Purchase order helpers (no WASM). Run:
 *   npx --yes tsx src/game/purchase/purchase.test.ts
 */
import { loadTestGameConfig } from '../board/testGameConfig'
import {
  buildPurchaseOrders,
  countsFromPurchaseOrders,
  damagedOwnedStructures,
  deployCapsFromSites,
  maxAffordableCount,
  maxPurchasableCount,
  maxRepairPoints,
  powerOwnsTech,
  purchaseOrdersCost,
  repairKey,
  seaUnitCount,
  structureRepairIpcCost,
  unitCountTotal,
  unitPurchaseCategory,
} from './purchase'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const gameConfig = loadTestGameConfig()

assert(repairKey(81, 0) === '81:0', 'repair key format')
assert(gameConfig.unitCost(0) === 3, 'infantry cost')
assert(gameConfig.structureCost(0) === 15, 'IC cost')

const mixedCost = purchaseOrdersCost(gameConfig, [1, 0, 0], [1], { '81:0': 2 })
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

const hydrated = countsFromPurchaseOrders(orders, emptyUnits.length, 2)
assert(hydrated.unitCounts[0] === 1, 'hydrate infantry count')
assert(hydrated.structureCounts[0] === 1, 'hydrate IC count')
assert(hydrated.repairs['81:0'] === 2, 'hydrate repairs')
assert(hydrated.repairs['90:0'] === undefined, 'hydrate omits zero repairs')
const roundTrip = buildPurchaseOrders(
  0,
  hydrated.unitCounts,
  hydrated.structureCounts,
  hydrated.repairs,
)
assert(roundTrip.units[0]?.count === 1, 'round-trip unit count')
assert(roundTrip.structures[0]?.count === 1, 'round-trip structure count')
assert(roundTrip.repairs['81:0'] === 2, 'round-trip repairs')

assert(maxAffordableCount(0, 14, 15) === 0, 'cannot afford IC')
assert(maxAffordableCount(0, 15, 15) === 1, 'exactly one IC')
assert(maxAffordableCount(1, 14, 15) === 1, 'keep current when unaffordable')
assert(maxAffordableCount(0, 30, 15) === 2, 'two ICs')

assert(maxRepairPoints(0, 5, 2) === 2, 'repair capped by remaining IPC')
assert(maxRepairPoints(2, 5, 0) === 2, 'cannot increase repair with 0 IPC')
assert(maxRepairPoints(0, 5, 8) === 5, 'repair capped by damage')
assert(maxRepairPoints(4, 4, 10) === 4, 'cannot over-repair')

assert(structureRepairIpcCost(2, false) === 2, 'full repair price')
assert(structureRepairIpcCost(2, true) === 1, 'half repair price even')
assert(structureRepairIpcCost(3, true) === 2, 'half repair price odd rounds up')
assert(purchaseOrdersCost(gameConfig, [], [], { '81:0': 4 }, true) === 2, 'IFP repair order cost')
assert(maxRepairPoints(0, 5, 2, true) === 4, 'IFP: 2 IPC buys 4 damage')
assert(maxRepairPoints(2, 5, 0, true) === 2, 'IFP: cannot increase with 0 rem IPC')
assert(maxRepairPoints(0, 5, 1, true) === 2, 'IFP: 1 IPC buys 2 damage')
assert(powerOwnsTech({ techs: { '0': [7] } }, 0, 7), 'power owns IFP')
assert(!powerOwnsTech({ techs: { '0': [0] } }, 0, 7), 'power lacks IFP')
assert(!powerOwnsTech({ techs: {} }, 0, 7), 'missing techs key')

const damaged = damagedOwnedStructures(gameConfig, {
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

assert(unitPurchaseCategory(gameConfig, 0) === 'land', 'infantry land')
assert(unitPurchaseCategory(gameConfig, 4) === 'air', 'fighter air')
assert(unitPurchaseCategory(gameConfig, 11) === 'sea', 'transport sea')
assert(unitPurchaseCategory(gameConfig, 6) === 'sea', 'submarine sea')

// Catalog id order is the canonical dock order (land → air → sea, transport last).
assert(
  [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11].map((id) => gameConfig.unitName(id)).join(',') ===
    'Infantry,Artillery,Tank,Antiaircraft Artillery,Fighter,Bomber,Submarine,Destroyer,Cruiser,Aircraft Carrier,Battleship,Transport',
  'catalog unit order matches purchase chip order',
)

console.log('purchase.test.ts: ok')
