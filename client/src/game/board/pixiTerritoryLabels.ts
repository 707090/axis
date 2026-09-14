import { Container, Graphics, Text } from 'pixi.js'
import { describeTerritory, labelPosition, ruleset } from './catalog'
import { BOARD_SPACE_SCALE } from './pixiTerritories'

const STAR_FILL = 0xffd24a
const STAR_STROKE = 0x1a1f16

/** Live board scale — do not snapshot `BOARD_SPACE_SCALE` at module load. */
function labelMetrics() {
  const s = BOARD_SPACE_SCALE
  const starRadius = 6 * s
  return {
    nameFontSize: 8 * s,
    ipcFontSize: 7 * s,
    lineGap: 1 * s,
    nameStrokeW: 2.5 * s,
    ipcStrokeW: 2 * s,
    nameWrapWidth: 72 * s,
    starRadius,
    starInner: starRadius * 0.382,
    starGap: 1 * s,
    starStrokeW: 1 * s,
  }
}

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

type StarSpec = {
  cx: number
  cy: number
  /** Offset above the label centroid before local label scaling. */
  offsetY: number
}

/**
 * Label groups scale with zoom individually, so victory-city stars are
 * redrawn into one shared Graphics at the current label scale instead of
 * living as one Graphics per group.
 */
export type TerritoryLabelLayer = {
  container: Container
  groups: Container[]
  texts: Text[]
  stars: Graphics
  starSpecs: StarSpec[]
  starScale: number
}

function drawStars(layer: TerritoryLabelLayer, scale: number): void {
  if (scale === layer.starScale) return
  layer.starScale = scale
  const g = layer.stars
  g.clear()
  const m = labelMetrics()
  const outer = m.starRadius * scale
  const inner = m.starInner * scale
  for (const { cx, cy, offsetY } of layer.starSpecs) {
    const y0 = cy + offsetY * scale
    for (let i = 0; i < 5; i++) {
      const outerAngle = -Math.PI / 2 + (i * 2 * Math.PI) / 5
      const innerAngle = outerAngle + Math.PI / 5
      const ox = cx + Math.cos(outerAngle) * outer
      const oy = y0 + Math.sin(outerAngle) * outer
      const ix = cx + Math.cos(innerAngle) * inner
      const iy = y0 + Math.sin(innerAngle) * inner
      if (i === 0) g.moveTo(ox, oy)
      else g.lineTo(ox, oy)
      g.lineTo(ix, iy)
    }
    g.closePath()
    g.fill({ color: STAR_FILL })
    g.stroke({ color: STAR_STROKE, width: m.starStrokeW * scale })
  }
}

/**
 * Match territory label raster density to the board camera zoom, and soften
 * world growth so names/IPC stay readable without covering unit chips.
 */
export function setTerritoryLabelView(
  layer: TerritoryLabelLayer,
  zoom: number,
  devicePixelRatio = window.devicePixelRatio || 1,
): void {
  const scale = labelLocalScale(zoom)
  const next = quantizeTextResolution(zoom * scale * devicePixelRatio)
  if (next !== labelTextResolution) {
    labelTextResolution = next
    for (const text of layer.texts) text.resolution = next
  }
  for (const group of layer.groups) group.scale.set(scale)
  drawStars(layer, scale)
}

/**
 * Static Pixi layer: land territory name + IPC at geometry label centroids.
 * Sea zones are omitted to avoid clutter; IPC is land-only.
 */
export function buildTerritoryLabelLayer(): TerritoryLabelLayer {
  const container = new Container()
  container.eventMode = 'none'
  const stars = new Graphics()
  const layer: TerritoryLabelLayer = {
    container,
    groups: [],
    texts: [],
    stars,
    starSpecs: [],
    starScale: 0,
  }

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
    const m = labelMetrics()

    const name = new Text({
      text: info.name,
      resolution: labelTextResolution,
      style: {
        fontFamily: 'ui-sans-serif, system-ui, sans-serif',
        fontSize: m.nameFontSize,
        fontWeight: '700',
        fill: 0xffffff,
        align: 'center',
        stroke: { color: 0x1a1f16, width: m.nameStrokeW },
        wordWrap: true,
        wordWrapWidth: m.nameWrapWidth,
        lineHeight: m.nameFontSize + m.lineGap,
      },
    })
    name.anchor.set(0.5, 1)

    const ipc = new Text({
      text: String(info.ipc),
      resolution: labelTextResolution,
      style: {
        fontFamily: 'ui-sans-serif, system-ui, sans-serif',
        fontSize: m.ipcFontSize,
        fontWeight: '700',
        fill: 0xfff3c4,
        align: 'center',
        stroke: { color: 0x1a1f16, width: m.ipcStrokeW },
      },
    })
    ipc.anchor.set(0.5, 0)

    // Name sits just above the centroid; IPC just below — chips stay further down.
    name.y = -m.lineGap / 2
    ipc.y = m.lineGap / 2

    group.addChild(name, ipc)
    if (info.traits.includes('VictoryCity')) {
      // Sit above the name so unit chips at the centroid do not cover the marker.
      layer.starSpecs.push({
        cx,
        cy,
        offsetY: name.y - name.height - m.starGap - m.starRadius,
      })
    }
    container.addChild(group)
    layer.groups.push(group)
    layer.texts.push(name, ipc)
  }

  // Stars sit above every label group so names never cover them.
  container.addChild(stars)
  drawStars(layer, 1)
  return layer
}
