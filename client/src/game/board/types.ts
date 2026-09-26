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

/** Territory outline in board space. `width`/`height` on the document are the board, not this entry. */
export type TerritoryGeometry = {
  /** Label centroid in board space. */
  label?: [number, number]
  /** Closed SVG path `d` in board space. */
  path?: string
}

/**
 * Unit or structure icon. Coordinates are local to `view_box`, then scaled into
 * a slot of `aspect` × 1. They are not in board space.
 */
export type SymbolGeometry = {
  aspect: number
  view_box: string
  path: string
}

export type PowerGeometry = {
  color: string
}

/**
 * Playtime presentation served at ruleset `geometry_url`.
 * `catalogs` is keyed like the ruleset catalog (decimal string ids).
 * Root `width`/`height` are the board; height is always 100.
 */
export type BoardGeometry = {
  generatedBy?: string
  width: number
  height: number
  catalogs: {
    powers: Record<string, PowerGeometry>
    units: Record<string, SymbolGeometry>
    territories: Record<string, TerritoryGeometry>
    structures: Record<string, SymbolGeometry>
  }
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
