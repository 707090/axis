import type { Territory, TerritoryKind, TerritoryTrait } from '../api/types'

export type {
  Alliance,
  Board,
  BoardGeometry,
  CatalogStrings,
  CombatStats,
  HitConstraint,
  NamedEntry,
  Options,
  Power,
  PowerGeometry,
  Rules,
  Setup,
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
