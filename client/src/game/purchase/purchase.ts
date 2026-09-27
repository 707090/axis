import type { GameState, MobilizationSite, PowerId, Purchases, TerritoryId, UnitDomain } from '../api/types'
import { describeTerritory, ruleset, structureCost, unitCost } from '../board/catalog'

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
    describeTerritory(left.territory).name.localeCompare(describeTerritory(right.territory).name),
  )
}

export function purchaseOrdersCost(
  unitCounts: readonly number[],
  structureCounts: readonly number[],
  repairs: Record<string, number>,
): number {
  let total = 0
  for (const [unitId, count] of unitCounts.entries()) {
    total += count * unitCost(unitId)
  }
  for (const [structureId, count] of structureCounts.entries()) {
    total += count * structureCost(structureId)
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

/** True when both orders expand to the same unit/structure/repair counts. */
export function purchaseOrdersEqual(a: Purchases, b: Purchases): boolean {
  const unitSlots = Math.max(
    0,
    ...a.units.map((s) => s.unit + 1),
    ...b.units.map((s) => s.unit + 1),
  )
  const structureSlots = Math.max(
    0,
    ...a.structures.map((s) => s.structure + 1),
    ...b.structures.map((s) => s.structure + 1),
  )
  const left = countsFromPurchaseOrders(a, unitSlots, structureSlots)
  const right = countsFromPurchaseOrders(b, unitSlots, structureSlots)
  if (left.unitCounts.length !== right.unitCounts.length) return false
  if (left.structureCounts.length !== right.structureCounts.length) return false
  for (let i = 0; i < left.unitCounts.length; i++) {
    if (left.unitCounts[i] !== right.unitCounts[i]) return false
  }
  for (let i = 0; i < left.structureCounts.length; i++) {
    if (left.structureCounts[i] !== right.structureCounts[i]) return false
  }
  const leftRepairKeys = Object.keys(left.repairs)
  const rightRepairKeys = Object.keys(right.repairs)
  if (leftRepairKeys.length !== rightRepairKeys.length) return false
  for (const key of leftRepairKeys) {
    if (left.repairs[key] !== right.repairs[key]) return false
  }
  return true
}

function domainToCategory(domain: UnitDomain | undefined): Exclude<PurchaseCategory, 'facilities'> {
  if (domain === 'Air') return 'air'
  if (domain === 'Sea') return 'sea'
  return 'land'
}

/** Map a catalog unit id to a dock category tab. */
export function unitPurchaseCategory(unitId: number): Exclude<PurchaseCategory, 'facilities'> {
  return domainToCategory(ruleset.catalogs.units[unitId]?.domain)
}
