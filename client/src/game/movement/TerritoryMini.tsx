import { useMemo } from 'react'
import type { GameState, TerritoryId } from '../api/types'
import { useGame } from '../GameContext'
import './TerritoryMini.css'

export type TerritoryMiniProps = {
  territoryId: TerritoryId
  state: GameState
  height?: number
}

/** Small territory outline SVG tinted by current controller. */
export function TerritoryMini({ territoryId, state, height = 22 }: TerritoryMiniProps) {
  const { config: gameConfig } = useGame()
  const { geometry } = gameConfig
  const info = gameConfig.describeTerritory(territoryId)
  const owner = state.control[territoryId] ?? state.control[String(territoryId)] ?? null
  const fill = geometry.controlFill(owner, info.kind)
  const territory = useMemo(() => geometry.territoryPath(territoryId), [territoryId])
  const [minX, minY, maxX, maxY] = territory?.bbox ?? [0, 0, geometry.width, geometry.height]
  const boxW = maxX - minX
  const boxH = maxY - minY
  const pad = Math.max(boxW * 0.08, boxH * 0.08, 0.4)
  const viewX = minX - pad
  const viewY = minY - pad
  const viewW = boxW + pad * 2
  const viewH = boxH + pad * 2
  const viewBox = `${viewX} ${viewY} ${viewW} ${viewH}`
  const width = boxH > 0 ? Math.max(12, Math.round((height * viewW) / viewH)) : height

  if (!territory) {
    return (
      <span className="territory-mini territory-mini-fallback" style={{ height }} title={info.name}>
        {info.name.slice(0, 3)}
      </span>
    )
  }

  return (
    <svg
      className="territory-mini"
      width={width}
      height={height}
      viewBox={viewBox}
      aria-hidden="true"
      focusable="false"
    >
      <path d={territory.path} fill={fill} stroke="#243447" strokeWidth={viewW * 0.03} />
    </svg>
  )
}
