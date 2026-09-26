import type { AllianceId, PowerId, StructureId, TerritoryId, TerritoryTrait, UnitId, UnitStackIds } from '../api/types'
import type { BoardGeometry, RulesetFile, Territory } from './types'
import { territoryIpc, territoryKind, territoryName, territoryTraits } from './types'
import rulesetJson from '../../data/aa_1942.json'

export const ruleset = rulesetJson as unknown as RulesetFile

/** Ascending numeric catalog ids from a map-keyed collection (`"0"`, `"1"`, …). */
export function catalogEntryIds(collection: Record<string, unknown> | readonly unknown[]): number[] {
  if (Array.isArray(collection)) {
    return collection.map((_, id) => id)
  }
  return Object.keys(collection)
    .map((key) => Number(key))
    .filter((id) => Number.isInteger(id) && id >= 0)
    .sort((a, b) => a - b)
}

export const NEUTRAL_SEA = '#66acdb'
/** Uncontrolled land (true neutrals / unowned) — light gray, not a warning red. */
export const UNOWNED_LAND = '#d4d4d4'

export type TerritoryPath = {
  id: number
  d: string
}

/** Board world size — set by `ensureGeometry` before the board mounts. Height is 100. */
export let BOARD_WIDTH: number = 100
export let BOARD_HEIGHT: number = 100

const EMPTY_GEOMETRY: BoardGeometry = {
  width: BOARD_WIDTH,
  height: BOARD_HEIGHT,
  catalogs: { powers: {}, units: {}, territories: {}, structures: {} },
}

let geometry: BoardGeometry | null = null
let geometryPromise: Promise<void> | null = null

/** Presentation catalogs loaded by `ensureGeometry`, or null before it resolves. */
export function geometryCatalogs(): BoardGeometry['catalogs'] | null {
  return geometry?.catalogs ?? null
}

/**
 * Fetch presentation JSON from `ruleset.geometry_url` when set.
 * The file has no OpenAPI schema. Idempotent. Must resolve before board
 * modules read `BOARD_*`, territory paths, symbols, or power colors.
 */
export function ensureGeometry(): Promise<void> {
  if (geometry) return Promise.resolve()
  if (geometryPromise) return geometryPromise

  const url = ruleset.ruleset.geometry_url
  if (!url) {
    geometry = EMPTY_GEOMETRY
    return Promise.resolve()
  }

  const base = import.meta.env?.BASE_URL ?? '/'
  const href = /^(https?:)?\/\//i.test(url)
    ? url
    : `${base.endsWith('/') ? base : `${base}/`}${url.replace(/^\//, '')}`

  geometryPromise = fetch(href)
    .then(async (res) => {
      if (!res.ok) {
        throw new Error(`Failed to load geometry from ${href}: ${res.status} ${res.statusText}`)
      }
      const data = (await res.json()) as Partial<BoardGeometry>
      const catalogs = data.catalogs
      if (!catalogs || typeof catalogs.territories !== 'object' || catalogs.territories === null) {
        throw new Error(`Geometry at ${href} is missing catalogs.territories`)
      }
      geometry = {
        generatedBy: data.generatedBy,
        width: typeof data.width === 'number' && data.width > 0 ? data.width : BOARD_WIDTH,
        height: typeof data.height === 'number' && data.height > 0 ? data.height : BOARD_HEIGHT,
        catalogs: {
          powers: catalogs.powers ?? {},
          units: catalogs.units ?? {},
          territories: catalogs.territories,
          structures: catalogs.structures ?? {},
        },
      }
      BOARD_WIDTH = geometry.width
      BOARD_HEIGHT = geometry.height
    })
    .catch((err) => {
      geometryPromise = null
      throw err
    })

  return geometryPromise
}

/** Baked territory outlines loaded by `ensureGeometry`, or empty if not ready. */
export function territoryPaths(): ReadonlyArray<TerritoryPath> {
  const territories = geometry?.catalogs.territories
  if (!territories) return []
  return catalogEntryIds(territories).flatMap((id) => {
    const path = territories[String(id)]?.path
    return path ? [{ id, d: path }] : []
  })
}

const MISSING_POWER_COLOR = '#888888'

/** One baked territory outline, or undefined when that id has no path. */
export function territoryPath(id: TerritoryId): TerritoryPath | undefined {
  const path = geometry?.catalogs.territories[String(id)]?.path
  if (!path) {
    console.error(`territory path not found for territory ${id}`)
    return undefined
  }
  return { id, d: path }
}

/** Power map fill from baked geometry. Missing colors log and return a gray fallback. */
export function powerColor(id: PowerId): string {
  const color = geometry?.catalogs.powers[String(id)]?.color
  if (typeof color === 'string' && color.length > 0) return color
  console.error(`power color not found for power ${id}`)
  return MISSING_POWER_COLOR
}

export function powerName(id: PowerId | null | undefined): string {
  if (id === null || id === undefined) return '—'
  return ruleset.catalogs.powers[id]?.name ?? `Power ${id}`
}

export function allianceName(id: AllianceId | null | undefined): string {
  if (id === null || id === undefined) return '—'
  return ruleset.catalogs.alliances[id]?.name ?? `Alliance ${id}`
}

export function unitName(id: UnitId): string {
  return ruleset.catalogs.units[id]?.name ?? `Unit ${id}`
}

/** True when the catalog unit declares the given marker ability tag (e.g. StrategicBomber). */
export function unitHasAbility(id: UnitId, tag: string): boolean {
  const unit = ruleset.catalogs.units[id]
  if (!unit) return false
  return unit.abilities.some((entry) => {
    const base = entry.ability as { ability?: unknown } | undefined
    return base !== undefined && base !== null && typeof base === 'object' && base.ability === tag
  })
}

export function unitIsStrategicBomber(id: UnitId): boolean {
  return unitHasAbility(id, 'StrategicBomber')
}

/** Short map labels for stack tokens (Inf, DD, …). */
const UNIT_ABBREV: Record<number, string> = {
  0: 'Inf',
  1: 'Art',
  2: 'Tnk',
  3: 'AAA',
  4: 'Ftr',
  5: 'Bmb',
  6: 'Sub',
  7: 'DD',
  8: 'CA',
  9: 'CV',
  10: 'BB',
  11: 'Trn',
}

export function unitAbbrev(id: UnitId): string {
  return UNIT_ABBREV[id] ?? `U${id}`
}

export function unitCost(id: UnitId): number {
  return ruleset.catalogs.units[id]?.stats.cost ?? 0
}

export function structureName(id: StructureId): string {
  return ruleset.catalogs.structures[id]?.name ?? `Structure ${id}`
}

/** Short map labels for structure tokens (IC, …). */
const STRUCTURE_ABBREV: Record<number, string> = {
  0: 'IC',
}

export function structureAbbrev(id: StructureId): string {
  return STRUCTURE_ABBREV[id] ?? `S${id}`
}

export function structureCost(id: StructureId): number {
  return ruleset.catalogs.structures[id]?.cost ?? 0
}

/** Territory label centroid in baked board world space, or null if missing. */
export function labelPosition(id: TerritoryId): readonly [number, number] | null {
  const label = geometry?.catalogs.territories[String(id)]?.label
  if (!label || label.length < 2) return null
  return label
}

/** Readable text fill for a power (or other) hex background. */
export function contrastInk(hex: string): number {
  const raw = hex.startsWith('#') ? hex.slice(1) : hex
  if (raw.length !== 6) return 0x111111
  const r = Number.parseInt(raw.slice(0, 2), 16)
  const g = Number.parseInt(raw.slice(2, 4), 16)
  const b = Number.parseInt(raw.slice(4, 6), 16)
  // Relative luminance (sRGB approx.)
  const luminance = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255
  return luminance > 0.55 ? 0x111111 : 0xffffff
}

/** Slightly darken a `#rrggbb` power color for stack / structure chips. */
export function darkenHex(hex: string, factor = 0.82): string {
  const raw = hex.startsWith('#') ? hex.slice(1) : hex
  if (raw.length !== 6) return hex
  const channel = (start: number) =>
    Math.max(0, Math.min(255, Math.round(Number.parseInt(raw.slice(start, start + 2), 16) * factor)))
      .toString(16)
      .padStart(2, '0')
  return `#${channel(0)}${channel(2)}${channel(4)}`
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

export function getTerritory(id: TerritoryId): Territory | undefined {
  return ruleset.catalogs.territories[id]
}

export function describeTerritory(id: TerritoryId): {
  name: string
  kind: 'Land' | 'Sea'
  ipc: number
  traits: TerritoryTrait[]
} {
  const territory = getTerritory(id)
  if (!territory) {
    return { name: `Territory ${id}`, kind: 'Land', ipc: 0, traits: [] }
  }
  return {
    name: territoryName(territory),
    kind: territoryKind(territory),
    ipc: territoryIpc(territory),
    traits: [...territoryTraits(territory)],
  }
}

export function hasTrait(id: TerritoryId, trait: TerritoryTrait): boolean {
  const territory = getTerritory(id)
  return territory !== undefined && territoryTraits(territory).includes(trait)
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
  return powerColor(owner)
}
