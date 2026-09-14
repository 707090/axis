import type { GameState, PowerId, Purchases, TerritoryId } from '../../api/types'
import { describeTerritory, structureCost, unitCost } from '../board/catalog'

export type RepairTarget = {
  readonly territory: TerritoryId
  readonly structure: number
  readonly damage: number
}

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
