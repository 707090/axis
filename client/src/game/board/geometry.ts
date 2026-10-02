import './nodePixiShim'
import { GraphicsPath, Matrix } from 'pixi.js'
import type { BoardGeometry, PowerGeometry, PowerId, StructureId, SymbolGeometry, TerritoryId, UnitId } from '../api/types'
import { catalogEntryIds, NEUTRAL_SEA, UNOWNED_LAND } from './catalogUtil'

export type TerritoryBBox = readonly [number, number, number, number]

export type TerritoryPath = {
  id: number
  path: string
  /** Pick outline when authored; otherwise null (runtime falls back to `path`). */
  hitzone: string | null
  bbox: TerritoryBBox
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
  powers: {},
  units: {},
  territories: {},
  structures: {},
}

/**
 * Immutable playtime presentation: board size, territory outlines and labels,
 * unit and structure symbols, and power colors. Built from the GameConfig
 * document's embedded flattened `geometry` (no separate fetch).
 */
export class Geometry {
  readonly width: number
  readonly height: number
  private readonly powers: BoardGeometry['powers']
  private readonly territories: BoardGeometry['territories']
  private readonly unitSymbols: Readonly<Record<number, UnitSilhouette | undefined>>
  private readonly structureSymbols: Readonly<Record<number, UnitSilhouette | undefined>>

  private constructor(data: BoardGeometry) {
    this.width = data.width
    this.height = data.height
    freezeValue(data.powers)
    freezeValue(data.units)
    freezeValue(data.territories)
    freezeValue(data.structures)
    this.powers = data.powers
    this.territories = data.territories
    this.unitSymbols = symbolTable(data.units)
    this.structureSymbols = symbolTable(data.structures)
    Object.freeze(this)
  }

  /**
   * Build presentation from wire `BoardGeometry` when present. An empty board
   * is used when geometry is omitted (tiny / tests).
   */
  static fromBoardGeometry(data: BoardGeometry | undefined): Geometry {
    if (!data) return new Geometry(EMPTY_GEOMETRY)
    if (typeof data.territories !== 'object' || data.territories === null) {
      throw new Error('GameConfig geometry is missing territories')
    }
    return new Geometry({
      width: typeof data.width === 'number' && data.width > 0 ? data.width : DEFAULT_BOARD_WIDTH,
      height: typeof data.height === 'number' && data.height > 0 ? data.height : DEFAULT_BOARD_HEIGHT,
      powers: data.powers ?? {},
      units: data.units ?? {},
      territories: data.territories,
      structures: data.structures ?? {},
    })
  }

  territoryPaths(): ReadonlyArray<TerritoryPath> {
    const territories = this.territories
    return catalogEntryIds(territories).flatMap((id) => {
      const entry = readTerritoryPath(id, territories[String(id)])
      return entry ? [entry] : []
    })
  }

  /** One baked territory outline, or undefined when that id has no path. */
  territoryPath(id: TerritoryId): TerritoryPath | undefined {
    const entry = readTerritoryPath(id, this.territories[String(id)])
    if (!entry) {
      console.error(`territory path not found for territory ${id}`)
      return undefined
    }
    return entry
  }

  /** Territory label centroid in baked board world space, or null if missing. */
  labelPosition(id: TerritoryId): readonly [number, number] | null {
    const label = this.territories[String(id)]?.label
    if (!label || label.length < 2) return null
    return label
  }

  /**
   * Power presentation color. Defaults to map-fill `base`; pass `chip_fill` or
   * `territory_popover_stripe` for those accents. Missing values log and return gray.
   */
  powerColor(id: PowerId, role: keyof PowerGeometry = 'base'): string {
    const color = this.powers[String(id)]?.[role]
    if (typeof color === 'string' && color.length > 0) return color
    console.error(`power ${role} not found for power ${id}`)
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

  structureSilhouette(id: StructureId): UnitSilhouette | undefined {
    return this.structureSymbols[id]
  }
}

function readTerritoryPath(
  id: number,
  entry: BoardGeometry['territories'][string] | undefined,
): TerritoryPath | undefined {
  const path = entry?.path
  if (typeof path !== 'string' || path.length === 0) return undefined
  const bbox = entry?.bbox
  if (!Array.isArray(bbox) || bbox.length < 4) {
    console.error(`territory bbox missing for territory ${id}`)
    return undefined
  }
  const [minX, minY, maxX, maxY] = bbox
  if (
    typeof minX !== 'number' ||
    typeof minY !== 'number' ||
    typeof maxX !== 'number' ||
    typeof maxY !== 'number'
  ) {
    console.error(`territory bbox invalid for territory ${id}`)
    return undefined
  }
  const hitzone = typeof entry?.hitzone === 'string' && entry.hitzone.length > 0 ? entry.hitzone : null
  return { id, path, hitzone, bbox: [minX, minY, maxX, maxY] }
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
    const [x, y, w, h] = symbol.view_box.split(/[\s,]+/).map(Number)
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
