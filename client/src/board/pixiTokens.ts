import { Container, Graphics, Text, type FederatedPointerEvent } from 'pixi.js'
import type { BoardLayer, GameState, TerritoryId, UnitStackIds } from '../api/types'
import {
  BOARD_LAYERS,
  isMovableStack,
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

const S = BOARD_SPACE_SCALE
const CHIP_H = 11 * S
const CHIP_PAD_X = 3 * S
const CHIP_GAP = 1 * S
const CHIP_RADIUS = 2 * S
const BADGE_W = 3.5 * S
const FONT_SIZE = 8 * S
const CHIP_MIN_WIDTH = 22 * S
const STROKE_SELECTED_W = 2 * S
const STROKE_QUEUED_W = 1.75 * S
const STROKE_DEFAULT_W = 1 * S
const BADGE_JOIN = CHIP_RADIUS + 0.5 * S
const STACK_ORIGIN_Y = CHIP_H / 2 + 2 * S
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
 * Match token label raster density to the board camera zoom.
 * Pixi Text is canvas-baked (not SDF); raising resolution keeps glyphs crisp under world scale.
 */
export function setTokenTextResolution(
  layer: Container,
  zoom: number,
  devicePixelRatio = window.devicePixelRatio || 1,
): void {
  const next = quantizeTextResolution(zoom * devicePixelRatio)
  if (next === tokenTextResolution) return
  tokenTextResolution = next
  for (const group of layer.children) {
    for (const chip of group.children) {
      if (!(chip instanceof Container)) continue
      for (const child of chip.children) {
        if (child instanceof Text) child.resolution = next
      }
    }
  }
}

function stackLabel(stack: UnitStackIds, displayCount: number): string {
  const abbrev = unitAbbrev(stackUnit(stack))
  const damaged = stack.abilities?.sustain_damage === true
  // Bare abbrev means 0 remaining (emptied-by-draft origin chip). Count ≥ 1 always shows ×N.
  const base = displayCount > 0 ? `${abbrev}×${displayCount}` : abbrev
  return damaged ? `${base}*` : base
}

function chipStroke(selected: boolean, queued: boolean, selectable: boolean): number {
  if (selected) return SELECTED_STROKE
  if (queued) return QUEUED_STROKE
  return selectable ? DEFAULT_STROKE : UNSELECTABLE_STROKE
}

function buildChip(
  stack: UnitStackIds,
  boardLayer: BoardLayer,
  selected: boolean,
  queued: boolean,
  selectable: boolean,
  displayCount: number,
): Container {
  const power = stackPower(stack)
  const fill = darkenHex(POWER_COLORS[power] ?? '#888888')
  const ink = contrastInk(fill)
  const label = stackLabel(stack, displayCount)
  const badgeColor = LAYER_BADGE[boardLayer]

  const text = new Text({
    text: label,
    resolution: tokenTextResolution,
    style: {
      fontFamily: 'ui-sans-serif, system-ui, sans-serif',
      fontSize: FONT_SIZE,
      fontWeight: '700',
      fill: ink,
      align: 'center',
    },
  })
  text.anchor.set(0.5)

  const textWidth = Math.max(CHIP_MIN_WIDTH, text.width + CHIP_PAD_X * 2)
  const badgePad = badgeColor === undefined ? 0 : BADGE_W
  const width = textWidth + badgePad
  const bg = new Graphics()
  bg.roundRect(-width / 2, -CHIP_H / 2, width, CHIP_H, CHIP_RADIUS)
  bg.fill({ color: fill, alpha: 0.92 })
  bg.stroke({
    width: selected ? STROKE_SELECTED_W : queued ? STROKE_QUEUED_W : STROKE_DEFAULT_W,
    color: chipStroke(selected, queued, selectable),
    alpha: selectable ? 1 : 0.7,
  })

  if (badgeColor !== undefined) {
    text.x = badgePad / 2
    const badge = new Graphics()
    const x = -width / 2
    const y = -CHIP_H / 2
    badge.roundRect(x, y, BADGE_W + CHIP_RADIUS, CHIP_H, CHIP_RADIUS)
    badge.fill({ color: badgeColor, alpha: 0.95 })
    // Square off the badge's right edge so it reads as a left-side tab.
    badge.rect(x + BADGE_W, y, BADGE_JOIN, CHIP_H)
    badge.fill({ color: fill, alpha: 0.92 })
    const chip = new Container()
    chip.addChild(bg, badge, text)
    if (selected) {
      chip.scale.set(1.08)
    }
    return chip
  }

  const chip = new Container()
  chip.addChild(bg, text)
  if (selected) {
    chip.scale.set(1.08)
  }
  return chip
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
export function buildTokenLayer(): Container {
  const layer = new Container()
  layer.eventMode = 'passive'
  layer.sortableChildren = false
  return layer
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
  layer: Container,
  state: GameState | null,
  selectedStack: SelectedStack | null,
  draftedByStack: ReadonlyMap<StackDraftKey, number>,
  handlers: TokenLayerHandlers,
): void {
  for (const child of layer.removeChildren()) {
    child.destroy({ children: true })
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
    const group = new Container()
    group.x = cx
    group.y = cy
    group.eventMode = 'passive'

    const cols = ordered.length > 3 ? 2 : 1
    const rows = Math.ceil(ordered.length / cols)
    const totalH = rows * CHIP_H + (rows - 1) * CHIP_GAP
    // Anchor just below the printed label centroid so names stay readable.
    const originY = STACK_ORIGIN_Y

    let maxColWidth = 0
    const chips: { chip: Container; col: number; row: number }[] = []
    ordered.forEach(({ stack, layer: boardLayer, stackIndex }, layoutIndex) => {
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
      // Fully queued stacks stay visible (queued stroke) but are not re-selectable.
      const selectable = movable && remaining > 0
      const displayCount = selected ? selectedStack.selectedCount : remaining
      const chip = buildChip(
        stack,
        boardLayer,
        selected,
        queued,
        selectable,
        displayCount,
      )
      if (selectable) {
        chip.eventMode = 'static'
        chip.cursor = 'pointer'
        chip.on('pointertap', (event) => {
          event.stopPropagation()
          handlers.onSelectStack(id, boardLayer, stackIndex)
        })
        chip.on('rightclick', (event) => {
          event.preventDefault()
          event.stopPropagation()
          handlers.onQueueMoveTo(id)
        })
        chip.on('pointerdown', (event: FederatedPointerEvent) => {
          if (event.pointerType === 'mouse') return
          event.stopPropagation()
          beginLongPress(event.global.x, event.global.y, () => handlers.onQueueMoveTo(id))
        })
        chip.on('pointerover', () => {
          handlers.onHover(id)
          handlers.onHoverStack({ territoryId: id, layer: boardLayer, stackIndex })
        })
        chip.on('pointerout', () => {
          handlers.onHover(null)
          handlers.onHoverStack(null)
        })
      } else {
        // Let territory hit-testing handle inspect / destination queue.
        chip.eventMode = 'none'
      }

      const col = layoutIndex % cols
      const row = Math.floor(layoutIndex / cols)
      maxColWidth = Math.max(maxColWidth, chip.width)
      chips.push({ chip, col, row })
      group.addChild(chip)
    })

    const colPitch = maxColWidth + CHIP_GAP
    const totalW = cols * maxColWidth + (cols - 1) * CHIP_GAP
    for (const { chip, col, row } of chips) {
      chip.x = -totalW / 2 + col * colPitch + maxColWidth / 2
      chip.y = originY - totalH / 2 + row * (CHIP_H + CHIP_GAP) + CHIP_H / 2
    }

    layer.addChild(group)
  }
}
