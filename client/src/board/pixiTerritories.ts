import { Container, Graphics, GraphicsPath } from 'pixi.js'
import type { GameState, TerritoryId } from '../api/types'
import { controlFill, describeTerritory } from './catalog'

export const BOARD_WIDTH = 1024
export const BOARD_HEIGHT = 667

const FILL_ALPHA = 0.58
const HOVER_ALPHA = 0.72
const SELECTED_ALPHA = 0.78
const STROKE = 0x2a3324
const STROKE_SELECTED = 0x111111
const STROKE_WIDTH = 1.25
const STROKE_HOVER = 2.5
const STROKE_SELECTED_WIDTH = 3

export type TerritoryPath = {
  id: TerritoryId
  d: string
}

export type TerritoryGraphic = {
  id: TerritoryId
  graphics: Graphics
  path: GraphicsPath
}

/** Parse territory path data from the ruleset SVG. */
export function parseTerritoryPaths(svgRaw: string): TerritoryPath[] {
  const doc = new DOMParser().parseFromString(svgRaw, 'image/svg+xml')
  const nodes = doc.querySelectorAll('[data-territory-id]')
  const out: TerritoryPath[] = []
  nodes.forEach((node) => {
    const rawId = node.getAttribute('data-territory-id')
    const d = node.getAttribute('d')
    if (rawId === null || !d) return
    const id = Number(rawId)
    if (!Number.isFinite(id)) return
    out.push({ id: id as TerritoryId, d })
  })
  return out
}

function paintTerritory(
  graphic: TerritoryGraphic,
  fill: string,
  selected: boolean,
  hovered: boolean,
): void {
  const { graphics, path } = graphic
  const alpha = selected
    ? SELECTED_ALPHA
    : hovered
      ? HOVER_ALPHA
      : FILL_ALPHA
  const strokeWidth = selected
    ? STROKE_SELECTED_WIDTH
    : hovered
      ? STROKE_HOVER
      : STROKE_WIDTH
  const strokeColor = selected ? STROKE_SELECTED : STROKE

  graphics.clear()
  graphics.path(path)
  graphics.fill({ color: fill, alpha })
  graphics.stroke({ width: strokeWidth, color: strokeColor, alpha: 1 })
}

/**
 * Build interactive territory Graphics from SVG path strings.
 * Logical coordinates match the board viewBox (1024×667).
 */
export function buildTerritoryLayer(
  paths: TerritoryPath[],
  onSelect: (id: TerritoryId) => void,
  onHover: (id: TerritoryId | null) => void,
  onRightClick?: (id: TerritoryId) => void,
): { layer: Container; graphics: TerritoryGraphic[] } {
  const layer = new Container()
  const graphics: TerritoryGraphic[] = []

  for (const { id, d } of paths) {
    const path = new GraphicsPath(d)
    const g = new Graphics()
    g.eventMode = 'static'
    g.cursor = 'pointer'
    g.on('pointertap', () => onSelect(id))
    g.on('pointerover', () => onHover(id))
    g.on('pointerout', () => onHover(null))
    if (onRightClick) {
      g.on('rightclick', (event) => {
        event.preventDefault()
        onRightClick(id)
      })
    }

    const entry: TerritoryGraphic = { id, graphics: g, path }
    const info = describeTerritory(id)
    paintTerritory(entry, controlFill(null, info.kind), false, false)
    graphics.push(entry)
    layer.addChild(g)
  }

  return { layer, graphics }
}

export function syncTerritoryFills(
  graphics: TerritoryGraphic[],
  state: GameState | null,
  selectedId: TerritoryId | null,
  hoveredId: TerritoryId | null,
): void {
  for (const entry of graphics) {
    const info = describeTerritory(entry.id)
    const owner = state?.control[entry.id] ?? null
    paintTerritory(
      entry,
      controlFill(owner, info.kind),
      selectedId === entry.id,
      hoveredId === entry.id,
    )
  }
}
