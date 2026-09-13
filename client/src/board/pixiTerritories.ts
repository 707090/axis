import { Container, Graphics, GraphicsPath } from 'pixi.js'
import type { GameState, TerritoryId } from '../api/types'
import bakedTerritoryPaths from '../data/aa_1942_territory_paths.json'
import { controlFill, describeTerritory } from './catalog'

/** Board world size matches baked path coordinate space (height normalized to 100). */
export const BOARD_WIDTH = bakedTerritoryPaths.width
export const BOARD_HEIGHT = bakedTerritoryPaths.height

/**
 * Lengths authored in source SVG / editor space scale into baked board space
 * (same factor as path normalize).
 */
export const BOARD_SPACE_SCALE = bakedTerritoryPaths.normalize.scale

const FILL_ALPHA = 1
const HOVER_ALPHA = 1
const SELECTED_ALPHA = 1
const STROKE = 0x2a3324
const STROKE_SELECTED = 0x111111
const STROKE_WIDTH = 0.5 * BOARD_SPACE_SCALE
const STROKE_HOVER = 0.8 * BOARD_SPACE_SCALE
const STROKE_SELECTED_WIDTH = 1 * BOARD_SPACE_SCALE

export type TerritoryPath = {
  id: TerritoryId
  d: string
}

export type TerritoryGraphic = {
  id: TerritoryId
  graphics: Graphics
  path: GraphicsPath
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
  // Keep stroke inside the territory so shared borders don't fight over outside pixels.
  graphics.stroke({
    width: strokeWidth,
    color: strokeColor,
    alpha: 1,
    alignment: 1,
  })
}

/**
 * Build interactive territory Graphics from SVG path strings.
 * Logical coordinates match the baked board space (`BOARD_WIDTH`×`BOARD_HEIGHT`).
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
