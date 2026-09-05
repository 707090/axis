import type { GameState, PowerId, TerritoryId, UnitId, UnitStackIds } from '../api/types'
import type { RulesetFile, Territory } from './types'
import { territoryIpc, territoryKind, territoryName } from './types'
import rulesetJson from '../data/aa_1942.json'

export const ruleset = rulesetJson as unknown as RulesetFile

export const POWER_COLORS: Record<number, string> = {
  0: '#c45c4a', // Soviet Union
  1: '#363636', // Germany
  2: '#f0ed90', // United Kingdom
  3: '#ca9c03', // Japan
  4: '#2d9941', // United States
}

export const NEUTRAL_LAND = '#e9e9e9'
export const NEUTRAL_SEA = '#66acdb'
export const UNOWNED_LAND = '#ff0000'

export function powerName(id: PowerId | null | undefined): string {
  if (id === null || id === undefined) return '—'
  return ruleset.catalogs.powers[id]?.name ?? `Power ${id}`
}

export function unitName(id: UnitId): string {
  return ruleset.catalogs.units[id]?.name ?? `Unit ${id}`
}

export function unitCost(id: UnitId): number {
  return ruleset.catalogs.units[id]?.stats.cost ?? 0
}

const territoryAdjacency = buildAdjacency(ruleset.ruleset.board.edges)

function buildAdjacency(edges: ReadonlyArray<readonly [number, number]>): Map<number, number[]> {
  const neighbors = new Map<number, Set<number>>()
  for (const [left, right] of edges) {
    if (!neighbors.has(left)) neighbors.set(left, new Set())
    if (!neighbors.has(right)) neighbors.set(right, new Set())
    neighbors.get(left)!.add(right)
    neighbors.get(right)!.add(left)
  }
  return new Map(
    [...neighbors.entries()].map(([id, adjacent]) => [id, [...adjacent].sort((a, b) => a - b)]),
  )
}

export function adjacentTerritories(id: TerritoryId): TerritoryId[] {
  return territoryAdjacency.get(id) ?? []
}

export function powerAlliance(id: PowerId): number {
  return ruleset.catalogs.powers[id]?.alliance ?? -1
}

function unitIsPassive(unitId: UnitId): boolean {
  const abilities = ruleset.catalogs.units[unitId]?.abilities ?? []
  return abilities.some((ability) => ability === 'Passive')
}

/** Mirrors server `is_territory_hostile` for combat-move destination filtering. */
export function isTerritoryHostile(
  state: GameState,
  territoryId: TerritoryId,
  toPower: PowerId,
): boolean {
  const { kind } = describeTerritory(territoryId)
  if (kind === 'Land') {
    const owner = state.control[territoryId]
    if (owner === undefined) return false
    return powerAlliance(owner) !== powerAlliance(toPower)
  }

  const alliance = powerAlliance(toPower)
  const stacks = state.stacks[String(territoryId)] ?? []
  return stacks.some(
    (stack) => powerAlliance(stack.power) !== alliance && !unitIsPassive(stack.unit),
  )
}

export function getTerritory(id: TerritoryId): Territory | undefined {
  return ruleset.catalogs.territories[id]
}

export function describeTerritory(id: TerritoryId): {
  name: string
  kind: 'Land' | 'Sea'
  ipc: number
} {
  const territory = getTerritory(id)
  if (!territory) {
    return { name: `Territory ${id}`, kind: 'Land', ipc: 0 }
  }
  return {
    name: territoryName(territory),
    kind: territoryKind(territory),
    ipc: territoryIpc(territory),
  }
}

export function stackCount(stack: UnitStackIds): number {
  return stack.count
}

export function stackPower(stack: UnitStackIds): PowerId {
  return stack.power
}

export function stackUnit(stack: UnitStackIds): UnitId {
  return stack.unit
}

export function formatStack(stack: UnitStackIds): string {
  const power = powerName(stackPower(stack))
  const unit = unitName(stackUnit(stack))
  const count = stackCount(stack)
  const cargo = stack.abilities.cargo
  if (cargo !== undefined) {
    const cargoText = cargo.map(formatStack).join('; ')
    return cargoText
      ? `${power} ${unit}×${count} (cargo: ${cargoText})`
      : `${power} ${unit}×${count}`
  }
  const fuel = stack.abilities.fuel
  if (fuel !== undefined) {
    return `${power} ${unit}×${count} (fuel ${fuel})`
  }
  return `${power} ${unit}×${count}`
}

export function controlFill(
  owner: PowerId | null | undefined,
  kind: 'Land' | 'Sea',
): string {
  if (owner === null || owner === undefined) {
    return kind === 'Sea' ? NEUTRAL_SEA : UNOWNED_LAND
  }
  return POWER_COLORS[owner] ?? NEUTRAL_LAND
}
