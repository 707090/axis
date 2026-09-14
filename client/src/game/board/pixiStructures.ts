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

const CHIP_FILL = '#f4f1e6'
const DEFAULT_STROKE = 0x2a3324
const DAMAGE_BADGE_COLOR = 0xf5d0a0

/** Live board scale — do not snapshot `BOARD_SPACE_SCALE` at module load. */
function structureMetrics() {
  const s = BOARD_SPACE_SCALE
  const chipRadius = 2 * s
  return {
    chipH: 12 * s,
    chipPadX: 3 * s,
    chipRadius,
    tabW: 3.5 * s,
    tabJoin: chipRadius + 0.5 * s,
    fontSize: 9 * s,
    damageFontSize: 9 * s,
    chipMinWidth: 16 * s,
    chipStrokeW: 1.25 * s,
    offsetX: -28 * s,
    offsetY: -4 * s,
    damagePad: 2.5 * s,
    damageMinW: 11 * s,
    damageMinH: 10 * s,
    damageRadius: 3 * s,
    damageGap: 2 * s,
  }
}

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
  const m = structureMetrics()
  const text = makeText(structureAbbrev(structureId), m.fontSize, contrastInk(CHIP_FILL))
  // Make room for the power-color tab on the left.
  text.position.set(cx + m.tabW / 2, cy)

  const textWidth = Math.max(m.chipMinWidth, text.width + m.chipPadX * 2)
  const width = textWidth + m.tabW
  const x = cx - width / 2
  const y = cy - m.chipH / 2
  g.roundRect(x, y, width, m.chipH, m.chipRadius)
  g.fill({ color: CHIP_FILL, alpha: 0.96 })
  g.stroke({
    width: m.chipStrokeW,
    color: DEFAULT_STROKE,
    alpha: 0.95,
  })

  g.roundRect(x, y, m.tabW + m.chipRadius, m.chipH, m.chipRadius)
  g.fill({ color: powerColor, alpha: 0.98 })
  // Square off the tab's right edge so it reads as a left-side stripe.
  g.rect(x + m.tabW, y, m.tabJoin, m.chipH)
  g.fill({ color: CHIP_FILL, alpha: 0.96 })

  layer.container.addChild(text)
  layer.texts.push(text)

  if (damage > 0) {
    const damageText = makeText(String(damage), m.damageFontSize, 0x1a1f16)
    const badgeW = Math.max(m.damageMinW, damageText.width + m.damagePad * 2)
    const badgeH = Math.max(m.damageMinH, damageText.height + m.damagePad)
    // Sit above the chip, clear of unit stacks that fan below the label centroid.
    const badgeY = cy - m.chipH / 2 - badgeH / 2 - m.damageGap
    g.roundRect(cx - badgeW / 2, badgeY - badgeH / 2, badgeW, badgeH, m.damageRadius)
    g.fill({ color: DAMAGE_BADGE_COLOR, alpha: 0.98 })
    g.stroke({ width: m.chipStrokeW, color: 0x1a1f16, alpha: 0.9 })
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
    const m = structureMetrics()
    drawStructureChip(
      layer,
      pos[0] + m.offsetX,
      pos[1] + m.offsetY,
      placement.structure,
      powerColor,
      placement.damage,
    )
  }
}
