import type { GameState, PowerId, TerritoryId, UnitId, UnitStacks } from '../api/types'
import { describeTerritory, ruleset } from '../board/catalog'

export type PendingPurchaseUnit = {
  key: string
  power: PowerId
  unit: UnitId
  total: number
}

export type MobilizeTerritory = {
  territoryId: TerritoryId
  capacity: number
  damage: number
}

type StructureDef = (typeof ruleset.catalogs.structures)[number]

function structureHasMobilize(structure: StructureDef): boolean {
  return structure.abilities.some((ability) => {
    if (typeof ability === 'string') {
      return ability === 'Mobilize'
    }
    return ability.ability === 'Mobilize'
  })
}

function mobilizeCapForStructure(structure: StructureDef, territoryIpc: number): number {
  for (const ability of structure.abilities) {
    if (typeof ability === 'object' && ability.ability === 'Mobilize') {
      if (ability.cap === 'DoubleTerritoryIpc') {
        return territoryIpc * 2
      }
      return territoryIpc
    }
  }
  return 0
}

export function mobilizeCapacity(
  territoryId: TerritoryId,
  damage: number,
  structure: StructureDef,
): number {
  const territoryIpc = describeTerritory(territoryId).ipc
  return Math.max(0, mobilizeCapForStructure(structure, territoryIpc) - damage)
}

export function mobilizeTerritories(state: GameState): MobilizeTerritory[] {
  const currentPower = state.current_power
  const territories: MobilizeTerritory[] = []

  for (const [territoryKey, placement] of Object.entries(state.structures)) {
    if (state.control[territoryKey] !== currentPower) continue

    const structure = ruleset.catalogs.structures[placement.structure]
    if (!structure || !structureHasMobilize(structure)) continue

    const territoryId = Number(territoryKey) as TerritoryId
    territories.push({
      territoryId,
      capacity: mobilizeCapacity(territoryId, placement.damage, structure),
      damage: placement.damage,
    })
  }

  return territories.sort((left, right) =>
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

export function mobilizeTerritoriesSignature(state: GameState): string {
  return mobilizeTerritories(state)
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
  territories: MobilizeTerritory[],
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
