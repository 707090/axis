import type { StructureId, UnitId } from '../api/types'
import { useGame } from '../GameContext'
import './ChipIcon.css'
import clsx from 'clsx'

export type ChipIconProps = {
  unitId?: UnitId | null
  structureId?: StructureId
  /** Fallback text when there is no silhouette. */
  fallback?: string
}

/**
 * SVG unit or structure icon, with an optional text fallback if the icon is not available.
 */
export function ChipIcon({ unitId, structureId, fallback }: ChipIconProps) {
  const { config: { geometry } } = useGame()
  const silhouette =
    structureId !== undefined
      ? geometry.structureSilhouette(structureId)
      : unitId != null
        ? geometry.unitSilhouette(unitId)
        : undefined

  if (silhouette) {
    return (
      <span
        className={clsx('chip-icon', { 'chip-icon-wide': silhouette.aspect === 2 })}
        aria-hidden="true"
        dangerouslySetInnerHTML={{ __html: silhouette.svg }}
      />
    )
  } else if (!!fallback){
    return (
      <span className="chip-fallback" aria-hidden="true">
        {fallback}
      </span>
    )
  } else {
    return null
  }
}
