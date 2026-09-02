import type { PowerId, TerritoryId, UnitId, UnitStackIds } from '../api/types'
import type { RulesetFile, Territory } from './types'
import { territoryIpc, territoryKind, territoryName } from './types'
import rulesetJson from '../data/aa_1942.json'

export const ruleset = rulesetJson as RulesetFile

export const POWER_COLORS: Record<number, string> = {
  0: '#c45c4a', // Soviet Union
  1: '#5a5a5a', // Germany
  2: '#3d6b9a', // United Kingdom
  3: '#c9a227', // Japan
  4: '#3f7a4a', // United States
}

export const NEUTRAL_LAND = '#d8c9a8'
export const NEUTRAL_SEA = '#8fafc4'
export const UNOWNED_LAND = '#e6dfd0'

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
