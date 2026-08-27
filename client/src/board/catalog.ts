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
  return ruleset.powers[id]?.name ?? `Power ${id}`
}

export function unitName(id: UnitId): string {
  return ruleset.units[id]?.name ?? `Unit ${id}`
}

export function getTerritory(id: TerritoryId): Territory | undefined {
  return ruleset.territories[id]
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
  if ('Generic' in stack) return stack.Generic.count
  if ('Carrier' in stack) return 1
  return stack.Aircraft.stack.count
}

export function stackPower(stack: UnitStackIds): PowerId {
  if ('Generic' in stack) return stack.Generic.power
  if ('Carrier' in stack) return stack.Carrier.power
  return stack.Aircraft.stack.power
}

export function stackUnit(stack: UnitStackIds): UnitId {
  if ('Generic' in stack) return stack.Generic.unit
  if ('Carrier' in stack) return stack.Carrier.unit
  return stack.Aircraft.stack.unit
}

export function formatStack(stack: UnitStackIds): string {
  const power = powerName(stackPower(stack))
  const unit = unitName(stackUnit(stack))
  const count = stackCount(stack)
  if ('Carrier' in stack) {
    const cargo = stack.Carrier.cargo.map(formatStack).join('; ')
    return cargo
      ? `${power} ${unit} (cargo: ${cargo})`
      : `${power} ${unit}`
  }
  if ('Aircraft' in stack) {
    return `${power} ${unit}×${count} (fuel ${stack.Aircraft.fuel})`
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
