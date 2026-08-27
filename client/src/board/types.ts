import type { AllianceId, PowerId, TerritoryId, UnitStackIds } from '../api/types'

export type TerritoryTrait = 'VictoryCity' | 'Capital' | 'Neutral' | 'Impassable'

export type Territory =
  | {
      Land: {
        name: string
        ipc_value: number
        original_owner: PowerId | null
        traits: TerritoryTrait[]
      }
    }
  | {
      Sea: {
        name: string
      }
    }

export type Alliance = {
  name: string
}

export type Power = {
  name: string
  alliance: AllianceId
  starting_ipc: number
}

export type UnitDomain = 'Land' | 'Air' | 'Sea'

export type CombatStats = {
  attack: number
  defense: number
  movement: number
  cost: number
}

export type HitConstraint = 'Any' | 'Air' | 'Sea' | 'NonSubmersible'

export type UnitAbility =
  | 'Bombard'
  | 'Submersible'
  | 'FirstStrike'
  | 'AntiSubmarine'
  | 'AntiAircraft'
  | 'StrategicBomber'
  | { Transport: { capacity: number } }
  | { Carrier: { capacity: number } }

export type Unit = {
  name: string
  domain: UnitDomain
  stats: CombatStats
  hit_constraint: HitConstraint
  abilities: UnitAbility[]
}

export type SetupPlacement = {
  territory: TerritoryId
  stack: UnitStackIds
}

export type BoardGeometry = {
  svg: string
  view_box: string
  labels: [number, number][]
}

export type RulesetFile = {
  name: string
  alliances: Alliance[]
  powers: Power[]
  units: Unit[]
  territories: Territory[]
  edges: [TerritoryId, TerritoryId][]
  setup: SetupPlacement[]
  geometry?: BoardGeometry
}

export function territoryName(territory: Territory): string {
  return 'Land' in territory ? territory.Land.name : territory.Sea.name
}

export function territoryKind(territory: Territory): 'Land' | 'Sea' {
  return 'Land' in territory ? 'Land' : 'Sea'
}

export function territoryIpc(territory: Territory): number {
  return 'Land' in territory ? territory.Land.ipc_value : 0
}
