import type { GameState, MobilizationSite, PowerId, TerritoryId, UnitId, UnitStacks } from '../api/types'
import { describeTerritory } from '../board/catalog'
import { mobilizationSites } from '../engine'

export type PendingPurchaseUnit = {
  key: string
  power: PowerId
  unit: UnitId
  total: number
}

/** UI-facing mobilization site (engine `MobilizationSite` plus display-friendly id alias). */
export type MobilizationTerritory = {
  territoryId: TerritoryId
  capacity: number
  damage: number
}

function toMobilizationTerritory(site: MobilizationSite): MobilizationTerritory {
  return {
    territoryId: site.territory,
    capacity: site.capacity,
    damage: site.damage,
  }
}

/** Eligible mobilize factories from the shared engine query (same list action validation uses). */
export function mobilizationTerritories(state: GameState): MobilizationTerritory[] {
  return mobilizationSites(state)
    .map(toMobilizationTerritory)
    .sort((left, right) =>
      describeTerritory(left.territoryId).name.localeCompare(
        describeTerritory(right.territoryId).name,
      ),
    )
}

export function pendingPurchaseUnits(state: GameState): PendingPurchaseUnit[] {
  const totals = new Map<string, PendingPurchaseUnit>()

  for (const stack of state.pending_purchases.units) {
    const key = `${stack.power}:${stack.unit}`
    const existing = totals.get(key)
    if (existing) {
      existing.total += stack.count
    } else {
      totals.set(key, {
        key,
        power: stack.power,
        unit: stack.unit,
        total: stack.count,
      })
    }
  }

  return [...totals.values()].sort((left, right) => left.unit - right.unit)
}

export function placementKey(
  territoryId: TerritoryId,
  power: PowerId,
  unit: UnitId,
): string {
  return `${territoryId}|${power}|${unit}`
}

export function pendingUnitsSignature(state: GameState): string {
  return pendingPurchaseUnits(state)
    .map((entry) => `${entry.key}:${entry.total}`)
    .join('|')
}

export function mobilizationTerritoriesSignature(state: GameState): string {
  return mobilizationTerritories(state)
    .map((entry) => `${entry.territoryId}:${entry.capacity}:${entry.damage}`)
    .join('|')
}

export function assignedAtTerritory(
  territoryId: TerritoryId,
  counts: Record<string, number>,
): number {
  const prefix = `${territoryId}|`
  return Object.entries(counts).reduce((sum, [key, count]) => {
    if (!key.startsWith(prefix)) return sum
    return sum + count
  }, 0)
}

export function assignedForUnit(
  unitKey: string,
  counts: Record<string, number>,
): number {
  const suffix = `|${unitKey.replace(':', '|')}`
  return Object.entries(counts).reduce((sum, [key, count]) => {
    if (!key.endsWith(suffix)) return sum
    return sum + count
  }, 0)
}

export function buildMobilizationPlacements(
  territories: MobilizationTerritory[],
  pending: PendingPurchaseUnit[],
  counts: Record<string, number>,
): Record<string, Record<string, UnitStacks>> {
  const placements: Record<string, Record<string, UnitStacks>> = {}

  for (const territory of territories) {
    const stacks = pending.flatMap((unit) => {
      const count =
        counts[placementKey(territory.territoryId, unit.power, unit.unit)] ?? 0
      if (count === 0) return []
      return [
        {
          power: unit.power,
          unit: unit.unit,
          count,
          abilities: {},
        },
      ]
    })

    if (stacks.length > 0) {
      const ic = String(territory.territoryId)
      placements[ic] = { [ic]: stacks }
    }
  }

  return placements
}

export function mobilizationIsComplete(
  pending: PendingPurchaseUnit[],
  counts: Record<string, number>,
): boolean {
  return pending.every((unit) => assignedForUnit(unit.key, counts) === unit.total)
}
