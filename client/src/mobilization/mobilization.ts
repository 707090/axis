import type {
  GameState,
  MobilizationSite,
  TerritoryId,
  UnitStack,
  UnitStacks,
} from '../api/types'
import { describeTerritory } from '../board/catalog'
import { mobilizationSites } from '../engine'

/** Eligible mobilize factories from the shared engine query (same list action validation uses). */
export function mobilizationTerritories(state: GameState): MobilizationSite[] {
  return mobilizationSites(state).sort((left, right) =>
    describeTerritory(left.territory).name.localeCompare(
      describeTerritory(right.territory).name,
    ),
  )
}

/** Pending purchase unit stacks, sorted for stable UI order. */
export function pendingPurchaseUnits(state: GameState): UnitStacks {
  return state.pending_purchases.units
    .slice()
    .sort((left, right) => left.unit - right.unit)
}

export function unitKey(stack: Pick<UnitStack, 'power' | 'unit'>): string {
  return `${stack.power}:${stack.unit}`
}

export function placementKey(
  territoryId: TerritoryId,
  stack: Pick<UnitStack, 'power' | 'unit'>,
): string {
  return `${territoryId}|${stack.power}|${stack.unit}`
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
  stack: Pick<UnitStack, 'power' | 'unit'>,
  counts: Record<string, number>,
): number {
  const suffix = `|${stack.power}|${stack.unit}`
  return Object.entries(counts).reduce((sum, [key, count]) => {
    if (!key.endsWith(suffix)) return sum
    return sum + count
  }, 0)
}

export function buildMobilizationPlacements(
  territories: MobilizationSite[],
  pending: UnitStacks,
  counts: Record<string, number>,
): Record<string, Record<string, UnitStacks>> {
  const placements: Record<string, Record<string, UnitStacks>> = {}

  for (const territory of territories) {
    const stacks = pending.flatMap((stack) => {
      const count = counts[placementKey(territory.territory, stack)] ?? 0
      if (count === 0) return []
      return [
        {
          power: stack.power,
          unit: stack.unit,
          count,
          abilities: stack.abilities,
        },
      ]
    })

    if (stacks.length > 0) {
      const ic = String(territory.territory)
      placements[ic] = { [ic]: stacks }
    }
  }

  return placements
}

export function mobilizationIsComplete(
  pending: UnitStacks,
  counts: Record<string, number>,
): boolean {
  return pending.every((stack) => assignedForUnit(stack, counts) === stack.count)
}
