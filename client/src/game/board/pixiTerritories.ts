import {
  Container,
  Graphics,
  GraphicsContext,
  GraphicsPath,
  Rectangle,
  type Filter,
  type FederatedPointerEvent,
} from 'pixi.js'
import type { GameState, TerritoryId } from '../../api/types'
import { beginLongPress } from './touchGestures'
import {
  BOARD_HEIGHT,
  BOARD_SPACE_SCALE,
  BOARD_WIDTH,
  controlFill,
  describeTerritory,
} from './catalog'

export { BOARD_HEIGHT, BOARD_SPACE_SCALE, BOARD_WIDTH }

const FILL_ALPHA = 1
const STROKE = 0x2a3324
const STROKE_SELECTED = 0x111111

export type TerritoryPath = {
  id: TerritoryId
  d: string
}

type TerritoryShape = {
  id: TerritoryId
  path: GraphicsPath
  /** Never rendered; only used for `containsPoint` hit tests. */
  hit: GraphicsContext
}

/**
 * All territories share three Graphics so the GPU sees a few batches instead
 * of one geometry per territory:
 * - `fills`: every territory fill + base border. Rebuilt only when control changes.
 * - `selection`: the selected territory's heavier border.
 * - `hover`: the hovered territory redrawn on top with the glow filter bound.
 *   Redrawing only that shape keeps the halo inside its own filter texture, so
 *   it cannot bleed across borders.
 */
export type TerritoryLayer = {
  container: Container
  fills: Graphics
  selection: Graphics
  hover: Graphics
  glowFilter: Filter | null
  shapes: TerritoryShape[]
  /** Identity of the last state whose control map was painted into `fills`; undefined before the first paint. */
  paintedState: GameState | null | undefined
  paintedSelected: TerritoryId | null
  paintedHovered: TerritoryId | null
}

function strokeWidths() {
  const s = BOARD_SPACE_SCALE
  return {
    base: 0.5 * s,
    hover: 0.8 * s,
    selected: 1 * s,
  }
}

function drawTerritory(
  g: Graphics,
  path: GraphicsPath,
  fill: string | null,
  strokeWidth: number,
  strokeColor: number,
): void {
  g.path(path)
  if (fill !== null) g.fill({ color: fill, alpha: FILL_ALPHA })
  // Keep stroke inside the territory so shared borders don't fight over outside pixels.
  g.stroke({
    width: strokeWidth,
    color: strokeColor,
    alpha: 1,
    alignment: 1,
  })
}

export function territoryAt(
  layer: TerritoryLayer,
  x: number,
  y: number,
): TerritoryId | null {
  const point = { x, y }
  // Last drawn wins, matching Pixi's child hit order.
  for (let i = layer.shapes.length - 1; i >= 0; i--) {
    const shape = layer.shapes[i]!
    if (shape.hit.containsPoint(point)) return shape.id
  }
  return null
}

/**
 * Build the batched territory layer from SVG path strings.
 * Logical coordinates match the baked board space (`BOARD_WIDTH`×`BOARD_HEIGHT`).
 * A single board-sized hit area routes pointer events; the territory under the
 * pointer is resolved with per-shape `containsPoint` tests.
 */
export function buildTerritoryLayer(
  paths: TerritoryPath[],
  glowFilter: Filter | null,
  onSelect: (id: TerritoryId) => void,
  onHover: (id: TerritoryId | null) => void,
  onRightClick?: (id: TerritoryId) => void,
): TerritoryLayer {
  const container = new Container()
  const fills = new Graphics()
  const selection = new Graphics()
  const hover = new Graphics()
  selection.eventMode = 'none'
  hover.eventMode = 'none'
  hover.visible = false
  container.addChild(fills, selection, hover)

  const shapes: TerritoryShape[] = paths.map(({ id, d }) => {
    const path = new GraphicsPath(d)
    const hit = new GraphicsContext()
    hit.path(path).fill(0)
    return { id, path, hit }
  })

  const layer: TerritoryLayer = {
    container,
    fills,
    selection,
    hover,
    glowFilter,
    shapes,
    paintedState: undefined,
    paintedSelected: null,
    paintedHovered: null,
  }

  fills.eventMode = 'static'
  fills.cursor = 'pointer'
  fills.hitArea = new Rectangle(0, 0, BOARD_WIDTH, BOARD_HEIGHT)
  let pointerId: TerritoryId | null = null
  const resolve = (event: FederatedPointerEvent): TerritoryId | null => {
    const local = event.getLocalPosition(fills)
    return territoryAt(layer, local.x, local.y)
  }
  const track = (event: FederatedPointerEvent) => {
    const next = resolve(event)
    if (next === pointerId) return
    pointerId = next
    onHover(next)
  }
  fills.on('pointerover', track)
  fills.on('pointermove', track)
  fills.on('pointerout', () => {
    if (pointerId === null) return
    pointerId = null
    onHover(null)
  })
  fills.on('pointertap', (event) => {
    const id = resolve(event)
    if (id !== null) onSelect(id)
  })
  if (onRightClick) {
    fills.on('rightclick', (event) => {
      event.preventDefault()
      const id = resolve(event)
      if (id !== null) onRightClick(id)
    })
    fills.on('pointerdown', (event: FederatedPointerEvent) => {
      if (event.pointerType === 'mouse') return
      const id = resolve(event)
      if (id === null) return
      beginLongPress(event.global.x, event.global.y, () => onRightClick(id))
    })
  }

  syncTerritoryFills(layer, null, null, null)
  return layer
}

export function syncTerritoryFills(
  layer: TerritoryLayer,
  state: GameState | null,
  selectedId: TerritoryId | null,
  hoveredId: TerritoryId | null,
): void {
  const widths = strokeWidths()

  const stateChanged = layer.paintedState !== state
  if (stateChanged) {
    layer.paintedState = state
    layer.fills.clear()
    for (const { id, path } of layer.shapes) {
      const info = describeTerritory(id)
      const owner = state?.control[id] ?? null
      drawTerritory(layer.fills, path, controlFill(owner, info.kind), widths.base, STROKE)
    }
  }

  const selectionChanged = layer.paintedSelected !== selectedId
  if (selectionChanged) {
    layer.paintedSelected = selectedId
    layer.selection.clear()
    const shape = layer.shapes.find((entry) => entry.id === selectedId)
    if (shape) {
      drawTerritory(layer.selection, shape.path, null, widths.selected, STROKE_SELECTED)
    }
  }

  // Hover redraws when the target, its owner, or its selected styling may have changed.
  if (layer.paintedHovered !== hoveredId || stateChanged || selectionChanged) {
    layer.paintedHovered = hoveredId
    // Detach the filter before Graphics.clear() — filtered contexts leave null
    // entries in Pixi's render group and crash validateRenderables.
    layer.hover.filters = null
    layer.hover.clear()
    const shape = layer.shapes.find((entry) => entry.id === hoveredId)
    layer.hover.visible = shape !== undefined
    if (shape) {
      layer.hover.filters = layer.glowFilter ? [layer.glowFilter] : null
      const info = describeTerritory(shape.id)
      const owner = state?.control[shape.id] ?? null
      const selected = hoveredId === selectedId
      drawTerritory(
        layer.hover,
        shape.path,
        controlFill(owner, info.kind),
        selected ? widths.selected : widths.hover,
        selected ? STROKE_SELECTED : STROKE,
      )
    }
  }
}
