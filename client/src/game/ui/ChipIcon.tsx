import type { StructureId, UnitId } from '../api/types'
import { useGame } from '../GameContext'

export type ChipIconProps = {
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
 * Used by Chip, DockBreakout, battle readout, and territory popover chips.
 */
export function ChipIcon({ unitId, structureId, fallback, showFallback = true }: ChipIconProps) {
  const { config: gameConfig } = useGame()
  const { geometry } = gameConfig
  const silhouette =
    structureId !== undefined
      ? geometry.structureSilhouette(structureId)
      : unitId != null
        ? geometry.unitSilhouette(unitId)
        : undefined

  if (silhouette) {
    return (
      <span
        className={silhouette.aspect === 2 ? 'chip-icon chip-icon-wide' : 'chip-icon'}
        aria-hidden="true"
        dangerouslySetInnerHTML={{ __html: silhouette.svg }}
      />
    )
  }

  if (!showFallback || !fallback) return null

  return (
    <span className="chip-fallback" aria-hidden="true">
      {fallback}
    </span>
  )
}
