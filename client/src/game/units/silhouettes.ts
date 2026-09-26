import { GraphicsPath, Matrix } from 'pixi.js'
import type { UnitId } from '../api/types'
import { catalogEntryIds, geometryCatalogs, ruleset, unitName } from '../board/catalog'
import type { SymbolGeometry } from '../board/types'

export type UnitSilhouette = {
  path: GraphicsPath
  aspect: number
  svg: string
}

const cache = new Map<string, UnitSilhouette | undefined>()

/** Normalize a baked symbol (`view_box` + `path` + `aspect`) into a Pixi path and a chip SVG. */
export function silhouetteFromSymbol(symbol: SymbolGeometry): UnitSilhouette | undefined {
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
    path.transform(
      new Matrix(s, 0, 0, s, -x * s + (slotW - w * s) / 2, -y * s + (1 - h * s) / 2),
    )
    const svg =
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${symbol.view_box}">` +
      `<path fill="currentColor" fill-rule="evenodd" d="${symbol.path}"/></svg>`
    return { path, aspect: symbol.aspect, svg }
  } catch (err) {
    console.error(err)
    return undefined
  }
}

/** Baked unit or structure symbol. Returns undefined before geometry has loaded. */
export function catalogSilhouette(
  collection: 'units' | 'structures',
  id: number,
): UnitSilhouette | undefined {
  const catalogs = geometryCatalogs()
  if (!catalogs) return undefined
  const key = `${collection}:${id}`
  if (cache.has(key)) return cache.get(key)
  const symbol = catalogs[collection][String(id)]
  const silhouette = symbol ? silhouetteFromSymbol(symbol) : undefined
  cache.set(key, silhouette)
  return silhouette
}

export function unitSilhouette(id: UnitId): UnitSilhouette | undefined {
  return catalogSilhouette('units', id)
}

/** Resolve a display name through the rules catalog, then look up the baked symbol by id. */
export function unitSilhouetteByName(name: string): UnitSilhouette | undefined {
  for (const id of catalogEntryIds(ruleset.catalogs.units)) {
    if (unitName(id) === name) return unitSilhouette(id)
  }
  return undefined
}
