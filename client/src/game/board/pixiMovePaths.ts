import { Container, Graphics, Text } from 'pixi.js'
import type { TerritoryId, UnitMove } from '../api/types'
import { labelPosition } from './catalog'
import { BOARD_SPACE_SCALE } from './pixiTerritories'

/** Match queued chip stroke so trails read as the same feedback channel. */
const TRAIL_COLOR = 0x9fd4ff
const TRAIL_ALPHA = 0.85
const LOAD_MARKER_COLOR = 0x6bcb77
const UNLOAD_MARKER_COLOR = 0xf4a261

/** Live board scale — do not snapshot `BOARD_SPACE_SCALE` at module load. */
function pathMetrics() {
  const s = BOARD_SPACE_SCALE
  return {
    trailWidth: 2 * s,
    arrowLen: 10 * s,
    arrowHalfWidth: 5 * s,
    endInset: 8 * s,
    countFontSize: 9 * s,
    markerRadius: 5 * s,
    markerStrokeW: 1.5 * s,
    countBadgePad: 3 * s,
    countBadgeRadius: 3 * s,
  }
}

/** Canvas text is raster; keep a stepped resolution so zoom stays sharp without thrashing. */
const TEXT_RESOLUTION_STEPS = [1, 1.5, 2, 3, 4, 6, 8, 10, 12, 16, 20, 24] as const
const TEXT_RESOLUTION_MAX = TEXT_RESOLUTION_STEPS[TEXT_RESOLUTION_STEPS.length - 1]!

let pathTextResolution = 2

function quantizeTextResolution(value: number): number {
  const capped = Math.min(TEXT_RESOLUTION_MAX, Math.max(1, value))
  for (const step of TEXT_RESOLUTION_STEPS) {
    if (step >= capped - 1e-6) return step
  }
  return TEXT_RESOLUTION_MAX
}

/** Every trail, load/unload marker and count badge is drawn into one Graphics. */
export type MovePathLayer = {
  container: Container
  shapes: Graphics
  texts: Text[]
}

/**
 * Match trail count-label raster density to the board camera zoom.
 * Same approach as stack chips: Pixi Text is canvas-baked, not SDF.
 */
export function setMovePathTextResolution(
  layer: MovePathLayer,
  zoom: number,
  devicePixelRatio = window.devicePixelRatio || 1,
): void {
  const next = quantizeTextResolution(zoom * devicePixelRatio)
  if (next === pathTextResolution) return
  pathTextResolution = next
  for (const text of layer.texts) text.resolution = next
}

export type PathVertexKind = 'travel' | 'load' | 'unload' | 'sea'

export type MoveTrail = {
  /** Territory vertices along the path, including origin. */
  territories: TerritoryId[]
  /** Kind per vertex (aligned with territories). */
  kinds: PathVertexKind[]
  /** Total units sharing this full path. */
  count: number
}

function pathTerritoriesAndKinds(move: UnitMove): {
  territories: TerritoryId[]
  kinds: PathVertexKind[]
} {
  const territories: TerritoryId[] = [move.origin]
  const kinds: PathVertexKind[] = ['sea']
  let sea = move.origin
  for (const step of move.path) {
    if (step.kind === 'Travel') {
      sea = step.territory
      territories.push(sea)
      kinds.push('travel')
    } else if (step.kind === 'Load') {
      territories.push(step.territory)
      kinds.push('load')
      territories.push(sea)
      kinds.push('sea')
    } else {
      territories.push(step.territory)
      kinds.push('unload')
      territories.push(sea)
      kinds.push('sea')
    }
  }
  return { territories, kinds }
}

/**
 * Collapse drafted UnitMoves that share the same path vertices into one trail
 * with a summed unit count.
 */
export function groupMoveTrails(moves: readonly UnitMove[]): MoveTrail[] {
  const byPath = new Map<string, MoveTrail>()
  for (const move of moves) {
    const { territories, kinds } = pathTerritoriesAndKinds(move)
    if (territories.length < 2) continue
    const key = territories.join(':') + '|' + kinds.join(':')
    const existing = byPath.get(key)
    if (existing) {
      existing.count += move.stack.count
    } else {
      byPath.set(key, { territories, kinds, count: move.stack.count })
    }
  }
  return [...byPath.values()]
}

export function buildMovePathLayer(): MovePathLayer {
  const container = new Container()
  container.eventMode = 'none'
  const shapes = new Graphics()
  container.addChild(shapes)
  return { container, shapes, texts: [] }
}

function insetPoint(
  fromX: number,
  fromY: number,
  toX: number,
  toY: number,
  inset: number,
): [number, number] {
  const dx = toX - fromX
  const dy = toY - fromY
  const len = Math.hypot(dx, dy)
  if (len < inset * 2 + 1) return [fromX, fromY]
  const t = inset / len
  return [fromX + dx * t, fromY + dy * t]
}

function drawArrow(
  g: Graphics,
  x0: number,
  y0: number,
  x1: number,
  y1: number,
): void {
  const dx = x1 - x0
  const dy = y1 - y0
  const len = Math.hypot(dx, dy)
  if (len < 1) return

  const ux = dx / len
  const uy = dy / len
  const m = pathMetrics()
  // Tip sits at the inset destination; base sits back along the shaft.
  const baseX = x1 - ux * m.arrowLen
  const baseY = y1 - uy * m.arrowLen
  const px = -uy * m.arrowHalfWidth
  const py = ux * m.arrowHalfWidth

  g.moveTo(x0, y0)
  g.lineTo(baseX, baseY)
  g.stroke({ width: m.trailWidth, color: TRAIL_COLOR, alpha: TRAIL_ALPHA })

  g.moveTo(x1, y1)
  g.lineTo(baseX + px, baseY + py)
  g.lineTo(baseX - px, baseY - py)
  g.closePath()
  g.fill({ color: TRAIL_COLOR, alpha: TRAIL_ALPHA })
}

function drawPolyline(
  g: Graphics,
  points: readonly (readonly [number, number])[],
): void {
  if (points.length < 2) return
  const first = points[0]!
  g.moveTo(first[0], first[1])
  for (let i = 1; i < points.length - 1; i++) {
    const p = points[i]!
    g.lineTo(p[0], p[1])
  }
  const last = points[points.length - 1]!
  const prev = points[points.length - 2]!
  const [x0, y0] = prev
  const [x1, y1] = last
  const dx = x1 - x0
  const dy = y1 - y0
  const len = Math.hypot(dx, dy)
  const m = pathMetrics()
  if (len < 1) {
    g.stroke({ width: m.trailWidth, color: TRAIL_COLOR, alpha: TRAIL_ALPHA })
    return
  }
  const ux = dx / len
  const uy = dy / len
  const baseX = x1 - ux * m.arrowLen
  const baseY = y1 - uy * m.arrowLen
  g.lineTo(baseX, baseY)
  g.stroke({ width: m.trailWidth, color: TRAIL_COLOR, alpha: TRAIL_ALPHA })

  const px = -uy * m.arrowHalfWidth
  const py = ux * m.arrowHalfWidth
  g.moveTo(x1, y1)
  g.lineTo(baseX + px, baseY + py)
  g.lineTo(baseX - px, baseY - py)
  g.closePath()
  g.fill({ color: TRAIL_COLOR, alpha: TRAIL_ALPHA })
}

/**
 * Rebuild multi-leg trails for drafted combat/noncombat UnitMoves.
 * Non-interactive: hits pass through to territories and tokens.
 */
export function syncMovePathLayer(
  layer: MovePathLayer,
  draftMoves: readonly UnitMove[],
): void {
  const graphics = layer.shapes
  graphics.clear()
  for (const text of layer.texts) {
    layer.container.removeChild(text)
    text.destroy()
  }
  layer.texts = []

  const trails = groupMoveTrails(draftMoves)
  for (const trail of trails) {
    const worldPoints: [number, number][] = []
    for (const id of trail.territories) {
      const pos = labelPosition(id)
      if (!pos) {
        worldPoints.length = 0
        break
      }
      worldPoints.push([pos[0], pos[1]])
    }
    if (worldPoints.length < 2) continue

    const first = worldPoints[0]!
    const second = worldPoints[1]!
    const last = worldPoints[worldPoints.length - 1]!
    const prev = worldPoints[worldPoints.length - 2]!
    const m = pathMetrics()
    const [x0, y0] = insetPoint(first[0], first[1], second[0], second[1], m.endInset)
    const [x1, y1] = insetPoint(last[0], last[1], prev[0], prev[1], m.endInset)

    const points: [number, number][] = [[x0, y0]]
    for (let i = 1; i < worldPoints.length - 1; i++) {
      points.push(worldPoints[i]!)
    }
    points.push([x1, y1])

    if (points.length === 2) {
      drawArrow(graphics, points[0]![0], points[0]![1], points[1]![0], points[1]![1])
    } else {
      drawPolyline(graphics, points)
    }

    for (let i = 0; i < trail.kinds.length; i++) {
      const kind = trail.kinds[i]
      if (kind !== 'load' && kind !== 'unload') continue
      const pt = worldPoints[i]
      if (!pt) continue
      graphics.circle(pt[0], pt[1], m.markerRadius)
      graphics.fill({
        color: kind === 'load' ? LOAD_MARKER_COLOR : UNLOAD_MARKER_COLOR,
        alpha: 0.95,
      })
      graphics.stroke({ width: m.markerStrokeW, color: 0x0b1a24, alpha: 0.85 })
    }

    if (trail.count > 1) {
      const mid = points[Math.floor((points.length - 1) / 2)]!
      const next = points[Math.floor((points.length - 1) / 2) + 1] ?? mid
      const midX = (mid[0] + next[0]) / 2
      const midY = (mid[1] + next[1]) / 2
      const label = new Text({
        text: String(trail.count),
        resolution: pathTextResolution,
        style: {
          fontFamily: 'ui-sans-serif, system-ui, sans-serif',
          fontSize: m.countFontSize,
          fontWeight: '700',
          fill: 0x0b1a24,
          align: 'center',
        },
      })
      label.anchor.set(0.5)
      label.x = midX
      label.y = midY

      graphics.roundRect(
        midX - label.width / 2 - m.countBadgePad,
        midY - label.height / 2 - m.countBadgePad,
        label.width + m.countBadgePad * 2,
        label.height + m.countBadgePad * 2,
        m.countBadgeRadius,
      )
      graphics.fill({ color: TRAIL_COLOR, alpha: 0.95 })
      layer.container.addChild(label)
      layer.texts.push(label)
    }
  }
}
