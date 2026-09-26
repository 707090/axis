import { GraphicsPath, Matrix } from 'pixi.js'
import type { PowerId, StructureId, TerritoryId, UnitId } from '../api/types'
import { catalogEntryIds, NEUTRAL_SEA, ruleset, unitName, UNOWNED_LAND } from './catalog'
import type { BoardGeometry, SymbolGeometry } from './types'

export type TerritoryPath = {
  id: number
  d: string
}

export type UnitSilhouette = {
  path: GraphicsPath
  aspect: number
  svg: string
}

const DEFAULT_BOARD_WIDTH = 100
const DEFAULT_BOARD_HEIGHT = 100
const MISSING_POWER_COLOR = '#888888'

const EMPTY_GEOMETRY: BoardGeometry = {
  width: DEFAULT_BOARD_WIDTH,
  height: DEFAULT_BOARD_HEIGHT,
  catalogs: { powers: {}, units: {}, territories: {}, structures: {} },
}

/**
 * Immutable playtime presentation: board size, territory outlines and labels,
 * unit and structure symbols, and power colors. The player view loads one
 * instance and passes that same reference down. Effects close over it.
 * Replacing the instance would be the player view's responsibility.
 */
export class Geometry {
  readonly width: number
  readonly height: number
  private readonly catalogs: BoardGeometry['catalogs']
  private readonly unitSymbols: Readonly<Record<number, UnitSilhouette | undefined>>
  private readonly structureSymbols: Readonly<Record<number, UnitSilhouette | undefined>>
  private readonly unitsByName: Readonly<Record<string, UnitSilhouette | undefined>>

  private constructor(data: BoardGeometry) {
    this.width = data.width
    this.height = data.height
    freezeValue(data.catalogs)
    this.catalogs = data.catalogs
    this.unitSymbols = symbolTable(data.catalogs.units)
    this.structureSymbols = symbolTable(data.catalogs.structures)
    const byName: Record<string, UnitSilhouette | undefined> = {}
    for (const id of catalogEntryIds(ruleset.catalogs.units)) {
      const name = unitName(id)
      if (!Object.hasOwn(byName, name)) byName[name] = this.unitSymbols[id]
    }
    this.unitsByName = Object.freeze(byName)
    Object.freeze(this)
  }

  /**
   * Fetch presentation JSON from `ruleset.geometry_url` when set.
   * The file has no OpenAPI schema. An empty board is used when the URL is unset.
   */
  static async load(): Promise<Geometry> {
    const url = ruleset.ruleset.geometry_url
    if (!url) return new Geometry(EMPTY_GEOMETRY)

    const base = import.meta.env?.BASE_URL ?? '/'
    const href = /^(https?:)?\/\//i.test(url)
      ? url
      : `${base.endsWith('/') ? base : `${base}/`}${url.replace(/^\//, '')}`

    const res = await fetch(href)
    if (!res.ok) {
      throw new Error(`Failed to load geometry from ${href}: ${res.status} ${res.statusText}`)
    }
    const data = (await res.json()) as Partial<BoardGeometry>
    const catalogs = data.catalogs
    if (!catalogs || typeof catalogs.territories !== 'object' || catalogs.territories === null) {
      throw new Error(`Geometry at ${href} is missing catalogs.territories`)
    }
    return new Geometry({
      generatedBy: data.generatedBy,
      width: typeof data.width === 'number' && data.width > 0 ? data.width : DEFAULT_BOARD_WIDTH,
      height: typeof data.height === 'number' && data.height > 0 ? data.height : DEFAULT_BOARD_HEIGHT,
      catalogs: {
        powers: catalogs.powers ?? {},
        units: catalogs.units ?? {},
        territories: catalogs.territories,
        structures: catalogs.structures ?? {},
      },
    })
  }

  territoryPaths(): ReadonlyArray<TerritoryPath> {
    const territories = this.catalogs.territories
    return catalogEntryIds(territories).flatMap((id) => {
      const path = territories[String(id)]?.path
      return path ? [{ id, d: path }] : []
    })
  }

  /** One baked territory outline, or undefined when that id has no path. */
  territoryPath(id: TerritoryId): TerritoryPath | undefined {
    const path = this.catalogs.territories[String(id)]?.path
    if (!path) {
      console.error(`territory path not found for territory ${id}`)
      return undefined
    }
    return { id, d: path }
  }

  /** Territory label centroid in baked board world space, or null if missing. */
  labelPosition(id: TerritoryId): readonly [number, number] | null {
    const label = this.catalogs.territories[String(id)]?.label
    if (!label || label.length < 2) return null
    return label
  }

  /** Power map fill. Missing colors log and return a gray fallback. */
  powerColor(id: PowerId): string {
    const color = this.catalogs.powers[String(id)]?.color
    if (typeof color === 'string' && color.length > 0) return color
    console.error(`power color not found for power ${id}`)
    return MISSING_POWER_COLOR
  }

  controlFill(owner: PowerId | null | undefined, kind: 'Land' | 'Sea'): string {
    if (owner === null || owner === undefined) {
      return kind === 'Sea' ? NEUTRAL_SEA : UNOWNED_LAND
    }
    return this.powerColor(owner)
  }

  unitSilhouette(id: UnitId): UnitSilhouette | undefined {
    return this.unitSymbols[id]
  }

  /** Resolve a display name through the rules catalog, then look up the baked symbol by id. */
  unitSilhouetteByName(name: string): UnitSilhouette | undefined {
    return this.unitsByName[name]
  }

  structureSilhouette(id: StructureId): UnitSilhouette | undefined {
    return this.structureSymbols[id]
  }
}

function freezeValue(value: unknown): void {
  if (value === null || typeof value !== 'object' || Object.isFrozen(value)) return
  Object.freeze(value)
  for (const child of Object.values(value as Record<string, unknown>)) freezeValue(child)
}

function symbolTable(
  collection: Record<string, SymbolGeometry>,
): Readonly<Record<number, UnitSilhouette | undefined>> {
  const symbols: Record<number, UnitSilhouette | undefined> = {}
  for (const id of catalogEntryIds(collection)) {
    const symbol = collection[String(id)]
    symbols[id] = symbol ? silhouetteFromSymbol(symbol) : undefined
  }
  return Object.freeze(symbols)
}

/** Normalize a baked symbol (`view_box` + `path` + `aspect`) into a Pixi path and a chip SVG. */
function silhouetteFromSymbol(symbol: SymbolGeometry): UnitSilhouette | undefined {
  try {
    const parts = symbol.view_box.split(/[\s,]+/).map(Number)
    const x = parts[0]
    const y = parts[1]
    const w = parts[2]
    const h = parts[3]
    if (x === undefined || y === undefined || w === undefined || h === undefined || !(h > 0)) {
      throw new Error('unit silhouette has an invalid view_box')
    }
    if (!symbol.path) throw new Error('unit silhouette is missing path data')
    const path = new GraphicsPath(symbol.path, true)
    // Land: unit square. Naval: 2×1. Path coords are height-1 so Pixi can scale by iconH.
    const slotW = symbol.aspect
    const s = Math.min(slotW / w, 1 / h)
    path.transform(new Matrix(s, 0, 0, s, -x * s + (slotW - w * s) / 2, -y * s + (1 - h * s) / 2))
    const svg =
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${symbol.view_box}">` +
      `<path fill="currentColor" fill-rule="evenodd" d="${symbol.path}"/></svg>`
    return { path, aspect: symbol.aspect, svg }
  } catch (err) {
    console.error(err)
    return undefined
  }
}
