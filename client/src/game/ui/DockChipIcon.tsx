import type { StructureId, UnitId } from '../api/types'
import type { Geometry } from '../board/geometry'

export type DockChipIconProps = {
  geometry: Geometry
  unitId?: UnitId | null
  structureId?: StructureId
  /**
   * Fallback text when there is no silhouette.
   * Ignored when `showFallback` is false (e.g. DockBreakout meta).
   */
  fallback?: string
  /** When false, render nothing if there is no silhouette. Defaults to true. */
  showFallback?: boolean
}

/**
 * Shared chip icon body: unit/structure silhouette, or short fallback text.
 * Used by DockChip, DockBreakout, battle readout, and territory popover chips.
 */
export function DockChipIcon({
  geometry,
  unitId,
  structureId,
  fallback,
  showFallback = true,
}: DockChipIconProps) {
  const silhouette =
    structureId !== undefined
      ? geometry.structureSilhouette(structureId)
      : unitId != null
        ? geometry.unitSilhouette(unitId)
        : undefined

  if (silhouette) {
    return (
      <span
        className={
          silhouette.aspect === 2 ? 'dock-chip-icon dock-chip-icon-wide' : 'dock-chip-icon'
        }
        aria-hidden="true"
        dangerouslySetInnerHTML={{ __html: silhouette.svg }}
      />
    )
  }

  if (!showFallback || !fallback) return null

  return (
    <span className="dock-chip-fallback" aria-hidden="true">
      {fallback}
    </span>
  )
}
