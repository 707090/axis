import { Container, Graphics, Text } from 'pixi.js'
import { describeTerritory, labelPosition, ruleset } from './catalog'
import { BOARD_SPACE_SCALE } from './pixiTerritories'

const S = BOARD_SPACE_SCALE
const NAME_FONT_SIZE = 8 * S
const IPC_FONT_SIZE = 7 * S
const LINE_GAP = 1 * S
const NAME_STROKE_W = 2.5 * S
const IPC_STROKE_W = 2 * S
const NAME_WRAP_WIDTH = 72 * S
const STAR_RADIUS = 6 * S
const STAR_INNER = STAR_RADIUS * 0.382
const STAR_GAP = 1 * S
const STAR_STROKE_W = 1 * S
const STAR_FILL = 0xffd24a
const STAR_STROKE = 0x1a1f16
/** Soften label growth under camera zoom so chips stay readable. */
const ZOOM_SCALE_POWER = 0.45

/** Canvas text is raster; keep a stepped resolution so zoom stays sharp without thrashing. */
const TEXT_RESOLUTION_STEPS = [1, 1.5, 2, 3, 4, 6, 8, 10, 12, 16, 20, 24] as const
const TEXT_RESOLUTION_MAX = TEXT_RESOLUTION_STEPS[TEXT_RESOLUTION_STEPS.length - 1]!

let labelTextResolution = 2

function quantizeTextResolution(value: number): number {
  const capped = Math.min(TEXT_RESOLUTION_MAX, Math.max(1, value))
  for (const step of TEXT_RESOLUTION_STEPS) {
    if (step >= capped - 1e-6) return step
  }
  return TEXT_RESOLUTION_MAX
}

function labelLocalScale(zoom: number): number {
  return 1 / Math.pow(Math.max(zoom, 0.5), ZOOM_SCALE_POWER)
}

/**
 * Match territory label raster density to the board camera zoom, and soften
 * world growth so names/IPC stay readable without covering unit chips.
 */
export function setTerritoryLabelView(
  layer: Container,
  zoom: number,
  devicePixelRatio = window.devicePixelRatio || 1,
): void {
  const scale = labelLocalScale(zoom)
  const next = quantizeTextResolution(zoom * scale * devicePixelRatio)
  const resolutionChanged = next !== labelTextResolution
  if (resolutionChanged) labelTextResolution = next

  for (const group of layer.children) {
    if (!(group instanceof Container)) continue
    group.scale.set(scale)
    if (!resolutionChanged) continue
    for (const child of group.children) {
      if (child instanceof Text) child.resolution = next
    }
  }
}

/**
 * Static Pixi layer: land territory name + IPC at geometry label centroids.
 * Sea zones are omitted to avoid clutter; IPC is land-only.
 */
export function buildTerritoryLabelLayer(): Container {
  const layer = new Container()
  layer.eventMode = 'none'
  layer.sortableChildren = false

  const count = ruleset.catalogs.territories.length
  for (let id = 0; id < count; id++) {
    const info = describeTerritory(id)
    if (info.kind !== 'Land') continue
    const pos = labelPosition(id)
    if (!pos) continue

    const [cx, cy] = pos
    const group = new Container()
    group.x = cx
    group.y = cy
    group.eventMode = 'none'

    const name = new Text({
      text: info.name,
      resolution: labelTextResolution,
      style: {
        fontFamily: 'ui-sans-serif, system-ui, sans-serif',
        fontSize: NAME_FONT_SIZE,
        fontWeight: '700',
        fill: 0xffffff,
        align: 'center',
        stroke: { color: 0x1a1f16, width: NAME_STROKE_W },
        wordWrap: true,
        wordWrapWidth: NAME_WRAP_WIDTH,
        lineHeight: NAME_FONT_SIZE + S,
      },
    })
    name.anchor.set(0.5, 1)

    const ipc = new Text({
      text: String(info.ipc),
      resolution: labelTextResolution,
      style: {
        fontFamily: 'ui-sans-serif, system-ui, sans-serif',
        fontSize: IPC_FONT_SIZE,
        fontWeight: '700',
        fill: 0xfff3c4,
        align: 'center',
        stroke: { color: 0x1a1f16, width: IPC_STROKE_W },
      },
    })
    ipc.anchor.set(0.5, 0)

    // Name sits just above the centroid; IPC just below — chips stay further down.
    name.y = -LINE_GAP / 2
    ipc.y = LINE_GAP / 2

    group.addChild(name, ipc)
    if (info.traits.includes('VictoryCity')) {
      const star = new Graphics()
      star.eventMode = 'none'
      for (let i = 0; i < 5; i++) {
        const outerAngle = -Math.PI / 2 + (i * 2 * Math.PI) / 5
        const innerAngle = outerAngle + Math.PI / 5
        const ox = Math.cos(outerAngle) * STAR_RADIUS
        const oy = Math.sin(outerAngle) * STAR_RADIUS
        const ix = Math.cos(innerAngle) * STAR_INNER
        const iy = Math.sin(innerAngle) * STAR_INNER
        if (i === 0) star.moveTo(ox, oy)
        else star.lineTo(ox, oy)
        star.lineTo(ix, iy)
      }
      star.closePath()
      star.fill({ color: STAR_FILL })
      star.stroke({ color: STAR_STROKE, width: STAR_STROKE_W })
      // Sit above the name so unit chips at the centroid do not cover the marker.
      star.y = name.y - name.height - STAR_GAP - STAR_RADIUS
      group.addChild(star)
    }
    layer.addChild(group)
  }

  return layer
}
