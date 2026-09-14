import type {
  GameState,
  MobilizationSite,
  PowerId,
  StructureOrder,
  TerritoryId,
  UnitStack,
} from '../../api/types'
import { describeTerritory, ruleset } from '../board/catalog'
import { mobilizationSites } from '../../engine'

export type MobilizationData = {
  readonly currentPower: PowerId
  readonly territories: readonly MobilizationSite[]
  readonly pendingUnits: readonly UnitStack[]
  readonly pendingStructures: readonly StructureOrder[]
  readonly pendingStructuresCount: number
  readonly eligibleStructureTerritories: readonly TerritoryId[]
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
  territoryId: TerritoryId,
  state: Pick<GameState, 'control' | 'structures' | 'turn_history' | 'current_power'>,
): boolean {
  const info = describeTerritory(territoryId)
  if (info.kind !== 'Land' || info.ipc < 1) return false
  if (state.structures[territoryId] !== undefined) return false
  if (state.control[territoryId] !== state.current_power) return false
  if (state.turn_history.control_at_turn_start[territoryId] !== state.current_power) {
    return false
  }
  return true
}

export function eligibleStructureTerritories(
  state: Pick<GameState, 'control' | 'structures' | 'turn_history' | 'current_power'>,
): TerritoryId[] {
  return ruleset.catalogs.territories
    .map((_, id) => id as TerritoryId)
    .filter((id) => isEligibleStructureTerritory(id, state))
    .sort((left, right) =>
      describeTerritory(left).name.localeCompare(describeTerritory(right).name),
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

/** Fetches mobilization action data from game state for a mobilization session. */
export function fetchMobilizationData(state: GameState): MobilizationData {
  const pendingStructures = state.pending_purchases.structures
  return {
    currentPower: state.current_power,
    territories: mobilizationTerritories(state),
    pendingUnits: pendingPurchaseUnits(state),
    pendingStructures,
    pendingStructuresCount: pendingStructureCount(pendingStructures),
    eligibleStructureTerritories: eligibleStructureTerritories(state),
  }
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
