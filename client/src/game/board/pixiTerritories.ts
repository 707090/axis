import {
  Container,
  Graphics,
  GraphicsContext,
  GraphicsPath,
  Rectangle,
  type Filter,
  type FederatedPointerEvent,
} from 'pixi.js'
import type { GameState, TerritoryId } from '../api/types'
import { beginLongPress } from './touchGestures'
import {
  BOARD_HEIGHT,
  BOARD_WIDTH,
  controlFill,
  describeTerritory,
} from './catalog'

export { BOARD_HEIGHT, BOARD_WIDTH }

const FILL_ALPHA = 1
const STROKE = 0x2a3324
const STROKE_SELECTED = 0x111111
/** Combat-move legal destinations (red wash over the territory fill). */
const HIGHLIGHT_FILL = 0xc62828
const HIGHLIGHT_FILL_ALPHA = 0.42
const HIGHLIGHT_STROKE = 0x8b0000
/** Sizes are in 0–100 board space (height is always 100). */
const STROKE_W = 0.08
const STROKE_HOVER_W = 0.13
const STROKE_SELECTED_W = 0.16
const STROKE_HIGHLIGHT_W = 0.14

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
 * Territories share a few Graphics so the GPU sees a few batches instead
 * of one geometry per territory:
 * - `fills`: every territory fill + base border. Rebuilt only when control changes.
 * - `highlights`: combat-move legal destinations (red overlay).
 * - `selection`: the selected territory's heavier border.
 * - `hover`: the hovered territory redrawn on top with the glow filter bound.
 *   Redrawing only that shape keeps the halo inside its own filter texture, so
 *   it cannot bleed across borders.
 */
export type TerritoryLayer = {
  container: Container
  fills: Graphics
  highlights: Graphics
  selection: Graphics
  hover: Graphics
  glowFilter: Filter | null
  shapes: TerritoryShape[]
  /** Identity of the last state whose control map was painted into `fills`; undefined before the first paint. */
  paintedState: GameState | null | undefined
  paintedSelected: TerritoryId | null
  paintedHovered: TerritoryId | null
  paintedHighlightKey: string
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

function drawHighlightOverlay(g: Graphics, path: GraphicsPath): void {
  g.path(path)
  g.fill({ color: HIGHLIGHT_FILL, alpha: HIGHLIGHT_FILL_ALPHA })
  g.stroke({
    width: STROKE_HIGHLIGHT_W,
    color: HIGHLIGHT_STROKE,
    alpha: 0.95,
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
  const highlights = new Graphics()
  const selection = new Graphics()
  const hover = new Graphics()
  highlights.eventMode = 'none'
  selection.eventMode = 'none'
  hover.eventMode = 'none'
  hover.visible = false
  container.addChild(fills, highlights, selection, hover)

  const shapes: TerritoryShape[] = paths.map(({ id, d }) => {
    const path = new GraphicsPath(d)
    const hit = new GraphicsContext()
    hit.path(path).fill(0)
    return { id, path, hit }
  })

  const layer: TerritoryLayer = {
    container,
    fills,
    highlights,
    selection,
    hover,
    glowFilter,
    shapes,
    paintedState: undefined,
    paintedSelected: null,
    paintedHovered: null,
    paintedHighlightKey: '',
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

  syncTerritoryFills(layer, null, null, null, [])
  return layer
}

export function syncTerritoryFills(
  layer: TerritoryLayer,
  state: GameState | null,
  selectedId: TerritoryId | null,
  hoveredId: TerritoryId | null,
  highlightedIds: readonly TerritoryId[] = [],
): void {
  const stateChanged = layer.paintedState !== state
  if (stateChanged) {
    layer.paintedState = state
    layer.fills.clear()
    for (const { id, path } of layer.shapes) {
      const info = describeTerritory(id)
      const owner = state?.control[id] ?? null
      drawTerritory(layer.fills, path, controlFill(owner, info.kind), STROKE_W, STROKE)
    }
  }

  const selectionChanged = layer.paintedSelected !== selectedId
  if (selectionChanged) {
    layer.paintedSelected = selectedId
    layer.selection.clear()
    const shape = layer.shapes.find((entry) => entry.id === selectedId)
    if (shape) {
      drawTerritory(layer.selection, shape.path, null, STROKE_SELECTED_W, STROKE_SELECTED)
    }
  }

  const nextHighlightKey =
    highlightedIds.length === 0
      ? ''
      : [...new Set(highlightedIds)].sort((a, b) => a - b).join(',')
  const highlightChanged = layer.paintedHighlightKey !== nextHighlightKey
  if (highlightChanged) {
    layer.paintedHighlightKey = nextHighlightKey
    layer.highlights.clear()
    if (nextHighlightKey.length > 0) {
      const want = new Set(highlightedIds)
      for (const { id, path } of layer.shapes) {
        if (want.has(id)) drawHighlightOverlay(layer.highlights, path)
      }
    }
  }

  // Hover redraws when the target, its owner, selected styling, or destination wash may have changed.
  if (layer.paintedHovered !== hoveredId || stateChanged || selectionChanged || highlightChanged) {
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
        selected ? STROKE_SELECTED_W : STROKE_HOVER_W,
        selected ? STROKE_SELECTED : STROKE,
      )
      if (highlightedIds.includes(shape.id)) {
        drawHighlightOverlay(layer.hover, shape.path)
      }
    }
  }
}
