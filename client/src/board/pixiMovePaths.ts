import { Container, Graphics, Text } from 'pixi.js'
import type { TerritoryId } from '../api/types'
import type { QueuedMove } from '../movement/moveQueue'
import { labelPosition } from './catalog'

/** Match queued chip stroke so trails read as the same feedback channel. */
const TRAIL_COLOR = 0x9fd4ff
const TRAIL_WIDTH = 2
const TRAIL_ALPHA = 0.85
const ARROW_LEN = 10
const ARROW_HALF_WIDTH = 5
/** Pull endpoints inward so the shaft clears chip centroids a bit. */
const END_INSET = 8
const COUNT_FONT_SIZE = 9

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

/**
 * Match trail count-label raster density to the board camera zoom.
 * Same approach as stack chips: Pixi Text is canvas-baked, not SDF.
 */
export function setMovePathTextResolution(
  layer: Container,
  zoom: number,
  devicePixelRatio = window.devicePixelRatio || 1,
): void {
  const next = quantizeTextResolution(zoom * devicePixelRatio)
  if (next === pathTextResolution) return
  pathTextResolution = next
  for (const group of layer.children) {
    if (!(group instanceof Container)) continue
    for (const child of group.children) {
      if (child instanceof Text) child.resolution = next
    }
  }
}

export type MoveTrail = {
  origin: TerritoryId
  destination: TerritoryId
  /** Total units sharing this origin→destination leg. */
  count: number
}

/**
 * Collapse queued stack moves that share the same origin and destination
 * into one trail with a summed unit count.
 */
export function groupMoveTrails(moves: readonly QueuedMove[]): MoveTrail[] {
  const byLeg = new Map<string, MoveTrail>()
  for (const move of moves) {
    const key = `${move.origin}:${move.destination}`
    const existing = byLeg.get(key)
    if (existing) {
      existing.count += move.stack.count
    } else {
      byLeg.set(key, {
        origin: move.origin,
        destination: move.destination,
        count: move.stack.count,
      })
    }
  }
  return [...byLeg.values()]
}

export function buildMovePathLayer(): Container {
  const layer = new Container()
  layer.eventMode = 'none'
  layer.sortableChildren = false
  return layer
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
  // Tip sits at the inset destination; base sits back along the shaft.
  const baseX = x1 - ux * ARROW_LEN
  const baseY = y1 - uy * ARROW_LEN
  const px = -uy * ARROW_HALF_WIDTH
  const py = ux * ARROW_HALF_WIDTH

  g.moveTo(x0, y0)
  g.lineTo(baseX, baseY)
  g.stroke({ width: TRAIL_WIDTH, color: TRAIL_COLOR, alpha: TRAIL_ALPHA })

  g.moveTo(x1, y1)
  g.lineTo(baseX + px, baseY + py)
  g.lineTo(baseX - px, baseY - py)
  g.closePath()
  g.fill({ color: TRAIL_COLOR, alpha: TRAIL_ALPHA })
}

/**
 * Rebuild origin→destination arrows for queued combat/noncombat moves.
 * Non-interactive: hits pass through to territories and tokens.
 */
export function syncMovePathLayer(
  layer: Container,
  queuedMoves: readonly QueuedMove[],
): void {
  for (const child of layer.removeChildren()) {
    child.destroy({ children: true })
  }

  const trails = groupMoveTrails(queuedMoves)
  for (const trail of trails) {
    const from = labelPosition(trail.origin)
    const to = labelPosition(trail.destination)
    if (!from || !to) continue

    const [ox, oy] = from
    const [dx, dy] = to
    const [x0, y0] = insetPoint(ox, oy, dx, dy, END_INSET)
    const [x1, y1] = insetPoint(dx, dy, ox, oy, END_INSET)

    const group = new Container()
    group.eventMode = 'none'

    const g = new Graphics()
    drawArrow(g, x0, y0, x1, y1)
    group.addChild(g)

    if (trail.count > 1) {
      const midX = (x0 + x1) / 2
      const midY = (y0 + y1) / 2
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

      const pad = 3
      const badge = new Graphics()
      badge.roundRect(
        midX - label.width / 2 - pad,
        midY - label.height / 2 - pad,
        label.width + pad * 2,
        label.height + pad * 2,
        3,
      )
      badge.fill({ color: TRAIL_COLOR, alpha: 0.95 })
      group.addChild(badge, label)
    }

    layer.addChild(group)
  }
}
