import type { PowerId, TerritoryId, UnitId, UnitStackIds } from '../api/types'
import type { BakedGeometry, EditorExportPayload } from '../editor/editorTypes'
import type { RulesetFile, Territory } from './types'
import { territoryIpc, territoryKind, territoryName } from './types'
import rulesetJson from '../data/aa_1942.json'

export const ruleset = rulesetJson as unknown as RulesetFile

export const POWER_COLORS: Record<number, string> = {
  0: '#c45c4a', // Soviet Union
  1: '#363636', // Germany
  2: '#f0ed90', // United Kingdom
  3: '#ca9c03', // Japan
  4: '#2d9941', // United States
}

export const NEUTRAL_LAND = '#e9e9e9'
export const NEUTRAL_SEA = '#66acdb'
export const UNOWNED_LAND = '#ff0000'

export type TerritoryPath = {
  id: number
  d: string
}

let geometryLabels: ReadonlyArray<readonly [number, number]> | null = null
let geometryPaths: ReadonlyArray<TerritoryPath> | null = null
let geometryPromise: Promise<void> | null = null

/**
 * Fetch baked map geometry from `ruleset.geometry_url` when set.
 * The JSON has no OpenAPI schema; play uses `labels` + `paths`.
 * Idempotent.
 */
export function ensureGeometry(): Promise<void> {
  if (geometryLabels && geometryPaths) return Promise.resolve()
  if (geometryPromise) return geometryPromise

  const url = ruleset.ruleset.geometry_url
  if (!url) {
    geometryLabels = []
    geometryPaths = []
    return Promise.resolve()
  }

  geometryPromise = fetch(url)
    .then(async (res) => {
      if (!res.ok) {
        throw new Error(`Failed to load geometry from ${url}: ${res.status} ${res.statusText}`)
      }
      const data = (await res.json()) as Partial<BakedGeometry> &
        Partial<EditorExportPayload>
      geometryLabels = Array.isArray(data.labels) ? data.labels : []
      geometryPaths = Array.isArray(data.paths)
        ? data.paths.map((p) => ({ id: p.id, d: p.d }))
        : []
    })
    .catch((err) => {
      geometryPromise = null
      throw err
    })

  return geometryPromise
}

/** Baked territory outlines loaded by `ensureGeometry`, or empty if not ready. */
export function territoryPaths(): ReadonlyArray<TerritoryPath> {
  return geometryPaths ?? []
}

export function powerName(id: PowerId | null | undefined): string {
  if (id === null || id === undefined) return '—'
  return ruleset.catalogs.powers[id]?.name ?? `Power ${id}`
}

export function unitName(id: UnitId): string {
  return ruleset.catalogs.units[id]?.name ?? `Unit ${id}`
}

/** Short map labels for stack tokens (Inf, DD, …). */
const UNIT_ABBREV: Record<number, string> = {
  0: 'Inf',
  1: 'Art',
  2: 'Tnk',
  3: 'AAA',
  4: 'Ftr',
  5: 'Bmb',
  6: 'Trn',
  7: 'Sub',
  8: 'DD',
  9: 'CA',
  10: 'CV',
  11: 'BB',
}

export function unitAbbrev(id: UnitId): string {
  return UNIT_ABBREV[id] ?? `U${id}`
}

export function unitCost(id: UnitId): number {
  return ruleset.catalogs.units[id]?.stats.cost ?? 0
}

/** Territory label centroid in board world space (1024×667), or null if missing. */
export function labelPosition(id: TerritoryId): readonly [number, number] | null {
  const labels = geometryLabels
  if (!labels || id < 0 || id >= labels.length) return null
  const pos = labels[id]
  if (!pos || pos.length < 2) return null
  return pos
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
