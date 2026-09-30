import {
  Container,
  FillPattern,
  Graphics,
  GraphicsContext,
  GraphicsPath,
  Matrix,
  Rectangle,
  Texture,
  type Filter,
  type FederatedPointerEvent,
} from 'pixi.js'
import type { GameState, TerritoryId } from '../api/types'
import { beginLongPress } from './touchGestures'
import type { GameConfig } from './gameConfig'
import type { Geometry, TerritoryPath } from './geometry'
import { EMPTY_HIGHLIGHTS, type Highlight } from './boardHighlights'

export type { TerritoryPath }

const FILL_ALPHA = 1
const STROKE = 0x2a3324
const STROKE_SELECTED = 0x111111
/** Sizes are in 0–100 board space (height is always 100). */
const STROKE_W = 0.08
const STROKE_HOVER_W = 0.13
const STROKE_SELECTED_W = 0.16
/** 8×8 hatch tile → ~1 board unit so hatch reads as stripes, not a solid wash. */
const HATCH_SCALE = 0.125

let hatchFill: FillPattern | null | undefined
let hatchPaintKey = ''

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
 * - `highlights`: territory overlay paints.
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
  geometry: Geometry
  gameConfig: GameConfig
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

function hatchPattern(paint: Highlight): FillPattern | null {
  const key = `${paint.fill}:${paint.stroke}`
  if (hatchFill !== undefined && hatchPaintKey === key) return hatchFill
  hatchPaintKey = key
  hatchFill = null
  if (typeof document === 'undefined') return null
  try {
    const size = 8
    const canvas = document.createElement('canvas')
    canvas.width = size
    canvas.height = size
    const ctx = canvas.getContext('2d')
    if (!ctx) return null
    ctx.fillStyle = `#${paint.fill.toString(16).padStart(6, '0')}`
    ctx.fillRect(0, 0, size, size)
    ctx.strokeStyle = `#${paint.stroke.toString(16).padStart(6, '0')}`
    ctx.lineWidth = 1.5
    ctx.beginPath()
    ctx.moveTo(-2, 2)
    ctx.lineTo(2, -2)
    ctx.moveTo(0, size)
    ctx.lineTo(size, 0)
    ctx.moveTo(size - 2, size + 2)
    ctx.lineTo(size + 2, size - 2)
    ctx.stroke()
    const pattern = new FillPattern({
      texture: Texture.from(canvas),
      repetition: 'repeat',
    })
    pattern.setTransform(new Matrix().scale(HATCH_SCALE, HATCH_SCALE))
    hatchFill = pattern
  } catch {
    hatchFill = null
  }
  return hatchFill
}

function drawHighlightOverlay(g: Graphics, path: GraphicsPath, paint: Highlight): void {
  g.path(path)
  const hatch = paint.hatch ? hatchPattern(paint) : null
  if (hatch) {
    g.fill({ fill: hatch, alpha: paint.fillAlpha })
  } else {
    g.fill({ color: paint.fill, alpha: paint.fillAlpha })
  }
  g.stroke({
    width: paint.strokeWidth,
    color: paint.stroke,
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
 * Logical coordinates match the baked board space.
 * A single board-sized hit area routes pointer events; the territory under the
 * pointer is resolved with per-shape `containsPoint` tests.
 */
export function buildTerritoryLayer(
  gameConfig: GameConfig,
  glowFilter: Filter | null,
  onSelect: (id: TerritoryId | null, event: FederatedPointerEvent) => void,
  onHover: (id: TerritoryId | null) => void,
  onRightClick?: (id: TerritoryId) => void,
): TerritoryLayer {
  const geometry = gameConfig.geometry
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

  const shapes: TerritoryShape[] = geometry.territoryPaths().map(({ id, d }) => {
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
    geometry,
    gameConfig,
    shapes,
    paintedState: undefined,
    paintedSelected: null,
    paintedHovered: null,
    paintedHighlightKey: '',
  }

  fills.eventMode = 'static'
  fills.cursor = 'pointer'
  fills.hitArea = new Rectangle(0, 0, geometry.width, geometry.height)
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
    onSelect(id, event)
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
  territoryHighlights: ReadonlyMap<TerritoryId, Highlight> = EMPTY_HIGHLIGHTS,
): void {
  const stateChanged = layer.paintedState !== state
  if (stateChanged) {
    layer.paintedState = state
    layer.fills.clear()
    for (const { id, path } of layer.shapes) {
      const info = layer.gameConfig.describeTerritory(id)
      const owner = state?.control[id] ?? null
      drawTerritory(layer.fills, path, layer.geometry.controlFill(owner, info.kind), STROKE_W, STROKE)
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
    territoryHighlights.size === 0
      ? ''
      : [...territoryHighlights.entries()]
          .map(
            ([id, paint]) =>
              `${id}:${paint.fill}:${paint.fillAlpha}:${paint.stroke}:${paint.strokeWidth}:${Number(paint.hatch)}`,
          )
          .sort()
          .join(',')
  const highlightChanged = layer.paintedHighlightKey !== nextHighlightKey
  if (highlightChanged) {
    layer.paintedHighlightKey = nextHighlightKey
    layer.highlights.clear()
    if (nextHighlightKey.length > 0) {
      for (const { id, path } of layer.shapes) {
        const paint = territoryHighlights.get(id)
        if (paint !== undefined) drawHighlightOverlay(layer.highlights, path, paint)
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
      const info = layer.gameConfig.describeTerritory(shape.id)
      const owner = state?.control[shape.id] ?? null
      const selected = hoveredId === selectedId
      drawTerritory(
        layer.hover,
        shape.path,
        layer.geometry.controlFill(owner, info.kind),
        selected ? STROKE_SELECTED_W : STROKE_HOVER_W,
        selected ? STROKE_SELECTED : STROKE,
      )
      const hoverPaint = territoryHighlights.get(shape.id)
      if (hoverPaint !== undefined) {
        drawHighlightOverlay(layer.hover, shape.path, hoverPaint)
      }
    }
  }
}
