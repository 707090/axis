import { Container, Graphics, GraphicsPath, Matrix, Rectangle, Text, type FederatedPointerEvent } from 'pixi.js'
import type { BoardLayer, GameState, TerritoryId, UnitStackIds } from '../api/types'
import { unitSilhouette, type UnitSilhouette } from '../units/silhouettes'
import {
  BOARD_LAYERS,
  canSelectStackAfterDraft,
  isMovableStack,
  stackDraftDisplayCount,
  stackDraftKey,
  type SelectedStack,
  type StackDraftKey,
} from '../movement/moveQueue'
import {
  POWER_COLORS,
  contrastInk,
  darkenHex,
  labelPosition,
  stackCount,
  stackPower,
  stackUnit,
  unitAbbrev,
} from './catalog'
import { BOARD_SPACE_SCALE } from './pixiTerritories'
import { beginLongPress } from './touchGestures'

/** Live board scale — do not snapshot `BOARD_SPACE_SCALE` at module load. */
function tokenMetrics() {
  const s = BOARD_SPACE_SCALE
  const chipH = 14 * s
  const chipRadius = 2 * s
  return {
    chipH,
    chipPadX: 2.5 * s,
    chipGap: 1 * s,
    chipRadius,
    badgeW: 3.5 * s,
    fontSize: 8 * s,
    chipMinWidth: 16 * s,
    iconPad: 1.5 * s,
    iconTextGap: 1.5 * s,
    strokeSelectedW: 2 * s,
    strokeQueuedW: 1.75 * s,
    strokeDefaultW: 1 * s,
    badgeJoin: chipRadius + 0.5 * s,
    stackOriginY: chipH / 2 + 2 * s,
  }
}

const SELECTED_SCALE = 1.08
const DEFAULT_STROKE = 0x2a3324
const UNSELECTABLE_STROKE = 0x9aa194
const SELECTED_STROKE = 0xfff1a8
const QUEUED_STROKE = 0x9fd4ff

/** Side badges for overlay board layers (default has none). */
const LAYER_BADGE: Partial<Record<BoardLayer, number>> = {
  submerged: 0x3b82f6,
  structure_airspace: 0xffffff,
  beaches: 0xd2b48c,
}

/** Canvas text is raster; keep a stepped resolution so zoom stays sharp without thrashing. */
const TEXT_RESOLUTION_STEPS = [1, 1.5, 2, 3, 4, 6, 8, 10, 12, 16, 20, 24] as const
const TEXT_RESOLUTION_MAX = TEXT_RESOLUTION_STEPS[TEXT_RESOLUTION_STEPS.length - 1]!

let tokenTextResolution = 2

function quantizeTextResolution(value: number): number {
  const capped = Math.min(TEXT_RESOLUTION_MAX, Math.max(1, value))
  for (const step of TEXT_RESOLUTION_STEPS) {
    if (step >= capped - 1e-6) return step
  }
  return TEXT_RESOLUTION_MAX
}

/**
 * Every chip body, badge, and unit silhouette on the board is drawn into one
 * Graphics so the whole token pass is a single batched geometry. Count labels
 * stay individual Text sprites; interaction uses render-less hit Containers
 * instead of per-chip display trees.
 */
export type TokenLayer = {
  container: Container
  shapes: Graphics
  texts: Text[]
  hits: Container
}

/**
 * Match token label raster density to the board camera zoom.
 * Pixi Text is canvas-baked (not SDF); raising resolution keeps glyphs crisp under world scale.
 */
export function setTokenTextResolution(
  layer: TokenLayer,
  zoom: number,
  devicePixelRatio = window.devicePixelRatio || 1,
): void {
  const next = quantizeTextResolution(zoom * devicePixelRatio)
  if (next === tokenTextResolution) return
  tokenTextResolution = next
  for (const text of layer.texts) text.resolution = next
}

function stackLabel(stack: UnitStackIds, displayCount: number, hasIcon: boolean): string {
  const damaged = stack.abilities?.sustain_damage === true
  if (hasIcon) {
    if (displayCount > 0) return damaged ? `${displayCount}*` : String(displayCount)
    return damaged ? '*' : ''
  }
  const abbrev = unitAbbrev(stackUnit(stack))
  // Bare abbrev means 0 remaining (emptied-by-draft origin chip). Count ≥ 1 always shows ×N.
  const base = displayCount > 0 ? `${abbrev}×${displayCount}` : abbrev
  return damaged ? `${base}*` : base
}

function chipStroke(selected: boolean, queued: boolean, selectable: boolean): number {
  if (selected) return SELECTED_STROKE
  if (queued) return QUEUED_STROKE
  return selectable ? DEFAULT_STROKE : UNSELECTABLE_STROKE
}

type ChipSpec = {
  text: Text | null
  fill: string
  ink: number
  icon: UnitSilhouette | undefined
  badgeColor: number | undefined
  width: number
  selected: boolean
  queued: boolean
  selectable: boolean
}

function measureChip(
  stack: UnitStackIds,
  boardLayer: BoardLayer,
  selected: boolean,
  queued: boolean,
  selectable: boolean,
  displayCount: number,
): ChipSpec {
  const power = stackPower(stack)
  const fill = darkenHex(POWER_COLORS[power] ?? '#888888')
  const ink = contrastInk(fill)
  const badgeColor = LAYER_BADGE[boardLayer]
  const icon = unitSilhouette(stackUnit(stack))
  const label = stackLabel(stack, displayCount, icon !== undefined)
  const m = tokenMetrics()

  let text: Text | null = null
  if (label) {
    text = new Text({
      text: label,
      resolution: tokenTextResolution,
      style: {
        fontFamily: 'ui-sans-serif, system-ui, sans-serif',
        fontSize: m.fontSize,
        fontWeight: '700',
        fill: ink,
        align: 'center',
      },
    })
    text.anchor.set(0.5)
  }

  const badgePad = badgeColor === undefined ? 0 : m.badgeW
  const textW = text?.width ?? 0
  let inner = textW
  if (icon) {
    const iconW = (m.chipH - m.iconPad * 2) * icon.aspect
    inner = iconW + (textW > 0 ? m.iconTextGap + textW : 0)
  }
  return {
    text,
    fill,
    ink,
    icon,
    badgeColor,
    width: Math.max(m.chipMinWidth, inner + m.chipPadX * 2) + badgePad,
    selected,
    queued,
    selectable,
  }
}

/** Draw a chip centered at (cx, cy) into the shared Graphics; returns its footprint. */
function drawChip(g: Graphics, spec: ChipSpec, cx: number, cy: number): Rectangle {
  const m = tokenMetrics()
  const scale = spec.selected ? SELECTED_SCALE : 1
  const w = spec.width * scale
  const h = m.chipH * scale
  const r = m.chipRadius * scale
  const x = cx - w / 2
  const y = cy - h / 2

  g.roundRect(x, y, w, h, r)
  g.fill({ color: spec.fill, alpha: 0.92 })
  g.stroke({
    width:
      (spec.selected ? m.strokeSelectedW : spec.queued ? m.strokeQueuedW : m.strokeDefaultW) *
      scale,
    color: chipStroke(spec.selected, spec.queued, spec.selectable),
    alpha: spec.selectable ? 1 : 0.7,
  })

  if (spec.badgeColor !== undefined) {
    const badgeW = m.badgeW * scale
    g.roundRect(x, y, badgeW + r, h, r)
    g.fill({ color: spec.badgeColor, alpha: 0.95 })
    // Square off the badge's right edge so it reads as a left-side tab.
    g.rect(x + badgeW, y, m.badgeJoin * scale, h)
    g.fill({ color: spec.fill, alpha: 0.92 })
  }

  const badgeOffset = spec.badgeColor === undefined ? 0 : m.badgeW * scale
  if (spec.icon) {
    const iconH = (m.chipH - m.iconPad * 2) * scale
    const iconW = iconH * spec.icon.aspect
    const iconX = x + m.chipPadX * scale + badgeOffset
    const iconY = y + m.iconPad * scale
    const placed = new GraphicsPath([], true)
    placed.addPath(spec.icon.path, new Matrix(iconH, 0, 0, iconH, iconX, iconY))
    g.path(placed)
    g.fill({ color: spec.ink })
    if (spec.text) {
      spec.text.scale.set(scale)
      spec.text.position.set(iconX + iconW + m.iconTextGap * scale + spec.text.width / 2, cy)
    }
  } else if (spec.text) {
    spec.text.position.set(cx + badgeOffset / 2, cy)
    spec.text.scale.set(scale)
  }
  return new Rectangle(x, y, w, h)
}

export type HoveredStack = {
  territoryId: TerritoryId
  layer: BoardLayer
  stackIndex: number
}

export type TokenLayerHandlers = {
  onSelectStack: (
    territoryId: TerritoryId,
    layer: BoardLayer,
    stackIndex: number,
  ) => void
  onQueueMoveTo: (territoryId: TerritoryId) => void
  onHover: (id: TerritoryId | null) => void
  onHoverStack: (stack: HoveredStack | null) => void
}

/**
 * Pixi layer for on-map unit stack tokens at geometry label centroids.
 * Overlay layers (beaches / airspace / submerged) get a colored side badge.
 * Only current-power default-layer chips are interactive during move phases;
 * others use a muted border and pass hits through to territory inspect /
 * destination queue.
 */
export function buildTokenLayer(): TokenLayer {
  const container = new Container()
  container.eventMode = 'passive'
  const shapes = new Graphics()
  shapes.eventMode = 'none'
  const hits = new Container()
  hits.eventMode = 'passive'
  container.addChild(shapes, hits)
  return { container, shapes, texts: [], hits }
}

type LaidOutStack = {
  stack: UnitStackIds
  layer: BoardLayer
  stackIndex: number
}

function stacksForTerritory(state: GameState, id: TerritoryId): LaidOutStack[] {
  const out: LaidOutStack[] = []
  for (const layer of BOARD_LAYERS) {
    const stacks = state.board[layer][String(id)]
    if (!stacks || stacks.length === 0) continue
    stacks.forEach((stack, stackIndex) => {
      out.push({ stack, layer, stackIndex })
    })
  }
  return out
}

function territoryIdsWithStacks(state: GameState): TerritoryId[] {
  const ids = new Set<number>()
  for (const layer of BOARD_LAYERS) {
    for (const [key, stacks] of Object.entries(state.board[layer])) {
      if (!stacks || stacks.length === 0) continue
      const id = Number(key)
      if (Number.isFinite(id)) ids.add(id)
    }
  }
  return [...ids].sort((a, b) => a - b) as TerritoryId[]
}

export function syncTokenLayer(
  layer: TokenLayer,
  state: GameState | null,
  selectedStack: SelectedStack | null,
  draftedByStack: ReadonlyMap<StackDraftKey, number>,
  handlers: TokenLayerHandlers,
): void {
  layer.shapes.clear()
  for (const text of layer.texts) {
    layer.container.removeChild(text)
    text.destroy()
  }
  layer.texts = []
  for (const hit of layer.hits.removeChildren()) {
    hit.destroy()
  }
  if (!state) return

  for (const id of territoryIdsWithStacks(state)) {
    const entries = stacksForTerritory(state, id)
    if (entries.length === 0) continue
    const pos = labelPosition(id)
    if (!pos) continue

    // Keep layer + stackIndex for identity; sort only for layout.
    const ordered = [...entries].sort((a, b) => {
      const layerCmp = BOARD_LAYERS.indexOf(a.layer) - BOARD_LAYERS.indexOf(b.layer)
      if (layerCmp !== 0) return layerCmp
      const unitCmp = stackUnit(a.stack) - stackUnit(b.stack)
      if (unitCmp !== 0) return unitCmp
      return stackPower(a.stack) - stackPower(b.stack)
    })

    const [cx, cy] = pos
    const m = tokenMetrics()
    const cols = ordered.length > 3 ? 2 : 1
    const rows = Math.ceil(ordered.length / cols)
    const totalH = rows * m.chipH + (rows - 1) * m.chipGap
    // Anchor just below the printed label centroid so names stay readable.
    const originY = m.stackOriginY

    let maxColWidth = 0
    const chips: { spec: ChipSpec; entry: LaidOutStack; col: number; row: number }[] = []
    ordered.forEach((entry, layoutIndex) => {
      const { stack, layer: boardLayer, stackIndex } = entry
      const selected =
        selectedStack?.territoryId === id &&
        selectedStack.layer === boardLayer &&
        selectedStack.stackIndex === stackIndex
      const drafted =
        boardLayer === 'default'
          ? (draftedByStack.get(stackDraftKey(id, stackIndex)) ?? 0)
          : 0
      const remaining = Math.max(0, stackCount(stack) - drafted)
      const queued = drafted > 0
      const movable = isMovableStack(state, {
        territoryId: id,
        layer: boardLayer,
        stackIndex,
        selectedCount: 1,
      })
      // Fully queued land units stay visible but are not re-selectable.
      // Transports remain selectable so further load/travel/unload can be queued.
      const selectable = movable && canSelectStackAfterDraft(stack, remaining, drafted)
      const displayCount = selected
        ? selectedStack.selectedCount
        : stackDraftDisplayCount(stack, remaining, drafted)
      const spec = measureChip(stack, boardLayer, selected, queued, selectable, displayCount)
      maxColWidth = Math.max(maxColWidth, spec.width * (selected ? SELECTED_SCALE : 1))
      chips.push({
        spec,
        entry,
        col: layoutIndex % cols,
        row: Math.floor(layoutIndex / cols),
      })
    })

    const colPitch = maxColWidth + m.chipGap
    const totalW = cols * maxColWidth + (cols - 1) * m.chipGap
    for (const { spec, entry, col, row } of chips) {
      const chipX = cx - totalW / 2 + col * colPitch + maxColWidth / 2
      const chipY = cy + originY - totalH / 2 + row * (m.chipH + m.chipGap) + m.chipH / 2
      const footprint = drawChip(layer.shapes, spec, chipX, chipY)
      if (spec.text) {
        layer.container.addChild(spec.text)
        layer.texts.push(spec.text)
      }

      // Unselectable chips pass hits through to territory inspect / destination queue.
      if (!spec.selectable) continue
      const { layer: boardLayer, stackIndex } = entry
      const hit = new Container()
      hit.eventMode = 'static'
      hit.cursor = 'pointer'
      hit.hitArea = footprint
      hit.on('pointertap', (event) => {
        event.stopPropagation()
        handlers.onSelectStack(id, boardLayer, stackIndex)
      })
      hit.on('rightclick', (event) => {
        event.preventDefault()
        event.stopPropagation()
        handlers.onQueueMoveTo(id)
      })
      hit.on('pointerdown', (event: FederatedPointerEvent) => {
        if (event.pointerType === 'mouse') return
        event.stopPropagation()
        beginLongPress(event.global.x, event.global.y, () => handlers.onQueueMoveTo(id))
      })
      hit.on('pointerover', () => {
        handlers.onHover(id)
        handlers.onHoverStack({ territoryId: id, layer: boardLayer, stackIndex })
      })
      hit.on('pointerout', () => {
        handlers.onHover(null)
        handlers.onHoverStack(null)
      })
      layer.hits.addChild(hit)
    }
  }
}
