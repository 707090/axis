import type { Territory, TerritoryKind, TerritoryTrait } from '../api/types'

/** Frontend map geometry (fetched via ruleset.geometry_url; not part of the API). */
export type BoardGeometry = {
  svg: string
  view_box: string
  labels: Array<[number, number]>
}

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
