import { Container, Graphics, Text } from 'pixi.js'
import type { TerritoryId, UnitMove } from '../api/types'
import type { BoardLayer } from '../api/types'
import type { DraftTrailMove } from '../movement/types'
import type { GameConfig } from './gameConfig'
import type { Geometry } from './geometry'

/** Sizes are in 0–100 board space (height is always 100). */

/** Match queued chip stroke so trails read as the same feedback channel. */
const TRAIL_COLOR = 0x9fd4ff
const SBR_TRAIL_COLOR = 0xd4a017
const TRAIL_WIDTH = 0.32
const SBR_TRAIL_WIDTH = 0.28
const TRAIL_ALPHA = 0.85
const ARROW_LEN = 1.62
const ARROW_HALF_WIDTH = 0.81
/** Pull endpoints inward so the shaft clears chip centroids a bit. */
const END_INSET = 1.3
const COUNT_FONT_SIZE = 1.46
const LOAD_MARKER_COLOR = 0x6bcb77
const UNLOAD_MARKER_COLOR = 0xf4a261
const MARKER_RADIUS = 0.81
const MARKER_STROKE_W = 0.24
const COUNT_BADGE_PAD = 0.49
const COUNT_BADGE_RADIUS = 0.49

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
  /** Transparent travel-edge hit strips (above shapes, below tokens when reordered). */
  hits: Container
  texts: Text[]
  geometry: Geometry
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
  /** Total units sharing this full path + destination layer. */
  count: number
  destinationLayer: BoardLayer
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
 * Collapse drafted UnitMoves that share the same path vertices and destination layer into
 * one trail with a summed unit count.
 */
export function groupMoveTrails(draftMoves: readonly DraftTrailMove[]): MoveTrail[] {
  const byPath = new Map<string, MoveTrail>()
  for (const { move } of draftMoves) {
    const destinationLayer: BoardLayer =
      move.destination_layer === 'structure_airspace' ? 'structure_airspace' : 'default'
    const { territories, kinds } = pathTerritoriesAndKinds(move)
    if (territories.length < 2) continue
    const key = `${destinationLayer}|` + territories.join(':') + '|' + kinds.join(':')
    const existing = byPath.get(key)
    if (existing) {
      existing.count += move.stack.count
    } else {
      byPath.set(key, { territories, kinds, count: move.stack.count, destinationLayer })
    }
  }
  return [...byPath.values()]
}

export function buildMovePathLayer(gameConfig: GameConfig): MovePathLayer {
  const geometry = gameConfig.geometry
  const container = new Container()
  container.eventMode = 'passive'
  const shapes = new Graphics()
  shapes.eventMode = 'none'
  const hits = new Container()
  hits.eventMode = 'static'
  container.addChild(shapes, hits)
  return { container, shapes, hits, texts: [], geometry }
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

function trailStyle(destinationLayer: BoardLayer): { color: number; width: number; dashed: boolean } {
  if (destinationLayer === 'structure_airspace') {
    return { color: SBR_TRAIL_COLOR, width: SBR_TRAIL_WIDTH, dashed: true }
  }
  return { color: TRAIL_COLOR, width: TRAIL_WIDTH, dashed: false }
}

function strokeSegment(
  g: Graphics,
  x0: number,
  y0: number,
  x1: number,
  y1: number,
  color: number,
  width: number,
  dashed: boolean,
): void {
  if (!dashed) {
    g.moveTo(x0, y0)
    g.lineTo(x1, y1)
    g.stroke({ width, color, alpha: TRAIL_ALPHA })
    return
  }
  const dx = x1 - x0
  const dy = y1 - y0
  const len = Math.hypot(dx, dy)
  if (len < 0.01) return
  const ux = dx / len
  const uy = dy / len
  const dash = 1.1
  const gap = 0.7
  let t = 0
  while (t < len) {
    const a = t
    const b = Math.min(len, t + dash)
    g.moveTo(x0 + ux * a, y0 + uy * a)
    g.lineTo(x0 + ux * b, y0 + uy * b)
    g.stroke({ width, color, alpha: TRAIL_ALPHA })
    t = b + gap
  }
}

function drawArrow(
  g: Graphics,
  x0: number,
  y0: number,
  x1: number,
  y1: number,
  destinationLayer: BoardLayer,
): void {
  const { color, width, dashed } = trailStyle(destinationLayer)
  const dx = x1 - x0
  const dy = y1 - y0
  const len = Math.hypot(dx, dy)
  if (len < 1) return

  const ux = dx / len
  const uy = dy / len
  // Tip sits at the inset destination; base sits back along the shaft.
  const baseX = x1 - ux * ARROW_LEN
  const baseY = y1 - uy * ARROW_LEN
  const px = -uy * ARROW_HALF_WIDTH
  const py = ux * ARROW_HALF_WIDTH

  strokeSegment(g, x0, y0, baseX, baseY, color, width, dashed)

  g.moveTo(x1, y1)
  g.lineTo(baseX + px, baseY + py)
  g.lineTo(baseX - px, baseY - py)
  g.closePath()
  g.fill({ color, alpha: TRAIL_ALPHA })
}

function drawPolyline(
  g: Graphics,
  points: readonly (readonly [number, number])[],
  destinationLayer: BoardLayer,
): void {
  if (points.length < 2) return
  const { color, width, dashed } = trailStyle(destinationLayer)
  for (let i = 0; i < points.length - 2; i++) {
    const a = points[i]!
    const b = points[i + 1]!
    strokeSegment(g, a[0], a[1], b[0], b[1], color, width, dashed)
  }
  const last = points[points.length - 1]!
  const prev = points[points.length - 2]!
  const [x0, y0] = prev
  const [x1, y1] = last
  const dx = x1 - x0
  const dy = y1 - y0
  const len = Math.hypot(dx, dy)
  if (len < 1) {
    strokeSegment(g, x0, y0, x1, y1, color, width, dashed)
    return
  }
  const ux = dx / len
  const uy = dy / len
  const baseX = x1 - ux * ARROW_LEN
  const baseY = y1 - uy * ARROW_LEN
  strokeSegment(g, x0, y0, baseX, baseY, color, width, dashed)

  const px = -uy * ARROW_HALF_WIDTH
  const py = ux * ARROW_HALF_WIDTH
  g.moveTo(x1, y1)
  g.lineTo(baseX + px, baseY + py)
  g.lineTo(baseX - px, baseY - py)
  g.closePath()
  g.fill({ color, alpha: TRAIL_ALPHA })
}

/**
 * Rebuild multi-leg trails for drafted combat/noncombat UnitMoves.
 * Optional `onSelectEdge` adds clickable hit strips on Travel hops for list filtering.
 */
export function syncMovePathLayer(
  layer: MovePathLayer,
  draftMoves: readonly DraftTrailMove[],
  onSelectEdge?: (from: TerritoryId, to: TerritoryId) => void,
): void {
  const graphics = layer.shapes
  graphics.clear()
  for (const text of layer.texts) {
    layer.container.removeChild(text)
    text.destroy()
  }
  layer.texts = []
  for (const hit of layer.hits.removeChildren()) {
    hit.destroy()
  }

  const trails = groupMoveTrails(draftMoves)
  for (const trail of trails) {
    const worldPoints: [number, number][] = []
    for (const id of trail.territories) {
      const pos = layer.geometry.labelPosition(id)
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
    const [x0, y0] = insetPoint(first[0], first[1], second[0], second[1], END_INSET)
    const [x1, y1] = insetPoint(last[0], last[1], prev[0], prev[1], END_INSET)

    const points: [number, number][] = [[x0, y0]]
    for (let i = 1; i < worldPoints.length - 1; i++) {
      points.push(worldPoints[i]!)
    }
    points.push([x1, y1])

    if (points.length === 2) {
      drawArrow(graphics, points[0]![0], points[0]![1], points[1]![0], points[1]![1], trail.destinationLayer)
    } else {
      drawPolyline(graphics, points, trail.destinationLayer)
    }

    for (let i = 0; i < trail.kinds.length; i++) {
      const kind = trail.kinds[i]
      if (kind !== 'load' && kind !== 'unload') continue
      const pt = worldPoints[i]
      if (!pt) continue
      graphics.circle(pt[0], pt[1], MARKER_RADIUS)
      graphics.fill({
        color: kind === 'load' ? LOAD_MARKER_COLOR : UNLOAD_MARKER_COLOR,
        alpha: 0.95,
      })
      graphics.stroke({ width: MARKER_STROKE_W, color: 0x0b1a24, alpha: 0.85 })
    }

    if (trail.count > 1) {
      const mid = points[Math.floor((points.length - 1) / 2)]!
      const next = points[Math.floor((points.length - 1) / 2) + 1] ?? mid
      const midX = (mid[0] + next[0]) / 2
      const midY = (mid[1] + next[1]) / 2
      const badgeColor = trailStyle(trail.destinationLayer).color
      const label = new Text({
        text: String(trail.count),
        resolution: pathTextResolution,
        style: {
          fontFamily: 'ui-sans-serif, system-ui, sans-serif',
          fontSize: COUNT_FONT_SIZE,
          fontWeight: '700',
          fill: 0x0b1a24,
          align: 'center',
        },
      })
      label.anchor.set(0.5)
      label.x = midX
      label.y = midY

      graphics.roundRect(
        midX - label.width / 2 - COUNT_BADGE_PAD,
        midY - label.height / 2 - COUNT_BADGE_PAD,
        label.width + COUNT_BADGE_PAD * 2,
        label.height + COUNT_BADGE_PAD * 2,
        COUNT_BADGE_RADIUS,
      )
      graphics.fill({ color: badgeColor, alpha: 0.95 })
      layer.container.addChild(label)
      layer.texts.push(label)
    }
  }

  if (onSelectEdge) {
    const seen = new Set<string>()
    for (const { move } of draftMoves) {
      let tip = move.origin
      for (const step of move.path) {
        if (step.kind !== 'Travel') continue
        const from = tip
        const to = step.territory
        tip = to
        const key = `${from}>${to}`
        if (seen.has(key)) continue
        seen.add(key)
        const a = layer.geometry.labelPosition(from)
        const b = layer.geometry.labelPosition(to)
        if (!a || !b) continue
        const [x0, y0] = insetPoint(a[0], a[1], b[0], b[1], END_INSET)
        const [x1, y1] = insetPoint(b[0], b[1], a[0], a[1], END_INSET)
        addEdgeHit(layer.hits, x0, y0, x1, y1, from, to, onSelectEdge)
      }
    }
  }
}

const EDGE_HIT_HALF = 1.15

function addEdgeHit(
  hits: Container,
  x0: number,
  y0: number,
  x1: number,
  y1: number,
  from: TerritoryId,
  to: TerritoryId,
  onSelectEdge: (from: TerritoryId, to: TerritoryId) => void,
): void {
  const dx = x1 - x0
  const dy = y1 - y0
  const len = Math.hypot(dx, dy)
  if (len < 0.5) return
  const ux = dx / len
  const uy = dy / len
  const px = -uy * EDGE_HIT_HALF
  const py = ux * EDGE_HIT_HALF
  const g = new Graphics()
  g.eventMode = 'static'
  g.cursor = 'pointer'
  g.moveTo(x0 + px, y0 + py)
  g.lineTo(x1 + px, y1 + py)
  g.lineTo(x1 - px, y1 - py)
  g.lineTo(x0 - px, y0 - py)
  g.closePath()
  g.fill({ color: 0xffffff, alpha: 0.001 })
  g.on('pointertap', (event) => {
    event.stopPropagation()
    onSelectEdge(from, to)
  })
  hits.addChild(g)
}
