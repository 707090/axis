import type { StructureId } from '../api/types'
import { catalogEntryIds, ruleset, structureName } from '../board/catalog'
import { catalogSilhouette, type UnitSilhouette } from '../units/silhouettes'

/** Same shape as unit silhouettes — Pixi path + DOM SVG for dock chips. */
export type StructureSilhouette = UnitSilhouette

export function structureSilhouette(id: StructureId): StructureSilhouette | undefined {
  return catalogSilhouette('structures', id)
}

/** Resolve a display name through the rules catalog, then look up the baked symbol by id. */
export function structureSilhouetteByName(name: string): StructureSilhouette | undefined {
  for (const id of catalogEntryIds(ruleset.catalogs.structures)) {
    if (structureName(id) === name) return structureSilhouette(id)
  }
  return undefined
}
