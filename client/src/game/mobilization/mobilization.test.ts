/**
 * Mobilization helpers (no WASM). Run:
 *   npx --yes tsx src/game/mobilization/mobilization.test.ts
 */
import { catalogEntryIds } from '../board/gameConfig'
import { loadTestGameConfig } from '../board/testGameConfig'
import {
  applyPlacementSelection,
  allDeployableZones,
  assignedAtSite,
  assignedForUnit,
  buildMobilizationPlacements,
  buildStructurePlacements,
  countsFromMobilizationPlacements,
  structureSelectionsFromPlacements,
  compareMobilizationSites,
  destinationsForSite,
  displayedPlacementRows,
  draftStacksAtDest,
  isAircraftCarrierUnit,
  isEligibleStructureTerritory,
  mobilizationIsComplete,
  optionsForPlacementRow,
  parsePlacementKey,
  pendingStructureCount,
  pendingStructureSlots,
  placementKey,
  producersForZone,
  remainingForUnit,
  resolveProducer,
  siteCanDeployTo,
  structurePlacementsComplete,
  toggleStructurePick,
  unitAllowedAt,
  type MobilizeDest,
} from './mobilizationHelpers'
import type { GameState, MobilizationSite, UnitStack } from '../api/types'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const gameConfig = loadTestGameConfig()

function territoryId(kind: 'Land' | 'Sea', minIpc: number, maxIpc = Number.POSITIVE_INFINITY): number {
  const id = catalogEntryIds(gameConfig.rules.board.territories ?? {}).find((index) => {
    const info = gameConfig.describeTerritory(index)
    return info.kind === kind && info.ipc >= minIpc && info.ipc <= maxIpc
  })
  assert(id !== undefined, `missing ${kind} territory with ipc ${minIpc}..${maxIpc}`)
  return id
}

function coastalLandWithSea(): { land: number; sea: number } {
  for (const id of catalogEntryIds(gameConfig.rules.board.territories ?? {})) {
    if (gameConfig.describeTerritory(id).kind !== 'Land') continue
    const sea = gameConfig.adjacentTerritories(id).find((adj) => gameConfig.describeTerritory(adj).kind === 'Sea')
    if (sea !== undefined) return { land: id, sea }
  }
  throw new Error('no coastal land with adjacent sea')
}

assert(pendingStructureCount([{ count: 2 }, { count: 1 }]) === 3, 'sum structure order counts')
assert(pendingStructureCount([]) === 0, 'empty structure orders')
assert(pendingStructureSlots([{ structure: 0, count: 2 }]).join(',') === '0,0', 'expand slots by count')
assert(mobilizationIsComplete([], {}), 'empty pending units are complete')
assert(structurePlacementsComplete([], 0), 'empty pending structures are complete')
assert(Object.keys(buildMobilizationPlacements([], [], {})).length === 0, 'empty unit placements payload')
assert(Object.keys(buildStructurePlacements([], [])).length === 0, 'empty structure placements payload')

function site(territory: number, capacity = 1): MobilizationSite {
  return { territory, capacity, damage: 0, can_mobilize_sea: false }
}

// Capitals first; then capacity desc; then name. Territory ids are 1942 catalog.
const easternUs = site(90, 8)
const japan = site(111, 5)
const westernUs = site(158, 10)
const france = site(96, 6)
const borneo = site(75, 4)
const caucasus = site(81, 4)
const sortedSites = [france, caucasus, westernUs, borneo, japan, easternUs].sort(
  (a, b) => compareMobilizationSites(gameConfig, a, b),
)
assert(
  sortedSites.map((s) => s.territory).join(',') === '90,111,158,96,75,81',
  'sites: capital first, then capacity desc, then name',
)
assert(compareMobilizationSites(gameConfig, japan, westernUs) < 0, 'capital before higher-capacity non-capital')
assert(compareMobilizationSites(gameConfig, westernUs, france) < 0, 'higher capacity before lower')
assert(compareMobilizationSites(gameConfig, borneo, caucasus) < 0, 'same capacity sorts by name')

const land = territoryId('Land', 1)
const sea = territoryId('Sea', 0)
const zeroIpcLand = territoryId('Land', 0, 0)

const eligibleState = {
  current_power: 0,
  control: { [land]: 0, [sea]: 0, [zeroIpcLand]: 0 },
  structures: {},
  turn_history: {
    control_at_turn_start: { [land]: 0, [sea]: 0, [zeroIpcLand]: 0 },
    sea_friendly_at_turn_start: [sea],
    combat_unloads: [],
    materialized_combat_unload_lands: [],
    combat_attack_sources: {},
    concluded_combats: [],
    disengaged_territories: [],
  },
}

assert(isEligibleStructureTerritory(gameConfig, land, eligibleState), 'owned land with IPC is eligible')
assert(!isEligibleStructureTerritory(gameConfig, sea, eligibleState), 'sea is ineligible')
assert(!isEligibleStructureTerritory(gameConfig, zeroIpcLand, eligibleState), 'IPC 0 land is ineligible')
assert(
  !isEligibleStructureTerritory(gameConfig, land, {
    ...eligibleState,
    structures: { [land]: { structure: 0, damage: 0 } },
  }),
  'existing IC is ineligible',
)
assert(
  !isEligibleStructureTerritory(gameConfig, land, {
    ...eligibleState,
    control: { [land]: 1 },
  }),
  'foreign control is ineligible',
)
assert(
  !isEligibleStructureTerritory(gameConfig, land, {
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

assert(toggleStructurePick([], land, 2).join(',') === String(land), 'toggle adds first pick')
assert(toggleStructurePick([land], land, 2).length === 0, 'toggle removes pick')
assert(toggleStructurePick([land], sea, 2).join(',') === `${land},${sea}`, 'toggle adds second')
assert(toggleStructurePick([land, sea], zeroIpcLand, 2).join(',') === `${land},${sea}`, 'toggle ignores when full')

const { land: coast, sea: adjSea } = coastalLandWithSea()
const siteA: MobilizationSite = {
  territory: coast,
  capacity: 10,
  damage: 0,
  can_mobilize_sea: true,
}
const inlandLand = territoryId('Land', 1)
const siteB: MobilizationSite = {
  territory: inlandLand === coast ? land : inlandLand,
  capacity: 3,
  damage: 0,
  can_mobilize_sea: false,
}
// Ensure siteB is a distinct land from coast when possible
const sites: MobilizationSite[] =
  siteB.territory === coast
    ? [siteA]
    : [siteA, siteB]

const dests = destinationsForSite(gameConfig, siteA)
assert(dests.some((d) => d.id === coast && d.kind === 'Land'), 'site includes own land')
assert(dests.some((d) => d.id === adjSea && d.kind === 'Sea'), 'coastal site includes adjacent sea')
assert(siteCanDeployTo(gameConfig, siteA, adjSea), 'siteCanDeployTo sea')
assert(!siteCanDeployTo(gameConfig, siteA, zeroIpcLand) || destinationsForSite(gameConfig, siteA).some((d) => d.id === zeroIpcLand), 'non-adjacent land not reachable unless same')

const zones = allDeployableZones(gameConfig, sites)
assert(zones.some((z) => z.id === coast), 'allDeployableZones includes IC land')
assert(zones.some((z) => z.id === adjSea), 'allDeployableZones includes sea')

assert(producersForZone(gameConfig, sites, adjSea).every((s) => s.can_mobilize_sea), 'sea producers are coastal')
assert(resolveProducer(gameConfig, sites, coast, null)?.territory === coast || resolveProducer(gameConfig, sites, coast, null) !== null, 'resolveProducer land')
assert(resolveProducer(gameConfig, sites, adjSea, coast)?.territory === coast, 'resolveProducer keeps current when valid')

const stack: UnitStack = { power: 0, unit: 0, count: 3, abilities: {} }
const seaStack: UnitStack = { power: 0, unit: 7, count: 1, abilities: {} }
const keyLand = placementKey(coast, coast, stack)
const keySea = placementKey(coast, adjSea, seaStack)
assert(keyLand === `${coast}|${coast}|0|0`, 'placementKey land shape')
assert(parsePlacementKey(keySea)?.dest === adjSea, 'parsePlacementKey dest')

const counts = { [keyLand]: 2, [keySea]: 1 }
assert(assignedAtSite(coast, counts) === 3, 'assignedAtSite sums all dests')
assert(assignedForUnit(stack, counts) === 2, 'assignedForUnit land stack')
assert(remainingForUnit(stack, counts) === 1, 'remainingForUnit')
assert(draftStacksAtDest(counts, coast).some((row) => row.unit === 0 && row.count === 2), 'draftStacksAtDest land')
assert(draftStacksAtDest(counts, adjSea).some((row) => row.unit === 7 && row.count === 1), 'draftStacksAtDest sea')

const built = buildMobilizationPlacements([siteA], [stack, seaStack], counts)
assert(built[String(coast)]?.[String(coast)]?.[0]?.count === 2, 'build land dest stacks')
assert(built[String(coast)]?.[String(adjSea)]?.[0]?.unit === 7, 'build sea dest stacks')
assert(mobilizationIsComplete([stack, seaStack], { ...counts, [keyLand]: 3 }), 'complete when all assigned')
const hydratedCounts = countsFromMobilizationPlacements(built)
assert(hydratedCounts[keyLand] === 2, 'hydrate land placement count')
assert(hydratedCounts[keySea] === 1, 'hydrate sea placement count')
const structPlacements = buildStructurePlacements([0, 0], [coast, adjSea])
const structSelections = structureSelectionsFromPlacements([0, 0], structPlacements)
assert(structSelections.length === 2, 'hydrate structure selections length')
assert(
  new Set(structSelections).has(coast) && new Set(structSelections).has(adjSea),
  'hydrate structure selection territories',
)

assert(isAircraftCarrierUnit(gameConfig, 9), 'Aircraft Carrier unit id 9')
assert(!isAircraftCarrierUnit(gameConfig, 11), 'Transport is not aircraft carrier')
assert(!isAircraftCarrierUnit(gameConfig, 0), 'Infantry is not carrier')

const emptyBoard = {
  board: { default: {}, beaches: {}, structure_airspace: {}, retreated: {} },
} as unknown as GameState

const landDest: MobilizeDest = { id: coast, kind: 'Land' }
const seaDest: MobilizeDest = { id: adjSea, kind: 'Sea' }
assert(unitAllowedAt(gameConfig, 0, landDest, emptyBoard, {}), 'infantry on land')
assert(!unitAllowedAt(gameConfig, 0, seaDest, emptyBoard, {}), 'infantry not on sea')
assert(unitAllowedAt(gameConfig, 7, seaDest, emptyBoard, {}), 'destroyer on sea')
assert(!unitAllowedAt(gameConfig, 7, landDest, emptyBoard, {}), 'destroyer not on land')
assert(!unitAllowedAt(gameConfig, 4, seaDest, emptyBoard, {}), 'fighter needs carrier on sea')
assert(
  unitAllowedAt(gameConfig, 4, seaDest, emptyBoard, { [placementKey(coast, adjSea, { power: 0, unit: 9 })]: 1 }),
  'fighter ok with draft CV',
)

console.log('mobilization.test.ts: ok')
