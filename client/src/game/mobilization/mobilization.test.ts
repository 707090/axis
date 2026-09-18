/**
 * Mobilization structure-placement helpers (no WASM). Run:
 *   npx --yes tsx src/game/mobilization/mobilization.test.ts
 */
import { describeTerritory, ruleset } from '../board/catalog'
import {
  applyPlacementSelection,
  buildMobilizationPlacements,
  buildStructurePlacements,
  displayedPlacementRows,
  isEligibleStructureTerritory,
  mobilizationIsComplete,
  optionsForPlacementRow,
  pendingStructureCount,
  pendingStructureSlots,
  structurePlacementsComplete,
} from './mobilization'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

function territoryId(kind: 'Land' | 'Sea', minIpc: number, maxIpc = Number.POSITIVE_INFINITY): number {
  const id = ruleset.catalogs.territories.findIndex((_, index) => {
    const info = describeTerritory(index)
    return info.kind === kind && info.ipc >= minIpc && info.ipc <= maxIpc
  })
  assert(id >= 0, `missing ${kind} territory with ipc ${minIpc}..${maxIpc}`)
  return id
}

assert(pendingStructureCount([{ count: 2 }, { count: 1 }]) === 3, 'sum structure order counts')
assert(pendingStructureCount([]) === 0, 'empty structure orders')
assert(pendingStructureSlots([{ structure: 0, count: 2 }]).join(',') === '0,0', 'expand slots by count')
assert(mobilizationIsComplete([], {}), 'empty pending units are complete')
assert(structurePlacementsComplete([], 0), 'empty pending structures are complete')
assert(Object.keys(buildMobilizationPlacements([], [], {})).length === 0, 'empty unit placements payload')
assert(Object.keys(buildStructurePlacements([], [])).length === 0, 'empty structure placements payload')

const land = territoryId('Land', 1)
const sea = territoryId('Sea', 0)
const zeroIpcLand = territoryId('Land', 0, 0)

const eligibleState = {
  current_power: 0,
  control: { [land]: 0, [sea]: 0, [zeroIpcLand]: 0 },
  structures: {},
  turn_history: {
    control_at_turn_start: { [land]: 0, [sea]: 0, [zeroIpcLand]: 0 },
    combat_unloads: [],
    combat_attack_sources: {},
    fought_amphibious_seas: [],
  },
}

assert(isEligibleStructureTerritory(land, eligibleState), 'owned land with IPC is eligible')
assert(!isEligibleStructureTerritory(sea, eligibleState), 'sea is ineligible')
assert(!isEligibleStructureTerritory(zeroIpcLand, eligibleState), 'IPC 0 land is ineligible')
assert(
  !isEligibleStructureTerritory(land, {
    ...eligibleState,
    structures: { [land]: { structure: 0, damage: 0 } },
  }),
  'existing IC is ineligible',
)
assert(
  !isEligibleStructureTerritory(land, {
    ...eligibleState,
    control: { [land]: 1 },
  }),
  'foreign control is ineligible',
)
assert(
  !isEligibleStructureTerritory(land, {
    ...eligibleState,
    turn_history: {
      ...eligibleState.turn_history,
      control_at_turn_start: { [land]: 1 },
    },
  }),
  'not held at turn start is ineligible',
)

assert(displayedPlacementRows([], 0).length === 0, 'no rows when nothing pending')
assert(displayedPlacementRows([], 2).length === 1, 'one empty dropdown to start')
assert(displayedPlacementRows([], 2)[0] === null, 'first row empty')
assert(displayedPlacementRows([land], 2).length === 2, 'second dropdown after first pick')
assert(displayedPlacementRows([land, sea], 2).length === 2, 'no extra empty when full')

const afterFirst = applyPlacementSelection([], 0, land, 2)
assert(afterFirst.join(',') === String(land), 'first selection')
assert(displayedPlacementRows(afterFirst, 2)[1] === null, 'empty row appears after first pick')

const afterSecond = applyPlacementSelection(afterFirst, 1, sea, 2)
assert(afterSecond.join(',') === `${land},${sea}`, 'second selection fills all slots')
assert(displayedPlacementRows(afterSecond, 2).length === 2, 'no trailing empty when complete')

const afterClear = applyPlacementSelection(afterSecond, 0, null, 2)
assert(afterClear.join(',') === String(sea), 'clearing an earlier row keeps later picks')
assert(displayedPlacementRows(afterClear, 2).length === 2, 'empty extra returns after clear')

const options = optionsForPlacementRow([land, sea, zeroIpcLand], [land], 1)
assert(!options.includes(land), 'later dropdown omits already chosen territory')
assert(options.includes(sea) && options.includes(zeroIpcLand), 'later dropdown keeps remaining')
assert(optionsForPlacementRow([land, sea], [land], 0).includes(land), 'current row keeps its value')

assert(!structurePlacementsComplete([], 1), 'incomplete with no selections')
assert(!structurePlacementsComplete([land], 2), 'incomplete until every slot is placed')
assert(structurePlacementsComplete([land, sea], 2), 'complete when counts match')
assert(!structurePlacementsComplete([land, land], 2), 'duplicate territories are incomplete')

const placements = buildStructurePlacements([0, 0], [land, sea])
assert(Object.keys(placements).length === 2, 'one placement per selected territory')
assert(placements[String(land)]?.structure === 0 && placements[String(land)]?.damage === 0, 'first slot')
assert(placements[String(sea)]?.damage === 0, 'new placements have zero damage')

console.log('mobilization.test.ts: ok')
