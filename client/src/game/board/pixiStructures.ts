import { Container, Graphics, Text } from 'pixi.js'
import type { GameState, StructureId, TerritoryId } from '../../api/types'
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

/** All structure chip bodies, tabs and damage badges share one Graphics. */
export type StructureLayer = {
  container: Container
  shapes: Graphics
  texts: Text[]
}

/**
 * Match structure label raster density to the board camera zoom.
 * Pixi Text is canvas-baked (not SDF); raising resolution keeps glyphs crisp under world scale.
 */
export function setStructureTextResolution(
  layer: StructureLayer,
  zoom: number,
  devicePixelRatio = window.devicePixelRatio || 1,
): void {
  const next = quantizeTextResolution(zoom * devicePixelRatio)
  if (next === structureTextResolution) return
  structureTextResolution = next
  for (const text of layer.texts) text.resolution = next
}

function makeText(label: string, fontSize: number, ink: string | number): Text {
  const text = new Text({
    text: label,
    resolution: structureTextResolution,
    style: {
      fontFamily: 'ui-sans-serif, system-ui, sans-serif',
      fontSize,
      fontWeight: '700',
      fill: ink,
      align: 'center',
    },
  })
  text.anchor.set(0.5)
  return text
}

function drawStructureChip(
  layer: StructureLayer,
  cx: number,
  cy: number,
  structureId: StructureId,
  powerColor: string,
  damage: number,
): void {
  const g = layer.shapes
  const text = makeText(structureAbbrev(structureId), FONT_SIZE, contrastInk(CHIP_FILL))
  // Make room for the power-color tab on the left.
  text.position.set(cx + TAB_W / 2, cy)

  const textWidth = Math.max(CHIP_MIN_WIDTH, text.width + CHIP_PAD_X * 2)
  const width = textWidth + TAB_W
  const x = cx - width / 2
  const y = cy - CHIP_H / 2
  g.roundRect(x, y, width, CHIP_H, CHIP_RADIUS)
  g.fill({ color: CHIP_FILL, alpha: 0.96 })
  g.stroke({
    width: CHIP_STROKE_W,
    color: DEFAULT_STROKE,
    alpha: 0.95,
  })

  g.roundRect(x, y, TAB_W + CHIP_RADIUS, CHIP_H, CHIP_RADIUS)
  g.fill({ color: powerColor, alpha: 0.98 })
  // Square off the tab's right edge so it reads as a left-side stripe.
  g.rect(x + TAB_W, y, TAB_JOIN, CHIP_H)
  g.fill({ color: CHIP_FILL, alpha: 0.96 })

  layer.container.addChild(text)
  layer.texts.push(text)

  if (damage > 0) {
    const damageText = makeText(String(damage), DAMAGE_FONT_SIZE, 0x1a1f16)
    const badgeW = Math.max(DAMAGE_MIN_W, damageText.width + DAMAGE_PAD * 2)
    const badgeH = Math.max(DAMAGE_MIN_H, damageText.height + DAMAGE_PAD)
    // Sit above the chip, clear of unit stacks that fan below the label centroid.
    const badgeY = cy - CHIP_H / 2 - badgeH / 2 - DAMAGE_GAP
    g.roundRect(cx - badgeW / 2, badgeY - badgeH / 2, badgeW, badgeH, DAMAGE_RADIUS)
    g.fill({ color: DAMAGE_BADGE_COLOR, alpha: 0.98 })
    g.stroke({ width: CHIP_STROKE_W, color: 0x1a1f16, alpha: 0.9 })
    damageText.position.set(cx, badgeY)
    layer.container.addChild(damageText)
    layer.texts.push(damageText)
  }
}

/**
 * Pixi layer for industrial complexes (and other structures) at geometry label
 * centroids. Non-interactive so territory inspect / move-queue still hit fills.
 * Cream chip body with a power-colored left tab keeps markers readable on dark
 * or light territory fills.
 */
export function buildStructureLayer(): StructureLayer {
  const container = new Container()
  container.eventMode = 'none'
  const shapes = new Graphics()
  container.addChild(shapes)
  return { container, shapes, texts: [] }
}

export function syncStructureLayer(layer: StructureLayer, state: GameState | null): void {
  layer.shapes.clear()
  for (const text of layer.texts) {
    layer.container.removeChild(text)
    text.destroy()
  }
  layer.texts = []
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
    drawStructureChip(
      layer,
      pos[0] + OFFSET_X,
      pos[1] + OFFSET_Y,
      placement.structure,
      powerColor,
      placement.damage,
    )
  }
}
