import type { StructureId, UnitId } from '../api/types'
import type { Geometry } from '../board/geometry'

export type DockChipIconProps = {
  geometry: Geometry
  /** When set, render this instead of a unit/structure silhouette (e.g. AA). */
  glyph?: string
  unitId?: UnitId | null
  structureId?: StructureId
  /**
   * Fallback text when there is no glyph/silhouette.
   * Ignored when `showFallback` is false (e.g. DockBreakout meta).
   */
  fallback?: string
  /** When false, render nothing if there is no glyph/silhouette. Defaults to true. */
  showFallback?: boolean
}

/**
 * Shared chip icon body: glyph, unit/structure silhouette, or short fallback text.
 * Used by DockChip, DockBreakout, battle readout, and territory popover chips.
 */
export function DockChipIcon({
  geometry,
  glyph,
  unitId,
  structureId,
  fallback,
  showFallback = true,
}: DockChipIconProps) {
  if (glyph) {
    return (
      <span className="dock-chip-glyph" aria-hidden="true">
        {glyph}
      </span>
    )
  }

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
    <span className="dock-chip-glyph" aria-hidden="true">
      {fallback}
    </span>
  )
}
