import type { StructureId } from '../api/types'
import { structureName } from '../board/catalog'
import { silhouetteFromSvg, type UnitSilhouette } from '../units/silhouettes'
import factorySvg from './icons/factory.svg?raw'

/** Same shape as unit silhouettes — Pixi path + DOM SVG for dock chips. */
export type StructureSilhouette = UnitSilhouette

/**
 * Catalog structure name → silhouette. 1942 2e only ships Industrial Complex;
 * later editions can add names here the same way units do.
 */
const SILHOUETTES: Record<string, StructureSilhouette | undefined> = {
  'Industrial Complex': silhouetteFromSvg(factorySvg),
}

export function structureSilhouette(id: StructureId): StructureSilhouette | undefined {
  return SILHOUETTES[structureName(id)]
}

export function structureSilhouetteByName(name: string): StructureSilhouette | undefined {
  return SILHOUETTES[name]
}
