import type { StructureId } from '../api/types'
import { catalogSilhouette, type UnitSilhouette } from '../units/silhouettes'

/** Same shape as unit silhouettes — Pixi path + DOM SVG for dock chips. */
export type StructureSilhouette = UnitSilhouette

export function structureSilhouette(id: StructureId): StructureSilhouette | undefined {
  return catalogSilhouette('structures', id)
}
