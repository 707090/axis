import { Container, Graphics, GraphicsPath, Matrix, Rectangle, Text, type FederatedPointerEvent } from 'pixi.js'
import type {
  BoardLayer,
  GameState,
  MobilizationAction,
  StructureId,
  TerritoryId,
  UnitStackIds,
} from '../api/types'
import {
  BOARD_LAYERS,
  canSelectStackAfterDraft,
  stackDraftDisplayCount,
  stackDraftKey,
  type SelectedStack,
  type StackDraftKey,
} from '../movement/moveQueue'
import {
  contrastInk,
  type GameConfig,
} from './gameConfig'
import type { EngineQueries } from '../engine'
import type { Geometry, UnitSilhouette } from './geometry'
import { beginLongPress, touchTapQueuesMove } from './touchGestures'
import {
  groupStackChips,
  type ExpandedStackGroupId,
  type StackChipGroup,
  type StackChipMember,
} from './stackChipGroups'

export type { ExpandedStackGroupId }

/** Sizes are in 0–100 board space (height is always 100). */
const CHIP_H = 2.27
const CHIP_PAD_X = 0.41
const CHIP_GAP = 0.16
const CHIP_RADIUS = 0.32
const BADGE_W = 0.57
const FONT_SIZE = 1.3
/**
 * Canvas `measureFont` quantizes ascent/descent at sub‑10px sizes (board space is
 * 0–100), so a raw `fontSize: FONT_SIZE` texture can exceed CHIP_H on Linux/Firefox.
 * Render at a stable CSS px size and scale into board space instead.
 */
const LABEL_FONT_PX = 26
const LABEL_SCALE = FONT_SIZE / LABEL_FONT_PX
const CHIP_MIN_WIDTH = 2.6
const ICON_PAD = 0.24
const ICON_TEXT_GAP = 0.24
const STROKE_SELECTED_W = 0.32
const STROKE_QUEUED_W = 0.28
const STROKE_DEFAULT_W = 0.16
const BADGE_JOIN = CHIP_RADIUS + 0.08
const STACK_ORIGIN_Y = CHIP_H / 2 + 0.32
const SELECTED_SCALE = 1.08
const DEFAULT_STROKE = 0x2a3324
const UNSELECTABLE_STROKE = 0x9aa194
const SELECTED_STROKE = 0xfff1a8
const QUEUED_STROKE = 0x9fd4ff
/** Expand panel (Pixi) behind member chips of a stack group. */
const PANEL_PAD = 0.4
const PANEL_GAP = 0.22
const PANEL_RADIUS = 0.4
const PANEL_FILL = 0xffffff
const PANEL_STROKE = 0xc5ccb8
const PANEL_STROKE_W = 0.14
const PANEL_OFFSET_Y = 0.35

/** Side badges for overlay board layers (default has none). */
const LAYER_BADGE: Partial<Record<BoardLayer, number>> = {
  retreated: 0x3b82f6,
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
  geometry: Geometry
  gameConfig: GameConfig
  queries: EngineQueries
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

function stackLabel(
  gameConfig: GameConfig,
  stack: UnitStackIds,
  displayCount: number,
  hasIcon: boolean,
): string {
  const damaged = stack.abilities?.sustain_damage === true
  if (hasIcon) {
    if (displayCount > 0) return damaged ? `${displayCount}*` : String(displayCount)
    return damaged ? '*' : ''
  }
  const abbrev = gameConfig.unitAbbrev(stack.unit)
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

function makeChipLabel(label: string, ink: number): Text {
  const text = new Text({
    text: label,
    resolution: tokenTextResolution,
    style: {
      fontFamily: 'ui-sans-serif, system-ui, sans-serif',
      fontSize: LABEL_FONT_PX,
      lineHeight: LABEL_FONT_PX,
      fontWeight: '700',
      fill: ink,
      align: 'center',
    },
  })
  text.anchor.set(0.5)
  text.scale.set(LABEL_SCALE)
  return text
}

function finishChipSpec(
  fill: string,
  ink: number,
  icon: UnitSilhouette | undefined,
  label: string,
  badgeColor: number | undefined,
  selected: boolean,
  queued: boolean,
  selectable: boolean,
): ChipSpec {
  const text = label ? makeChipLabel(label, ink) : null
  const badgePad = badgeColor === undefined ? 0 : BADGE_W
  const textW = text?.width ?? 0
  let inner = textW
  if (icon) {
    const iconW = (CHIP_H - ICON_PAD * 2) * icon.aspect
    inner = iconW + (textW > 0 ? ICON_TEXT_GAP + textW : 0)
  }
  return {
    text,
    fill,
    ink,
    icon,
    badgeColor,
    width: Math.max(CHIP_MIN_WIDTH, inner + CHIP_PAD_X * 2) + badgePad,
    selected,
    queued,
    selectable,
  }
}

function measureStackChip(
  gameConfig: GameConfig,
  stack: UnitStackIds,
  boardLayer: BoardLayer,
  selected: boolean,
  queued: boolean,
  selectable: boolean,
  displayCount: number,
): ChipSpec {
  const geometry = gameConfig.geometry
  const power = stack.power
  const fill = geometry.powerColor(power, 'chip_fill')
  const ink = contrastInk(fill)
  const icon = geometry.unitSilhouette(stack.unit)
  return finishChipSpec(
    fill,
    ink,
    icon,
    stackLabel(gameConfig, stack, displayCount, icon !== undefined),
    LAYER_BADGE[boardLayer],
    selected,
    queued,
    selectable,
  )
}

/** IC (and other structures): power-colored body + factory icon; damage count when > 0. */
function measureStructureChip(
  gameConfig: GameConfig,
  power: number,
  structureId: StructureId,
  damage: number,
): ChipSpec {
  const geometry = gameConfig.geometry
  const fill = geometry.powerColor(power, 'chip_fill')
  const ink = contrastInk(fill)
  const icon = geometry.structureSilhouette(structureId)
  const abbrev = gameConfig.structureAbbrev(structureId)
  const label = icon
    ? damage > 0
      ? String(damage)
      : ''
    : damage > 0
      ? `${abbrev}×${damage}`
      : abbrev
  return finishChipSpec(fill, ink, icon, label, undefined, false, false, false)
}

/** Draw a chip centered at (cx, cy) into the shared Graphics; returns its footprint. */
function drawChip(g: Graphics, spec: ChipSpec, cx: number, cy: number): Rectangle {
  const scale = spec.selected ? SELECTED_SCALE : 1
  const w = spec.width * scale
  const h = CHIP_H * scale
  const r = CHIP_RADIUS * scale
  const x = cx - w / 2
  const y = cy - h / 2

  g.roundRect(x, y, w, h, r)
  g.fill({ color: spec.fill, alpha: 0.92 })
  g.stroke({
    width:
      (spec.selected ? STROKE_SELECTED_W : spec.queued ? STROKE_QUEUED_W : STROKE_DEFAULT_W) *
      scale,
    color: chipStroke(spec.selected, spec.queued, spec.selectable),
    alpha: spec.selectable ? 1 : 0.7,
  })

  if (spec.badgeColor !== undefined) {
    const badgeW = BADGE_W * scale
    g.roundRect(x, y, badgeW + r, h, r)
    g.fill({ color: spec.badgeColor, alpha: 0.95 })
    // Square off the badge's right edge so it reads as a left-side tab.
    g.rect(x + badgeW, y, BADGE_JOIN * scale, h)
    g.fill({ color: spec.fill, alpha: 0.92 })
  }

  const badgeOffset = spec.badgeColor === undefined ? 0 : BADGE_W * scale
  if (spec.icon) {
    const iconH = (CHIP_H - ICON_PAD * 2) * scale
    const iconW = iconH * spec.icon.aspect
    const iconX = x + CHIP_PAD_X * scale + badgeOffset
    const iconY = y + ICON_PAD * scale
    const placed = new GraphicsPath([], true)
    placed.addPath(spec.icon.path, new Matrix(iconH, 0, 0, iconH, iconX, iconY))
    g.path(placed)
    g.fill({ color: spec.ink })
    if (spec.text) {
      spec.text.scale.set(LABEL_SCALE * scale)
      spec.text.position.set(iconX + iconW + ICON_TEXT_GAP * scale + spec.text.width / 2, cy)
    }
  } else if (spec.text) {
    spec.text.scale.set(LABEL_SCALE * scale)
    spec.text.position.set(cx + badgeOffset / 2, cy)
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
  /** Collapsed multi-stack chip — toggle the Pixi expand panel of member chips. */
  onToggleStackGroup: (group: ExpandedStackGroupId) => void
  /** Ctrl/Cmd+click on a stack chip — territory info, not stack select. */
  onInspectTerritory: (territoryId: TerritoryId) => void
  onQueueMoveTo: (territoryId: TerritoryId) => boolean
  onHover: (id: TerritoryId | null) => void
  onHoverStack: (stack: HoveredStack | null) => void
}

/**
 * Pixi layer for on-map unit stack tokens at geometry label centroids.
 * Overlay layers (beaches / airspace / retreated) get a colored side badge.
 * Only current-power default-layer chips are interactive during move phases;
 * others use a muted border and pass hits through to territory inspect /
 * destination queue.
 */
export function buildTokenLayer(gameConfig: GameConfig, queries: EngineQueries): TokenLayer {
  const geometry = gameConfig.geometry
  const container = new Container()
  container.eventMode = 'passive'
  const shapes = new Graphics()
  shapes.eventMode = 'none'
  const hits = new Container()
  hits.eventMode = 'passive'
  container.addChild(shapes, hits)
  return { container, shapes, texts: [], hits, geometry, gameConfig, queries }
}

type LaidOutStackGroup = {
  kind: 'stackGroup'
  group: StackChipGroup
}

type LaidOutStructure = {
  kind: 'structure'
  structureId: StructureId
  damage: number
  power: number
}

type LaidOutChip = LaidOutStackGroup | LaidOutStructure

function stackGroupsForTerritory(state: GameState, id: TerritoryId): StackChipGroup[] {
  const members: StackChipMember[] = []
  for (const layer of BOARD_LAYERS) {
    const stacks = state.board[layer][String(id)]
    if (!stacks || stacks.length === 0) continue
    stacks.forEach((stack, stackIndex) => {
      members.push({ layer, stackIndex, stack })
    })
  }
  return groupStackChips(members)
}

function memberSelected(
  selectedStack: SelectedStack | null,
  territoryId: TerritoryId,
  member: StackChipMember,
): boolean {
  return (
    selectedStack?.territoryId === territoryId &&
    selectedStack.layer === member.layer &&
    selectedStack.stackIndex === member.stackIndex
  )
}

function measureGroupChip(
  gameConfig: GameConfig,
  territoryId: TerritoryId,
  group: StackChipGroup,
  selectedStack: SelectedStack | null,
  draftedByStack: ReadonlyMap<StackDraftKey, number>,
  movableStackKeys: ReadonlySet<StackDraftKey>,
): ChipSpec {
  let displayCount = 0
  let selected = false
  let queued = false
  let selectable = false
  let selectedMember: StackChipMember | null = null
  for (const member of group.members) {
    const { stack, stackIndex, layer: boardLayer } = member
    const isSelected = memberSelected(selectedStack, territoryId, member)
    if (isSelected) {
      selected = true
      selectedMember = member
    }
    const drafted =
      boardLayer === 'default'
        ? (draftedByStack.get(stackDraftKey(territoryId, stackIndex)) ?? 0)
        : 0
    const remaining = Math.max(0, stack.count - drafted)
    if (drafted > 0) queued = true
    const movable =
      boardLayer === 'default' && movableStackKeys.has(stackDraftKey(territoryId, stackIndex))
    if (movable && canSelectStackAfterDraft(stack, remaining, drafted)) {
      selectable = true
    }
    // Collapsed multi-stack chips keep the group total; peel count is dock-only.
    displayCount += stackDraftDisplayCount(stack, remaining, drafted)
  }
  if (group.members.length === 1 && selectedMember && selectedStack) {
    displayCount = selectedStack.selectedCount
  }
  const head = group.members[0]!
  switch (group.face.kind) {
    case 'unit':
      // Head stack matches the unit face under the fuel policy.
      return measureStackChip(
        gameConfig,
        head.stack,
        head.layer,
        selected,
        queued,
        selectable,
        displayCount,
      )
  }
}

function measureMemberChip(
  gameConfig: GameConfig,
  territoryId: TerritoryId,
  member: StackChipMember,
  selectedStack: SelectedStack | null,
  draftedByStack: ReadonlyMap<StackDraftKey, number>,
  movableStackKeys: ReadonlySet<StackDraftKey>,
): ChipSpec {
  const { stack, stackIndex, layer: boardLayer } = member
  const selected = memberSelected(selectedStack, territoryId, member)
  const drafted =
    boardLayer === 'default'
      ? (draftedByStack.get(stackDraftKey(territoryId, stackIndex)) ?? 0)
      : 0
  const remaining = Math.max(0, stack.count - drafted)
  const queued = drafted > 0
  const movable =
    boardLayer === 'default' && movableStackKeys.has(stackDraftKey(territoryId, stackIndex))
  const selectable = movable && canSelectStackAfterDraft(stack, remaining, drafted)
  const displayCount = selected
    ? selectedStack!.selectedCount
    : stackDraftDisplayCount(stack, remaining, drafted)
  return measureStackChip(
    gameConfig,
    stack,
    boardLayer,
    selected,
    queued,
    selectable,
    displayCount,
  )
}

/**
 * Pixi expand panel: rounded frame + the same chip graphics used on the map.
 */
function drawStackGroupExpandPanel(
  layer: TokenLayer,
  territoryId: TerritoryId,
  group: StackChipGroup,
  anchorX: number,
  anchorY: number,
  selectedStack: SelectedStack | null,
  draftedByStack: ReadonlyMap<StackDraftKey, number>,
  movableStackKeys: ReadonlySet<StackDraftKey>,
  handlers: TokenLayerHandlers,
): void {
  const rows: { member: StackChipMember; spec: ChipSpec }[] = []
  let innerW = 0
  for (const member of group.members) {
    const spec = measureMemberChip(
      layer.gameConfig,
      territoryId,
      member,
      selectedStack,
      draftedByStack,
      movableStackKeys,
    )
    const chipW = spec.width * (spec.selected ? SELECTED_SCALE : 1)
    innerW = Math.max(innerW, chipW)
    rows.push({ member, spec })
  }

  const innerH = rows.length * CHIP_H + Math.max(0, rows.length - 1) * PANEL_GAP
  const panelW = innerW + PANEL_PAD * 2
  const panelH = innerH + PANEL_PAD * 2
  const panelX = anchorX - panelW / 2
  const panelY = anchorY + CHIP_H / 2 + PANEL_OFFSET_Y

  layer.shapes.roundRect(panelX, panelY, panelW, panelH, PANEL_RADIUS)
  layer.shapes.fill({ color: PANEL_FILL, alpha: 0.96 })
  layer.shapes.stroke({ width: PANEL_STROKE_W, color: PANEL_STROKE, alpha: 1 })

  // Absorb clicks on the frame so they do not select the territory underneath.
  const frameHit = new Container()
  frameHit.eventMode = 'static'
  frameHit.cursor = 'default'
  frameHit.hitArea = new Rectangle(panelX, panelY, panelW, panelH)
  frameHit.on('pointertap', (event) => {
    event.stopPropagation()
  })
  frameHit.on('rightclick', (event) => {
    event.preventDefault()
    event.stopPropagation()
  })
  layer.hits.addChild(frameHit)

  rows.forEach((row, index) => {
    const chipW = row.spec.width * (row.spec.selected ? SELECTED_SCALE : 1)
    const chipCx = panelX + PANEL_PAD + chipW / 2
    const chipCy = panelY + PANEL_PAD + index * (CHIP_H + PANEL_GAP) + CHIP_H / 2
    const footprint = drawChip(layer.shapes, row.spec, chipCx, chipCy)
    if (row.spec.text) {
      layer.container.addChild(row.spec.text)
      layer.texts.push(row.spec.text)
    }

    if (!row.spec.selectable) return
    const { layer: boardLayer, stackIndex } = row.member
    const hit = new Container()
    hit.eventMode = 'static'
    hit.cursor = 'pointer'
    hit.hitArea = footprint
    hit.on('pointertap', (event) => {
      if (event.button === 2) return
      event.stopPropagation()
      if (event.ctrlKey || event.metaKey) {
        handlers.onInspectTerritory(territoryId)
        return
      }
      handlers.onSelectStack(territoryId, boardLayer, stackIndex)
    })
    hit.on('rightclick', (event) => {
      event.preventDefault()
      event.stopPropagation()
      handlers.onQueueMoveTo(territoryId)
    })
    hit.on('pointerdown', (event: FederatedPointerEvent) => {
      if (event.pointerType === 'mouse') return
      event.stopPropagation()
      beginLongPress(event.clientX, event.clientY, () => handlers.onQueueMoveTo(territoryId))
    })
    hit.on('pointerover', () => {
      handlers.onHover(territoryId)
      handlers.onHoverStack({ territoryId, layer: boardLayer, stackIndex })
    })
    hit.on('pointerout', () => {
      handlers.onHover(null)
      handlers.onHoverStack(null)
    })
    layer.hits.addChild(hit)
  })
}

function structureForTerritory(state: GameState, id: TerritoryId): LaidOutStructure | null {
  const placement = state.structures[String(id)]
  if (!placement) return null
  const owner = state.control[String(id)] ?? state.control[id]
  return {
    kind: 'structure',
    structureId: placement.structure,
    damage: placement.damage,
    power: owner as number,
  }
}

function territoryIdsWithTokens(state: GameState): TerritoryId[] {
  const ids = new Set<number>()
  for (const layer of BOARD_LAYERS) {
    for (const [key, stacks] of Object.entries(state.board[layer])) {
      if (!stacks || stacks.length === 0) continue
      const id = Number(key)
      if (Number.isFinite(id)) ids.add(id)
    }
  }
  for (const key of Object.keys(state.structures)) {
    const id = Number(key)
    if (Number.isFinite(id)) ids.add(id)
  }
  return [...ids].sort((a, b) => a - b) as TerritoryId[]
}

export function syncTokenLayer(
  layer: TokenLayer,
  state: GameState | null,
  selectedStack: SelectedStack | null,
  draftedByStack: ReadonlyMap<StackDraftKey, number>,
  movableStackKeys: ReadonlySet<StackDraftKey>,
  handlers: TokenLayerHandlers,
  mobilizationDraft?: MobilizationAction | null,
  expandedStackGroup?: ExpandedStackGroupId | null,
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

  let expandPanel: {
    territoryId: TerritoryId
    group: StackChipGroup
    anchorX: number
    anchorY: number
  } | null = null

  for (const id of territoryIdsWithTokens(state)) {
    const structure = structureForTerritory(state, id)
    const stackGroups = stackGroupsForTerritory(state, id)
    if (!structure && stackGroups.length === 0) continue
    const pos = layer.geometry.labelPosition(id)
    if (!pos) continue

    // Structures sort above unit stacks; groups keep layer → face order.
    const ordered: LaidOutChip[] = [
      ...(structure ? [structure] : []),
      ...[...stackGroups]
        .sort((a, b) => {
          const layerA = a.members[0]?.layer
          const layerB = b.members[0]?.layer
          const layerCmp =
            (layerA ? BOARD_LAYERS.indexOf(layerA) : 0) -
            (layerB ? BOARD_LAYERS.indexOf(layerB) : 0)
          if (layerCmp !== 0) return layerCmp
          if (a.face.kind === 'unit' && b.face.kind === 'unit') {
            const unitCmp = a.face.unit - b.face.unit
            if (unitCmp !== 0) return unitCmp
            return a.face.power - b.face.power
          }
          return a.key.localeCompare(b.key)
        })
        .map((group) => ({ kind: 'stackGroup' as const, group })),
    ]

    const [cx, cy] = pos
    const cols = ordered.length > 3 ? 2 : 1
    const rows = Math.ceil(ordered.length / cols)
    const totalH = rows * CHIP_H + (rows - 1) * CHIP_GAP
    // Anchor just below the printed label centroid so names stay readable.
    const originY = STACK_ORIGIN_Y

    let maxColWidth = 0
    const chips: { spec: ChipSpec; entry: LaidOutChip; col: number; row: number }[] = []
    ordered.forEach((entry, layoutIndex) => {
      let spec: ChipSpec
      if (entry.kind === 'structure') {
        spec = measureStructureChip(
          layer.gameConfig,
          entry.power,
          entry.structureId,
          entry.damage,
        )
      } else {
        spec = measureGroupChip(
          layer.gameConfig,
          id,
          entry.group,
          selectedStack,
          draftedByStack,
          movableStackKeys,
        )
      }
      maxColWidth = Math.max(maxColWidth, spec.width * (spec.selected ? SELECTED_SCALE : 1))
      chips.push({
        spec,
        entry,
        col: layoutIndex % cols,
        row: Math.floor(layoutIndex / cols),
      })
    })

    const colPitch = maxColWidth + CHIP_GAP
    const totalW = cols * maxColWidth + (cols - 1) * CHIP_GAP
    for (const { spec, entry, col, row } of chips) {
      const chipX = cx - totalW / 2 + col * colPitch + maxColWidth / 2
      const chipY = cy + originY - totalH / 2 + row * (CHIP_H + CHIP_GAP) + CHIP_H / 2
      const footprint = drawChip(layer.shapes, spec, chipX, chipY)
      if (spec.text) {
        layer.container.addChild(spec.text)
        layer.texts.push(spec.text)
      }

      if (entry.kind !== 'stackGroup') continue
      const { group } = entry
      if (
        expandedStackGroup &&
        expandedStackGroup.territoryId === id &&
        expandedStackGroup.groupKey === group.key &&
        group.members.length > 1
      ) {
        expandPanel = { territoryId: id, group, anchorX: chipX, anchorY: chipY }
      }

      // Unselectable chips (structures, enemy, emptied drafts) pass hits through.
      if (!spec.selectable) continue
      const members = group.members
      const hit = new Container()
      hit.eventMode = 'static'
      hit.cursor = 'pointer'
      hit.hitArea = footprint
      hit.on('pointertap', (event) => {
        // Pixi emits pointertap after rightclick; ignore so RMB queue is not
        // followed by a stack select/toggle.
        if (event.button === 2) return
        event.stopPropagation()
        if (event.ctrlKey || event.metaKey) {
          handlers.onInspectTerritory(id)
          return
        }
        const sameChip = members.some((member) => memberSelected(selectedStack, id, member))
        if (
          touchTapQueuesMove(event.pointerType, selectedStack !== null) &&
          !sameChip &&
          handlers.onQueueMoveTo(id)
        ) {
          return
        }
        if (members.length === 1) {
          const only = members[0]!
          handlers.onSelectStack(id, only.layer, only.stackIndex)
          return
        }
        handlers.onToggleStackGroup({ territoryId: id, groupKey: group.key })
      })
      hit.on('rightclick', (event) => {
        event.preventDefault()
        event.stopPropagation()
        handlers.onQueueMoveTo(id)
      })
      hit.on('pointerdown', (event: FederatedPointerEvent) => {
        if (event.pointerType === 'mouse') return
        event.stopPropagation()
        beginLongPress(event.clientX, event.clientY, () => handlers.onQueueMoveTo(id))
      })
      hit.on('pointerover', () => {
        handlers.onHover(id)
        // Wheel peel needs the selected member's index when the group contains it.
        const selectedMember = members.find((member) =>
          memberSelected(selectedStack, id, member),
        )
        if (selectedMember) {
          handlers.onHoverStack({
            territoryId: id,
            layer: selectedMember.layer,
            stackIndex: selectedMember.stackIndex,
          })
        } else if (members.length === 1) {
          handlers.onHoverStack({
            territoryId: id,
            layer: members[0]!.layer,
            stackIndex: members[0]!.stackIndex,
          })
        } else {
          handlers.onHoverStack(null)
        }
      })
      hit.on('pointerout', () => {
        handlers.onHover(null)
        handlers.onHoverStack(null)
      })
      layer.hits.addChild(hit)
    }
  }

  if (expandPanel) {
    drawStackGroupExpandPanel(
      layer,
      expandPanel.territoryId,
      expandPanel.group,
      expandPanel.anchorX,
      expandPanel.anchorY,
      selectedStack,
      draftedByStack,
      movableStackKeys,
      handlers,
    )
  }

  if (mobilizationDraft) {
    const byDest = new Map<number, Map<number, number>>()
    for (const destMap of Object.values(mobilizationDraft.placements)) {
      for (const [destKey, stacks] of Object.entries(destMap)) {
        const destId = Number(destKey)
        if (!Number.isFinite(destId)) continue
        let unitCounts = byDest.get(destId)
        if (!unitCounts) {
          unitCounts = new Map()
          byDest.set(destId, unitCounts)
        }
        for (const stack of stacks) {
          unitCounts.set(stack.unit, (unitCounts.get(stack.unit) ?? 0) + stack.count)
        }
      }
    }
    for (const [id, unitCounts] of byDest) {
      if (unitCounts.size === 0) continue
      const pos = layer.geometry.labelPosition(id as TerritoryId)
      if (!pos) continue
      const [cx, cy] = pos
      const label = [...unitCounts.entries()]
        .sort((a, b) => a[0] - b[0])
        .map(([unit, count]) => `${layer.gameConfig.unitAbbrev(unit)}×${count}`)
        .join(' ')
      const text = new Text({
        text: `▸ ${label}`,
        resolution: tokenTextResolution,
        style: {
          fontFamily: 'system-ui, sans-serif',
          fontSize: FONT_SIZE * 0.95,
          fill: 0x8a4b12,
          fontWeight: '700',
        },
      })
      text.anchor.set(0.5, 1)
      text.position.set(cx, cy - 0.35)
      layer.container.addChild(text)
      layer.texts.push(text)
    }
  }
}
