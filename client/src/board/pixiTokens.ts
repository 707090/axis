import { Container, Graphics, Text } from 'pixi.js'
import type { GameState, TerritoryId, UnitStackIds } from '../api/types'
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
const SELECTED_STROKE = 0x111111
const DEFAULT_STROKE = 0x2a3324

function stackLabel(stack: UnitStackIds): string {
  const count = stackCount(stack)
  const abbrev = unitAbbrev(stackUnit(stack))
  return count > 1 ? `${abbrev}×${count}` : abbrev
}

function buildChip(
  stack: UnitStackIds,
  selected: boolean,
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
    width: selected ? 1.5 : 1,
    color: selected ? SELECTED_STROKE : DEFAULT_STROKE,
    alpha: 1,
  })

  const chip = new Container()
  chip.addChild(bg, text)
  return chip
}

/**
 * Pixi layer for on-map unit stack tokens at geometry label centroids.
 * Tokens sit above territories; clicks select the territory (sidebar stays detail).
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
  selectedId: TerritoryId | null,
  onSelect: (id: TerritoryId) => void,
  onHover: (id: TerritoryId | null) => void,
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

    const sorted = [...stacks].sort((a, b) => {
      const unitCmp = stackUnit(a) - stackUnit(b)
      if (unitCmp !== 0) return unitCmp
      return stackPower(a) - stackPower(b)
    })

    const [cx, cy] = pos
    const selected = selectedId === id
    const group = new Container()
    group.x = cx
    group.y = cy
    group.eventMode = 'static'
    group.cursor = 'pointer'
    group.on('pointertap', () => onSelect(id))
    group.on('pointerover', () => onHover(id))
    group.on('pointerout', () => onHover(null))

    const cols = sorted.length > 3 ? 2 : 1
    const rows = Math.ceil(sorted.length / cols)
    const totalH = rows * CHIP_H + (rows - 1) * CHIP_GAP
    // Anchor just below the printed label centroid so names stay readable.
    const originY = CHIP_H / 2 + 2

    let maxColWidth = 0
    const chips: { chip: Container; col: number; row: number }[] = []
    sorted.forEach((stack, index) => {
      const chip = buildChip(stack, selected)
      const col = index % cols
      const row = Math.floor(index / cols)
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
