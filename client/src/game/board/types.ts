import type { Territory, TerritoryKind, TerritoryTrait } from '../api/types'

export type {
  Alliance,
  BoardTopology,
  Catalogs,
  CombatStats,
  HitConstraint,
  Power,
  Ruleset,
  RulesetFile,
  Territory,
  TerritoryKind,
  TerritoryTrait,
  Unit,
  UnitAbility,
  UnitDomain,
} from '../api/types'

/** Playtime board geometry served at ruleset `geometry_url`. */
export type BoardGeometry = {
  version: 1
  width: number
  height: number
  normalize: {
    offsetX: number
    offsetY: number
    scale: number
  }
  /** Label positions in board space. */
  labels: Array<[number, number]>
  paths: Array<{ id: number; d: string }>
}

export function territoryName(territory: Territory): string {
  return 'Land' in territory ? territory.Land.name : territory.Sea.name
}

export function territoryKind(territory: Territory): TerritoryKind {
  return 'Land' in territory ? 'Land' : 'Sea'
}

export function territoryIpc(territory: Territory): number {
  return 'Land' in territory ? territory.Land.ipc_value : 0
}

export function territoryTraits(territory: Territory): readonly TerritoryTrait[] {
  return 'Land' in territory ? territory.Land.traits : []
}
