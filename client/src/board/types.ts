import type { Territory, TerritoryKind } from '../api/types'

export type {
  Alliance,
  BoardGeometry,
  BoardTopology,
  Catalogs,
  CombatStats,
  HitConstraint,
  Power,
  Ruleset,
  RulesetFile,
  UnitSetupPlacement,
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
