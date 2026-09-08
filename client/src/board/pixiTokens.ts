import { Container, Graphics, Text } from 'pixi.js'
import type { GameState, TerritoryId, UnitStackIds } from '../api/types'
import { isMovePhase, type SelectedStack } from '../movement/moveQueue'
import {
  POWER_COLORS,
  contrastInk,
  labelPosition,
  stackCount,
  stackPower,
  stackUnit,
  unitAbbrev,
} from './catalog'

const CHIP_H = 11
const CHIP_PAD_X = 3
const CHIP_GAP = 1
const CHIP_RADIUS = 2
const FONT_SIZE = 8
const DEFAULT_STROKE = 0x2a3324
const UNSELECTABLE_STROKE = 0x9aa194
const SELECTED_STROKE = 0xfff1a8
const QUEUED_STROKE = 0x9fd4ff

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
  return displayCount > 1 ? `${abbrev}×${displayCount}` : abbrev
}

function chipStroke(selected: boolean, queued: boolean, selectable: boolean): number {
  if (selected) return SELECTED_STROKE
  if (queued) return QUEUED_STROKE
  return selectable ? DEFAULT_STROKE : UNSELECTABLE_STROKE
}

function buildChip(
  stack: UnitStackIds,
  selected: boolean,
  queued: boolean,
  selectable: boolean,
  displayCount: number,
): Container {
  const power = stackPower(stack)
  const fill = POWER_COLORS[power] ?? '#888888'
  const ink = contrastInk(fill)
  const label = stackLabel(stack, displayCount)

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

  const width = Math.max(22, text.width + CHIP_PAD_X * 2)
  const bg = new Graphics()
  bg.roundRect(-width / 2, -CHIP_H / 2, width, CHIP_H, CHIP_RADIUS)
  bg.fill({ color: fill, alpha: 0.92 })
  bg.stroke({
    width: selected ? 2 : queued ? 1.75 : 1,
    color: chipStroke(selected, queued, selectable),
    alpha: selectable ? 1 : 0.7,
  })

  const chip = new Container()
  chip.addChild(bg, text)
  if (selected) {
    chip.scale.set(1.08)
  }
  return chip
}

export type HoveredStack = {
  territoryId: TerritoryId
  stackIndex: number
}

export type TokenLayerHandlers = {
  onSelectStack: (territoryId: TerritoryId, stackIndex: number) => void
  onQueueMoveTo: (territoryId: TerritoryId) => void
  onHover: (id: TerritoryId | null) => void
  onHoverStack: (stack: HoveredStack | null) => void
}

/**
 * Pixi layer for on-map unit stack tokens at geometry label centroids.
 * Only current-power chips are interactive during combat/noncombat move;
 * others use a muted border and pass hits through to territory inspect /
 * destination queue.
 */
export function buildTokenLayer(): Container {
  const layer = new Container()
  layer.eventMode = 'passive'
  layer.sortableChildren = false
  return layer
}

export function syncTokenLayer(
  layer: Container,
  state: GameState | null,
  selectedStack: SelectedStack | null,
  queuedKeys: ReadonlySet<string>,
  handlers: TokenLayerHandlers,
): void {
  for (const child of layer.removeChildren()) {
    child.destroy({ children: true })
  }
  if (!state) return

  const currentPower = state.current_power
  const unitsSelectable = isMovePhase(state.phase)
  for (const [key, stacks] of Object.entries(state.stacks)) {
    if (!stacks || stacks.length === 0) continue
    const id = Number(key) as TerritoryId
    if (!Number.isFinite(id)) continue
    const pos = labelPosition(id)
    if (!pos) continue

    // Keep original stackIndex for move queue identity; sort only for layout.
    const ordered = stacks
      .map((stack, stackIndex) => ({ stack, stackIndex }))
      .sort((a, b) => {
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
    const originY = CHIP_H / 2 + 2

    let maxColWidth = 0
    const chips: { chip: Container; col: number; row: number }[] = []
    ordered.forEach(({ stack, stackIndex }, layoutIndex) => {
      const selected =
        selectedStack?.territoryId === id &&
        selectedStack.stackIndex === stackIndex
      const queued = queuedKeys.has(`${id}:${stackIndex}`)
      const selectable =
        unitsSelectable && stackPower(stack) === currentPower
      const displayCount = selected
        ? selectedStack.selectedCount
        : stackCount(stack)
      const chip = buildChip(stack, selected, queued, selectable, displayCount)
      if (selectable) {
        chip.eventMode = 'static'
        chip.cursor = 'pointer'
        chip.on('pointertap', (event) => {
          event.stopPropagation()
          handlers.onSelectStack(id, stackIndex)
        })
        chip.on('rightclick', (event) => {
          event.preventDefault()
          event.stopPropagation()
          handlers.onQueueMoveTo(id)
        })
        chip.on('pointerover', () => {
          handlers.onHover(id)
          handlers.onHoverStack({ territoryId: id, stackIndex })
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
