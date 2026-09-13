import { Container, Graphics, Text } from 'pixi.js'
import type { GameState, StructureId, TerritoryId } from '../api/types'
import {
  POWER_COLORS,
  contrastInk,
  darkenHex,
  labelPosition,
  structureAbbrev,
} from './catalog'
import { BOARD_SPACE_SCALE } from './pixiTerritories'

const S = BOARD_SPACE_SCALE
const CHIP_H = 12 * S
const CHIP_PAD_X = 3 * S
const CHIP_RADIUS = 2 * S
const TAB_W = 3.5 * S
const TAB_JOIN = CHIP_RADIUS + 0.5 * S
const FONT_SIZE = 9 * S
const DAMAGE_FONT_SIZE = 9 * S
const CHIP_MIN_WIDTH = 16 * S
const CHIP_STROKE_W = 1.25 * S
const CHIP_FILL = '#f4f1e6'
const DEFAULT_STROKE = 0x2a3324
/** Left of the IPC value, just below the label centroid. */
const OFFSET_X = -28 * S
const OFFSET_Y = -4 * S
const DAMAGE_BADGE_COLOR = 0xf5d0a0
const DAMAGE_PAD = 2.5 * S
const DAMAGE_MIN_W = 11 * S
const DAMAGE_MIN_H = 10 * S
const DAMAGE_RADIUS = 3 * S
const DAMAGE_GAP = 2 * S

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
  powerColor: string,
  damage: number,
): Container {
  const label = structureAbbrev(structureId)
  const ink = contrastInk(CHIP_FILL)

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
  // Make room for the power-color tab on the left.
  text.x = TAB_W / 2

  const textWidth = Math.max(CHIP_MIN_WIDTH, text.width + CHIP_PAD_X * 2)
  const width = textWidth + TAB_W
  const bg = new Graphics()
  bg.roundRect(-width / 2, -CHIP_H / 2, width, CHIP_H, CHIP_RADIUS)
  bg.fill({ color: CHIP_FILL, alpha: 0.96 })
  bg.stroke({
    width: CHIP_STROKE_W,
    color: DEFAULT_STROKE,
    alpha: 0.95,
  })

  const tab = new Graphics()
  const tabX = -width / 2
  const tabY = -CHIP_H / 2
  tab.roundRect(tabX, tabY, TAB_W + CHIP_RADIUS, CHIP_H, CHIP_RADIUS)
  tab.fill({ color: powerColor, alpha: 0.98 })
  // Square off the tab's right edge so it reads as a left-side stripe.
  tab.rect(tabX + TAB_W, tabY, TAB_JOIN, CHIP_H)
  tab.fill({ color: CHIP_FILL, alpha: 0.96 })

  const chip = new Container()
  chip.eventMode = 'none'
  chip.addChild(bg, tab, text)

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
    const badgeW = Math.max(DAMAGE_MIN_W, damageText.width + DAMAGE_PAD * 2)
    const badgeH = Math.max(DAMAGE_MIN_H, damageText.height + DAMAGE_PAD)
    const badge = new Graphics()
    badge.roundRect(-badgeW / 2, -badgeH / 2, badgeW, badgeH, DAMAGE_RADIUS)
    badge.fill({ color: DAMAGE_BADGE_COLOR, alpha: 0.98 })
    badge.stroke({ width: CHIP_STROKE_W, color: 0x1a1f16, alpha: 0.9 })
    const badgeGroup = new Container()
    badgeGroup.eventMode = 'none'
    // Sit above the chip, clear of unit stacks that fan below the label centroid.
    badgeGroup.x = 0
    badgeGroup.y = -CHIP_H / 2 - badgeH / 2 - DAMAGE_GAP
    badgeGroup.addChild(badge, damageText)
    chip.addChild(badgeGroup)
  }

  return chip
}

/**
 * Pixi layer for industrial complexes (and other structures) at geometry label
 * centroids. Non-interactive so territory inspect / move-queue still hit fills.
 * Cream chip body with a power-colored left tab keeps markers readable on dark
 * or light territory fills.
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
    const powerColor = darkenHex(POWER_COLORS[owner as number] ?? '#888888')
    const chip = buildStructureChip(placement.structure, powerColor, placement.damage)

    const [cx, cy] = pos
    const group = new Container()
    group.x = cx + OFFSET_X
    group.y = cy + OFFSET_Y
    group.eventMode = 'none'
    group.addChild(chip)
    layer.addChild(group)
  }
}
