import type { GameState, MobilizationSite, PowerId, Purchases, TerritoryId, UnitDomain } from '../api/types'
import type { GameConfig } from '../board/gameConfig'

export type RepairTarget = {
  readonly territory: TerritoryId
  readonly structure: number
  readonly damage: number
}

export type DeployCaps = {
  readonly total: number
  readonly sea: number
}

/** Dock category tabs (Land/Air/Sea from unit domain; Facilities for structures + repairs). */
export type PurchaseCategory = 'land' | 'air' | 'sea' | 'facilities'

export const PURCHASE_CATEGORIES: readonly { id: PurchaseCategory; label: string }[] = [
  { id: 'land', label: 'Land' },
  { id: 'air', label: 'Air' },
  { id: 'sea', label: 'Sea' },
  { id: 'facilities', label: 'Facilities' },
]

/** Wire repair map key: `"territoryId:structureId"`. */
export function repairKey(territory: TerritoryId, structure: number): string {
  return `${territory}:${structure}`
}

export function damagedOwnedStructures(
  gameConfig: GameConfig,
  state: Pick<GameState, 'control' | 'structures' | 'current_power'>,
): RepairTarget[] {
  const targets: RepairTarget[] = []
  for (const [territoryKey, placement] of Object.entries(state.structures)) {
    if (placement.damage <= 0) continue
    const territory = Number(territoryKey) as TerritoryId
    if (state.control[territory] !== state.current_power) continue
    targets.push({
      territory,
      structure: placement.structure,
      damage: placement.damage,
    })
  }
  return targets.sort((left, right) =>
    gameConfig
      .describeTerritory(left.territory)
      .name.localeCompare(gameConfig.describeTerritory(right.territory).name),
  )
}

export function purchaseOrdersCost(
  gameConfig: GameConfig,
  unitCounts: readonly number[],
  structureCounts: readonly number[],
  repairs: Record<string, number>,
): number {
  let total = 0
  for (const [unitId, count] of unitCounts.entries()) {
    total += count * gameConfig.unitCost(unitId)
  }
  for (const [structureId, count] of structureCounts.entries()) {
    total += count * gameConfig.structureCost(structureId)
  }
  for (const points of Object.values(repairs)) {
    total += points
  }
  return total
}

export function maxAffordableCount(currentCount: number, remainingIpc: number, cost: number): number {
  if (cost <= 0) return currentCount
  return currentCount + Math.floor(Math.max(0, remainingIpc) / cost)
}

export function maxRepairPoints(currentRepair: number, damage: number, remainingIpc: number): number {
  return Math.min(damage, currentRepair + Math.max(0, remainingIpc))
}

/** Sum site capacities; sea only from factories that can place into adjacent sea. */
export function deployCapsFromSites(
  sites: ReadonlyArray<Pick<MobilizationSite, 'capacity' | 'damage' | 'territory' | 'can_mobilize_sea'>>,
  repairs: Record<string, number> = {},
): DeployCaps {
  const repairByTerritory = new Map<number, number>()
  for (const [key, points] of Object.entries(repairs)) {
    if (points <= 0) continue
    const territory = Number(key.split(':')[0])
    if (!Number.isFinite(territory)) continue
    repairByTerritory.set(territory, (repairByTerritory.get(territory) ?? 0) + points)
  }

  let total = 0
  let sea = 0
  for (const site of sites) {
    const repair = Math.min(repairByTerritory.get(site.territory) ?? 0, site.damage)
    const capacity = site.capacity + repair
    total += capacity
    if (site.can_mobilize_sea) sea += capacity
  }
  return { total, sea }
}

export function unitCountTotal(unitCounts: readonly number[]): number {
  return unitCounts.reduce((sum, count) => sum + count, 0)
}

export function seaUnitCount(
  unitCounts: readonly number[],
  domainOf: (unitId: number) => UnitDomain | undefined,
): number {
  let sea = 0
  for (const [unitId, count] of unitCounts.entries()) {
    if (domainOf(unitId) === 'Sea') sea += count
  }
  return sea
}

/** Cap a unit stepper by remaining IPC and aggregate IC deploy slots (sea units also by sea cap). */
export function maxPurchasableCount(
  currentCount: number,
  remainingIpc: number,
  cost: number,
  remainingTotalSlots: number,
  remainingSeaSlots: number,
  isSea: boolean,
): number {
  const byIpc = maxAffordableCount(currentCount, remainingIpc, cost)
  const byTotal = currentCount + Math.max(0, remainingTotalSlots)
  if (!isSea) return Math.min(byIpc, byTotal)
  const bySea = currentCount + Math.max(0, remainingSeaSlots)
  return Math.min(byIpc, byTotal, bySea)
}

export function buildPurchaseOrders(
  currentPower: PowerId,
  unitCounts: readonly number[],
  structureCounts: readonly number[],
  repairs: Record<string, number>,
): Purchases {
  return {
    units: unitCounts.flatMap((count, unitId) => {
      if (count === 0) return []
      return [{ power: currentPower, unit: unitId, count, abilities: {} }]
    }),
    structures: structureCounts.flatMap((count, structureId) => {
      if (count === 0) return []
      return [{ structure: structureId, count }]
    }),
    repairs: Object.fromEntries(Object.entries(repairs).filter(([, points]) => points > 0)),
  }
}

/** Inverse of `buildPurchaseOrders` for multi-client draft hydrate. */
export function countsFromPurchaseOrders(
  orders: Purchases,
  unitSlotCount: number,
  structureSlotCount: number,
): {
  unitCounts: number[]
  structureCounts: number[]
  repairs: Record<string, number>
} {
  const unitCounts = Array(unitSlotCount).fill(0) as number[]
  const structureCounts = Array(structureSlotCount).fill(0) as number[]
  for (const stack of orders.units) {
    if (stack.count <= 0) continue
    if (stack.unit < 0 || stack.unit >= unitSlotCount) continue
    unitCounts[stack.unit] = (unitCounts[stack.unit] ?? 0) + stack.count
  }
  for (const order of orders.structures) {
    if (order.count <= 0) continue
    if (order.structure < 0 || order.structure >= structureSlotCount) continue
    structureCounts[order.structure] = (structureCounts[order.structure] ?? 0) + order.count
  }
  const repairs: Record<string, number> = {}
  for (const [key, points] of Object.entries(orders.repairs)) {
    if (points > 0) repairs[key] = points
  }
  return { unitCounts, structureCounts, repairs }
}

function domainToCategory(domain: UnitDomain | undefined): Exclude<PurchaseCategory, 'facilities'> {
  if (domain === 'Air') return 'air'
  if (domain === 'Sea') return 'sea'
  return 'land'
}

/** Map a catalog unit id to a dock category tab. */
export function unitPurchaseCategory(
  gameConfig: GameConfig,
  unitId: number,
): Exclude<PurchaseCategory, 'facilities'> {
  return domainToCategory(gameConfig.unitDomain(unitId))
}
