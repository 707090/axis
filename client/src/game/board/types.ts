import type { Territory, TerritoryKind, TerritoryTrait } from '../api/types'

export type {
  Alliance,
  BoardGeometry,
  BoardTopology,
  Catalogs,
  CatalogStrings,
  CombatStats,
  HitConstraint,
  NamedEntry,
  Power,
  PowerGeometry,
  Ruleset,
  GameConfig as GameConfigDocument,
  SymbolGeometry,
  Territory,
  TerritoryGeometry,
  TerritoryKind,
  TerritoryTrait,
  Unit,
  UnitAbility,
  UnitDomain,
} from '../api/types'

export function territoryKind(territory: Territory): TerritoryKind {
  return 'Land' in territory ? 'Land' : 'Sea'
}

export function territoryIpc(territory: Territory): number {
  return 'Land' in territory ? territory.Land.ipc_value : 0
}

export function territoryTraits(territory: Territory): readonly TerritoryTrait[] {
  return 'Land' in territory ? territory.Land.traits : []
}
