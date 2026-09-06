import { Container, Graphics, Text } from 'pixi.js'
import type { GameState, TerritoryId, UnitStackIds } from '../api/types'
import type { SelectedStack } from '../movement/moveQueue'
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
const SELECTED_STROKE = 0xfff1a8
const QUEUED_STROKE = 0x9fd4ff

function stackLabel(stack: UnitStackIds): string {
  const count = stackCount(stack)
  const abbrev = unitAbbrev(stackUnit(stack))
  return count > 1 ? `${abbrev}×${count}` : abbrev
}

function buildChip(
  stack: UnitStackIds,
  selected: boolean,
  queued: boolean,
): Container {
  const power = stackPower(stack)
  const fill = POWER_COLORS[power] ?? '#888888'
  const ink = contrastInk(fill)
  const label = stackLabel(stack)

  const text = new Text({
    text: label,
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
    color: selected ? SELECTED_STROKE : queued ? QUEUED_STROKE : DEFAULT_STROKE,
    alpha: 1,
  })

  const chip = new Container()
  chip.addChild(bg, text)
  if (selected) {
    chip.scale.set(1.08)
  }
  return chip
}

export type TokenLayerHandlers = {
  onSelectStack: (territoryId: TerritoryId, stackIndex: number) => void
  onQueueMoveTo: (territoryId: TerritoryId) => void
  onHover: (id: TerritoryId | null) => void
}

/**
 * Pixi layer for on-map unit stack tokens at geometry label centroids.
 * Individual chips are clickable; group clicks fall through to territory select.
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
      const chip = buildChip(stack, selected, queued)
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
      chip.on('pointerover', () => handlers.onHover(id))
      chip.on('pointerout', () => handlers.onHover(null))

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
