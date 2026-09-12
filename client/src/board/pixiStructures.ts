import { Container, Graphics, Text } from 'pixi.js'
import type { GameState, StructureId, TerritoryId } from '../api/types'
import {
  POWER_COLORS,
  contrastInk,
  labelPosition,
  structureAbbrev,
} from './catalog'

const CHIP_H = 11
const CHIP_PAD_X = 3
const CHIP_RADIUS = 2
const FONT_SIZE = 8
const DAMAGE_FONT_SIZE = 8
const DEFAULT_STROKE = 0x2a3324
/** Left of the IPC value, just below the label centroid. */
const OFFSET_X = -22
const OFFSET_Y = 3
const DAMAGE_BADGE_COLOR = 0xf5d0a0

/** Canvas text is raster; keep a stepped resolution so zoom stays sharp without thrashing. */
const TEXT_RESOLUTION_STEPS = [1, 1.5, 2, 3, 4, 6, 8, 10, 12, 16, 20, 24] as const
const TEXT_RESOLUTION_MAX = TEXT_RESOLUTION_STEPS[TEXT_RESOLUTION_STEPS.length - 1]!

let structureTextResolution = 2

function quantizeTextResolution(value: number): number {
  const capped = Math.min(TEXT_RESOLUTION_MAX, Math.max(1, value))
  for (const step of TEXT_RESOLUTION_STEPS) {
    if (step >= capped - 1e-6) return step
  }
  return TEXT_RESOLUTION_MAX
}

/**
 * Match structure label raster density to the board camera zoom.
 * Pixi Text is canvas-baked (not SDF); raising resolution keeps glyphs crisp under world scale.
 */
export function setStructureTextResolution(
  layer: Container,
  zoom: number,
  devicePixelRatio = window.devicePixelRatio || 1,
): void {
  const next = quantizeTextResolution(zoom * devicePixelRatio)
  if (next === structureTextResolution) return
  structureTextResolution = next
  for (const group of layer.children) {
    if (!(group instanceof Container)) continue
    for (const child of group.children) {
      if (child instanceof Text) {
        child.resolution = next
      } else if (child instanceof Container) {
        for (const nested of child.children) {
          if (nested instanceof Text) nested.resolution = next
        }
      }
    }
  }
}

function buildStructureChip(
  structureId: StructureId,
  fill: string,
  damage: number,
): Container {
  const ink = contrastInk(fill)
  const label = structureAbbrev(structureId)

  const text = new Text({
    text: label,
    resolution: structureTextResolution,
    style: {
      fontFamily: 'ui-sans-serif, system-ui, sans-serif',
      fontSize: FONT_SIZE,
      fontWeight: '700',
      fill: ink,
      align: 'center',
    },
  })
  text.anchor.set(0.5)

  const width = Math.max(18, text.width + CHIP_PAD_X * 2)
  const bg = new Graphics()
  bg.roundRect(-width / 2, -CHIP_H / 2, width, CHIP_H, CHIP_RADIUS)
  bg.fill({ color: fill, alpha: 0.92 })
  bg.stroke({
    width: 1.25,
    color: DEFAULT_STROKE,
    alpha: 0.95,
  })

  const chip = new Container()
  chip.eventMode = 'none'
  chip.addChild(bg, text)

  if (damage > 0) {
    const damageText = new Text({
      text: String(damage),
      resolution: structureTextResolution,
      style: {
        fontFamily: 'ui-sans-serif, system-ui, sans-serif',
        fontSize: DAMAGE_FONT_SIZE,
        fontWeight: '700',
        fill: 0x1a1f16,
        align: 'center',
      },
    })
    damageText.anchor.set(0.5)
    const pad = 2.5
    const badgeW = Math.max(11, damageText.width + pad * 2)
    const badgeH = Math.max(10, damageText.height + pad)
    const badge = new Graphics()
    badge.roundRect(-badgeW / 2, -badgeH / 2, badgeW, badgeH, 3)
    badge.fill({ color: DAMAGE_BADGE_COLOR, alpha: 0.98 })
    badge.stroke({ width: 1.25, color: 0x1a1f16, alpha: 0.9 })
    const badgeGroup = new Container()
    badgeGroup.eventMode = 'none'
    // Sit on the top-right corner so the number stays readable over the IC chip.
    badgeGroup.x = width / 2 + 1
    badgeGroup.y = -CHIP_H / 2 - 2
    badgeGroup.addChild(badge, damageText)
    chip.addChild(badgeGroup)
  }

  return chip
}

/**
 * Pixi layer for industrial complexes (and other structures) at geometry label
 * centroids. Non-interactive so territory inspect / move-queue still hit fills.
 */
export function buildStructureLayer(): Container {
  const layer = new Container()
  layer.eventMode = 'none'
  layer.sortableChildren = false
  return layer
}

export function syncStructureLayer(layer: Container, state: GameState | null): void {
  for (const child of layer.removeChildren()) {
    child.destroy({ children: true })
  }
  if (!state) return

  const entries = Object.entries(state.structures).sort(
    ([left], [right]) => Number(left) - Number(right),
  )

  for (const [key, placement] of entries) {
    const id = Number(key) as TerritoryId
    if (!Number.isFinite(id)) continue
    const pos = labelPosition(id)
    if (!pos) continue

    const owner = state.control[String(id)] ?? state.control[id]
    const fill = POWER_COLORS[owner as number] ?? '#888888'
    const chip = buildStructureChip(placement.structure, fill, placement.damage)

    const [cx, cy] = pos
    const group = new Container()
    group.x = cx + OFFSET_X
    group.y = cy + OFFSET_Y
    group.eventMode = 'none'
    group.addChild(chip)
    layer.addChild(group)
  }
}
