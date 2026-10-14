import type {
  GameState,
  MobilizationAction,
  MobilizationSite,
  PowerId,
  StructureOrder,
  TerritoryId,
  UnitId,
  UnitStack,
} from '../api/types'
import { catalogEntryIds, type GameConfig } from '../board/gameConfig'

export type MobilizationData = {
  readonly currentPower: PowerId
  readonly territories: readonly MobilizationSite[]
  readonly pendingUnits: readonly UnitStack[]
  readonly pendingStructures: readonly StructureOrder[]
  readonly pendingStructuresCount: number
  readonly eligibleStructureTerritories: readonly TerritoryId[]
}

/** A land IC or adjacent sea zone that can receive mobilized units. */
export type MobilizeDest = {
  readonly id: TerritoryId
  readonly kind: 'Land' | 'Sea'
}

/**
 * Mobilization site list order: capital first, then highest→lowest capacity
 * (edition production value), then name.
 */
export function compareMobilizationSites(
  gameConfig: GameConfig,
  left: MobilizationSite,
  right: MobilizationSite,
): number {
  const leftCapital = gameConfig.hasTrait(left.territory, 'Capital') ? 0 : 1
  const rightCapital = gameConfig.hasTrait(right.territory, 'Capital') ? 0 : 1
  if (leftCapital !== rightCapital) return leftCapital - rightCapital

  if (left.capacity !== right.capacity) return right.capacity - left.capacity

  return gameConfig.describeTerritory(left.territory).name.localeCompare(
    gameConfig.describeTerritory(right.territory).name,
  )
}

/** Mobilization-zone unit stacks, sorted for stable UI order. */
export function mobilizationZoneUnits(state: GameState): readonly UnitStack[] {
  return state.mobilization_zone.units
    .slice()
    .sort((left, right) => left.unit - right.unit)
}

export function pendingStructureCount(
  orders: ReadonlyArray<Pick<StructureOrder, 'count'>>,
): number {
  return orders.reduce((sum, order) => sum + order.count, 0)
}

export function pendingStructureSlots(
  orders: ReadonlyArray<Pick<StructureOrder, 'structure' | 'count'>>,
): number[] {
  return orders.flatMap((order) => Array.from({ length: order.count }, () => order.structure))
}

export function isEligibleStructureTerritory(
  gameConfig: GameConfig,
  territoryId: TerritoryId,
  state: Pick<GameState, 'control' | 'structures' | 'turn_history' | 'current_power'>,
): boolean {
  const info = gameConfig.describeTerritory(territoryId)
  if (info.kind !== 'Land' || info.ipc < 1) return false
  if (state.structures[territoryId] !== undefined) return false
  if (state.control[territoryId] !== state.current_power) return false
  if (state.turn_history.control_at_turn_start[territoryId] !== state.current_power) {
    return false
  }
  return true
}

export function eligibleStructureTerritories(
  gameConfig: GameConfig,
  state: Pick<GameState, 'control' | 'structures' | 'turn_history' | 'current_power'>,
): TerritoryId[] {
  return catalogEntryIds(gameConfig.rules.board.territories ?? {})
    .map((id) => id as TerritoryId)
    .filter((id) => isEligibleStructureTerritory(gameConfig, id, state))
    .sort((left, right) =>
      gameConfig.describeTerritory(left).name.localeCompare(gameConfig.describeTerritory(right).name),
    )
}

export function displayedPlacementRows(
  selections: readonly TerritoryId[],
  pendingCount: number,
): Array<TerritoryId | null> {
  if (pendingCount <= 0) return []
  const filled = selections.slice(0, pendingCount)
  if (filled.length < pendingCount) return [...filled, null]
  return [...filled]
}

export function applyPlacementSelection(
  selections: readonly TerritoryId[],
  rowIndex: number,
  value: TerritoryId | null,
  pendingCount: number,
): TerritoryId[] {
  const next = displayedPlacementRows(selections, pendingCount).map((row, index) =>
    index === rowIndex ? value : row,
  )
  return next.filter((id): id is TerritoryId => id !== null).slice(0, pendingCount)
}

export function optionsForPlacementRow(
  eligible: readonly TerritoryId[],
  selections: readonly TerritoryId[],
  rowIndex: number,
): TerritoryId[] {
  const current = selections[rowIndex]
  return eligible.filter((id) => id === current || !selections.includes(id))
}

export function structurePlacementsComplete(
  selections: readonly TerritoryId[],
  pendingCount: number,
): boolean {
  return selections.length === pendingCount && new Set(selections).size === pendingCount
}

/** Board multi-pick for new ICs: toggle a land in/out up to `slots`. */
export function toggleStructurePick(
  prev: readonly TerritoryId[],
  territoryId: TerritoryId,
  slots: number,
): TerritoryId[] {
  if (prev.includes(territoryId)) return prev.filter((id) => id !== territoryId)
  if (prev.length >= slots) return [...prev]
  return [...prev, territoryId]
}

export function buildStructurePlacements(
  slots: readonly number[],
  selections: readonly TerritoryId[],
): Record<string, { structure: number; damage: number }> {
  const placements: Record<string, { structure: number; damage: number }> = {}
  const count = Math.min(slots.length, selections.length)
  for (let index = 0; index < count; index++) {
    placements[String(selections[index])] = { structure: slots[index]!, damage: 0 }
  }
  return placements
}

/** Inverse of `buildMobilizationPlacements` for multi-client draft hydrate. */
export function countsFromMobilizationPlacements(
  placements: MobilizationAction['placements'],
): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const [factoryKey, destMap] of Object.entries(placements)) {
    const factory = Number(factoryKey) as TerritoryId
    if (!Number.isFinite(factory)) continue
    for (const [destKey, stacks] of Object.entries(destMap)) {
      const dest = Number(destKey) as TerritoryId
      if (!Number.isFinite(dest)) continue
      for (const stack of stacks) {
        if (stack.count <= 0) continue
        const key = placementKey(factory, dest, stack)
        counts[key] = (counts[key] ?? 0) + stack.count
      }
    }
  }
  return counts
}

/** Inverse of `buildStructurePlacements` (greedy by slot structure id order). */
export function structureSelectionsFromPlacements(
  slots: readonly number[],
  placements: MobilizationAction['structure_placements'],
): TerritoryId[] {
  const used = new Set<string>()
  const selections: TerritoryId[] = []
  for (const structureId of slots) {
    const entry = Object.entries(placements).find(
      ([key, placement]) => !used.has(key) && placement.structure === structureId,
    )
    if (!entry) break
    used.add(entry[0])
    const territory = Number(entry[0])
    if (!Number.isFinite(territory)) break
    selections.push(territory as TerritoryId)
  }
  return selections
}

/**
 * Draft placement key: factory → destination → stack identity.
 * Land drops use factory === dest; sea/air drops use an adjacent sea dest.
 */
export function placementKey(
  factory: TerritoryId,
  dest: TerritoryId,
  stack: Pick<UnitStack, 'power' | 'unit'>,
): string {
  return `${factory}|${dest}|${stack.power}|${stack.unit}`
}

export function parsePlacementKey(
  key: string,
): { factory: TerritoryId; dest: TerritoryId; power: PowerId; unit: UnitId } | null {
  const parts = key.split('|')
  if (parts.length !== 4) return null
  const factory = Number(parts[0])
  const dest = Number(parts[1])
  const power = Number(parts[2])
  const unit = Number(parts[3])
  if ([factory, dest, power, unit].some((n) => Number.isNaN(n))) return null
  return {
    factory: factory as TerritoryId,
    dest: dest as TerritoryId,
    power: power as PowerId,
    unit: unit as UnitId,
  }
}

/** Units assigned from a producing IC (all destinations). */
export function assignedAtSite(
  factory: TerritoryId,
  counts: Record<string, number>,
): number {
  const prefix = `${factory}|`
  return Object.entries(counts).reduce((sum, [key, count]) => {
    if (!key.startsWith(prefix)) return sum
    return sum + count
  }, 0)
}

/** @deprecated Prefer assignedAtSite — same factory-prefix sum for land-only keys. */
export function assignedAtTerritory(
  territoryId: TerritoryId,
  counts: Record<string, number>,
): number {
  return assignedAtSite(territoryId, counts)
}

/** Units of this stack identity assigned across all factories/dests. */
export function assignedForUnit(
  stack: Pick<UnitStack, 'power' | 'unit'>,
  counts: Record<string, number>,
): number {
  const suffix = `|${stack.power}|${stack.unit}`
  return Object.entries(counts).reduce((sum, [key, count]) => {
    if (!key.endsWith(suffix)) return sum
    return sum + count
  }, 0)
}

export function remainingForUnit(
  stack: Pick<UnitStack, 'power' | 'unit' | 'count'>,
  counts: Record<string, number>,
): number {
  return stack.count - assignedForUnit(stack, counts)
}

/** Count for one factory→dest→stack cell. */
export function countAtPlacement(
  factory: TerritoryId,
  dest: TerritoryId,
  stack: Pick<UnitStack, 'power' | 'unit'>,
  counts: Record<string, number>,
): number {
  return counts[placementKey(factory, dest, stack)] ?? 0
}

/** Aggregated draft stacks visible on a destination (any producing IC). */
export function draftStacksAtDest(
  counts: Record<string, number>,
  destId: TerritoryId,
): { unit: UnitId; power: PowerId; count: number }[] {
  const byIdentity = new Map<string, { unit: UnitId; power: PowerId; count: number }>()
  for (const [key, n] of Object.entries(counts)) {
    if (n <= 0) continue
    const parsed = parsePlacementKey(key)
    if (!parsed || parsed.dest !== destId) continue
    const id = `${parsed.power}|${parsed.unit}`
    const prev = byIdentity.get(id)
    if (prev) prev.count += n
    else byIdentity.set(id, { unit: parsed.unit, power: parsed.power, count: n })
  }
  return [...byIdentity.values()].sort((a, b) => a.unit - b.unit)
}

/** Land IC plus adjacent seas when the site can mobilize sea. */
export function destinationsForSite(gameConfig: GameConfig, site: MobilizationSite): MobilizeDest[] {
  const land: MobilizeDest = { id: site.territory, kind: 'Land' }
  if (!site.can_mobilize_sea) return [land]
  const seas: MobilizeDest[] = gameConfig
    .adjacentTerritories(site.territory)
    .filter((id) => gameConfig.describeTerritory(id).kind === 'Sea')
    .map((id) => ({ id, kind: 'Sea' as const }))
  return [land, ...seas]
}

/** Every owned IC land + every adjacent sea, unique by territory id. */
export function allDeployableZones(
  gameConfig: GameConfig,
  sites: readonly MobilizationSite[],
): MobilizeDest[] {
  const byId = new Map<TerritoryId, MobilizeDest>()
  for (const site of sites) {
    for (const dest of destinationsForSite(gameConfig, site)) {
      if (!byId.has(dest.id)) byId.set(dest.id, dest)
    }
  }
  return [...byId.values()].sort((a, b) =>
    gameConfig.describeTerritory(a.id).name.localeCompare(gameConfig.describeTerritory(b.id).name),
  )
}

export function siteCanDeployTo(
  gameConfig: GameConfig,
  site: MobilizationSite,
  destId: TerritoryId,
): boolean {
  return destinationsForSite(gameConfig, site).some((d) => d.id === destId)
}

/** All factories that can place into `zoneId`. */
export function producersForZone(
  gameConfig: GameConfig,
  sites: readonly MobilizationSite[],
  zoneId: TerritoryId,
): MobilizationSite[] {
  return sites.filter((site) => siteCanDeployTo(gameConfig, site, zoneId))
}

/**
 * Prefer the current IC when it can still reach the zone; otherwise highest capacity,
 * ties broken by territory id ascending.
 */
export function resolveProducer(
  gameConfig: GameConfig,
  sites: readonly MobilizationSite[],
  zoneId: TerritoryId,
  currentSiteId: TerritoryId | null,
): MobilizationSite | null {
  const producers = producersForZone(gameConfig, sites, zoneId)
  if (producers.length === 0) return null
  if (currentSiteId !== null) {
    const keep = producers.find((site) => site.territory === currentSiteId)
    if (keep) return keep
  }
  return [...producers].sort((a, b) => {
    if (b.capacity !== a.capacity) return b.capacity - a.capacity
    return a.territory - b.territory
  })[0]!
}

/** Aircraft Carrier catalog units (Cargo hold, not transport MoveLoading). */
export function isAircraftCarrierUnit(gameConfig: GameConfig, unitId: UnitId): boolean {
  if (gameConfig.unitDomain(unitId) !== 'Sea') return false
  if (!gameConfig.unitHasAbility(unitId, 'Cargo')) return false
  return !gameConfig.unitHasAbility(unitId, 'MoveLoading')
}

function boardHasCarrierAt(gameConfig: GameConfig, state: GameState, destId: TerritoryId): boolean {
  const stacks = state.board.default[String(destId)] ?? []
  return stacks.some((stack) => isAircraftCarrierUnit(gameConfig, stack.unit))
}

function draftHasCarrierAt(
  gameConfig: GameConfig,
  counts: Record<string, number>,
  destId: TerritoryId,
): boolean {
  for (const [key, n] of Object.entries(counts)) {
    if (n <= 0) continue
    const parsed = parsePlacementKey(key)
    if (!parsed || parsed.dest !== destId) continue
    if (isAircraftCarrierUnit(gameConfig, parsed.unit)) return true
  }
  return false
}

/**
 * Domain rules for placing a pending unit at `dest`.
 * Sea air requires an existing or draft-placed aircraft carrier at the sea zone.
 */
export function unitAllowedAt(
  gameConfig: GameConfig,
  unitId: UnitId,
  dest: MobilizeDest,
  state: GameState,
  counts: Record<string, number>,
): boolean {
  const domain = gameConfig.unitDomain(unitId)
  if (!domain) return false
  if (domain === 'Land' && dest.kind !== 'Land') return false
  if (domain === 'Sea' && dest.kind !== 'Sea') return false
  if (domain === 'Air' && dest.kind === 'Sea') {
    if (
      !boardHasCarrierAt(gameConfig, state, dest.id) &&
      !draftHasCarrierAt(gameConfig, counts, dest.id)
    ) {
      return false
    }
  }
  return true
}

export function buildMobilizationPlacements(
  territories: readonly MobilizationSite[],
  pending: readonly UnitStack[],
  counts: Record<string, number>,
): Record<string, Record<string, UnitStack[]>> {
  const placements: Record<string, Record<string, UnitStack[]>> = {}
  const siteIds = new Set(territories.map((site) => site.territory))

  for (const [key, n] of Object.entries(counts)) {
    if (n <= 0) continue
    const parsed = parsePlacementKey(key)
    if (!parsed || !siteIds.has(parsed.factory)) continue
    const stack = pending.find(
      (entry) => entry.power === parsed.power && entry.unit === parsed.unit,
    )
    if (!stack) continue

    const factoryKey = String(parsed.factory)
    const destKey = String(parsed.dest)
    const destMap = placements[factoryKey] ?? (placements[factoryKey] = {})
    const destStacks = destMap[destKey] ?? (destMap[destKey] = [])
    const existing = destStacks.find(
      (entry) => entry.power === stack.power && entry.unit === stack.unit,
    )
    if (existing) {
      existing.count += n
    } else {
      destStacks.push({
        power: stack.power,
        unit: stack.unit,
        count: n,
        abilities: stack.abilities,
      })
    }
  }

  return placements
}

export function mobilizationIsComplete(
  pending: readonly UnitStack[],
  counts: Record<string, number>,
): boolean {
  return pending.every((stack) => assignedForUnit(stack, counts) === stack.count)
}
