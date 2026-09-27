import { useMemo } from 'react'
import type { GameState, TerritoryId } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import type { Geometry } from '../board/geometry'
import './TerritoryMini.css'

/** Approx bbox from path numbers (good enough for outline chips). */
function approxPathBBox(d: string): { x: number; y: number; w: number; h: number } | null {
  const nums = d.match(/-?\d*\.?\d+(?:e[-+]?\d+)?/gi)
  if (!nums || nums.length < 4) return null
  let minX = Infinity
  let minY = Infinity
  let maxX = -Infinity
  let maxY = -Infinity
  for (let i = 0; i + 1 < nums.length; i += 2) {
    const x = Number(nums[i])
    const y = Number(nums[i + 1])
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue
    minX = Math.min(minX, x)
    maxX = Math.max(maxX, x)
    minY = Math.min(minY, y)
    maxY = Math.max(maxY, y)
  }
  if (!Number.isFinite(minX) || maxX <= minX || maxY <= minY) return null
  const pad = Math.max((maxX - minX) * 0.08, (maxY - minY) * 0.08, 0.4)
  return {
    x: minX - pad,
    y: minY - pad,
    w: maxX - minX + pad * 2,
    h: maxY - minY + pad * 2,
  }
}

export type TerritoryMiniProps = {
  gameConfig: GameConfig
  geometry: Geometry
  territoryId: TerritoryId
  state: GameState
  height?: number
}

/** Small territory outline SVG tinted by current controller. */
export function TerritoryMini({
  gameConfig,
  geometry,
  territoryId,
  state,
  height = 22,
}: TerritoryMiniProps) {
  const info = gameConfig.describeTerritory(territoryId)
  const owner = state.control[territoryId] ?? state.control[String(territoryId)] ?? null
  const fill = geometry.controlFill(owner, info.kind)
  const path = useMemo(() => geometry.territoryPath(territoryId), [territoryId])
  const box = path ? approxPathBBox(path.d) : null
  const viewBox = box
    ? `${box.x} ${box.y} ${box.w} ${box.h}`
    : `0 0 ${geometry.width} ${geometry.height}`
  const width = box ? Math.max(12, Math.round((height * box.w) / box.h)) : height

  if (!path) {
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
      <path d={path.d} fill={fill} stroke="#243447" strokeWidth={box ? box.w * 0.03 : 0.35} />
    </svg>
  )
}
