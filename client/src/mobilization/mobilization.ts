import type {
  GameState,
  MobilizationSite,
  PowerId,
  TerritoryId,
  UnitStack,
} from '../api/types'
import { describeTerritory } from '../board/catalog'
import { mobilizationSites } from '../engine'

export type MobilizationData = {
  readonly currentPower: PowerId
  readonly territories: readonly MobilizationSite[]
  readonly pendingUnits: readonly UnitStack[]
  readonly pendingStructuresCount: number
}

/** Eligible mobilize factories from the shared engine query (same list action validation uses). */
export function mobilizationTerritories(state: GameState): readonly MobilizationSite[] {
  return mobilizationSites(state).sort((left, right) =>
    describeTerritory(left.territory).name.localeCompare(
      describeTerritory(right.territory).name,
    ),
  )
}

/** Pending purchase unit stacks, sorted for stable UI order. */
export function pendingPurchaseUnits(state: GameState): readonly UnitStack[] {
  return state.pending_purchases.units
    .slice()
    .sort((left, right) => left.unit - right.unit)
}

/** Fetches mobilization action data from game state for a mobilization session. */
export function fetchMobilizationData(state: GameState): MobilizationData {
  return {
    currentPower: state.current_power,
    territories: mobilizationTerritories(state),
    pendingUnits: pendingPurchaseUnits(state),
    pendingStructuresCount: state.pending_purchases.structures.length,
  }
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
  territories: readonly MobilizationSite[],
  pending: readonly UnitStack[],
  counts: Record<string, number>,
): Record<string, Record<string, UnitStack[]>> {
  const placements: Record<string, Record<string, UnitStack[]>> = {}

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
  pending: readonly UnitStack[],
  counts: Record<string, number>,
): boolean {
  return pending.every((stack) => assignedForUnit(stack, counts) === stack.count)
}
