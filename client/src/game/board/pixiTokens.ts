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
  // #region agent log
  {
    const w = window as Window & { __axisChipLabelLogs?: number }
    w.__axisChipLabelLogs = (w.__axisChipLabelLogs ?? 0) + 1
    if (w.__axisChipLabelLogs <= 4) {
      const canvas = document.createElement('canvas')
      const ctx = canvas.getContext('2d')
      let metrics: Record<string, number | string | Record<string, number>> | null = null
      if (ctx) {
        // Pixi measureFont uses |ÉqÅ + M actualBoundingBox ascent/descent as texture height.
        const METRICS_STRING = '|\u00C9q\u00C5'
        const BASELINE_SYMBOL = 'M'
        const atStyle = (px: number) => {
          ctx.font = `700 ${px}px ui-sans-serif, system-ui, sans-serif`
          const fontM = ctx.measureText(METRICS_STRING + BASELINE_SYMBOL)
          const ascent = fontM.actualBoundingBoxAscent ?? NaN
          const descent = fontM.actualBoundingBoxDescent ?? NaN
          const dig = ctx.measureText(label)
          const digAscent = dig.actualBoundingBoxAscent ?? NaN
          const digDescent = dig.actualBoundingBoxDescent ?? NaN
          const texH = ascent + descent
          const glyphTop = ascent - digAscent
          const glyphBot = ascent + digDescent
          const visualCenter = (glyphTop + glyphBot) / 2
          const texCenter = texH / 2
          return {
            px,
            ascent,
            descent,
            texH,
            digAscent,
            digDescent,
            glyphTop,
            glyphBot,
            shiftDown: visualCenter - texCenter,
            texHvsChip: texH / CHIP_H,
            overhangEachSide: (texH - CHIP_H) / 2,
          }
        }
        metrics = {
          resolvedFont: ctx.font,
          atFontSize: atStyle(FONT_SIZE),
          atLabelFontPx: atStyle(LABEL_FONT_PX),
          at130: atStyle(130),
        }
      }
      fetch('http://127.0.0.1:7610/ingest/eb0805a2-0e65-4c38-a391-44461ee36c8d', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-Debug-Session-Id': '02571e' },
        body: JSON.stringify({
          sessionId: '02571e',
          runId: 'post-fix',
          hypothesisId: 'A-B',
          location: 'pixiTokens.ts:makeChipLabel',
          message: 'chip label font metrics',
          data: {
            label,
            FONT_SIZE,
            LABEL_FONT_PX,
            LABEL_SCALE,
            CHIP_H,
            textW: text.width,
            textH: text.height,
            textScale: text.scale.y,
            textResolution: text.resolution,
            tokenTextResolution,
            dpr: window.devicePixelRatio || 1,
            ua: navigator.userAgent,
            platform: navigator.platform,
            metrics,
          },
          timestamp: Date.now(),
        }),
      }).catch(() => {})
    }
  }
  // #endregion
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
  // #region agent log
  if (spec.text) {
    const wlog = window as Window & { __axisChipDrawLogs?: number }
    wlog.__axisChipDrawLogs = (wlog.__axisChipDrawLogs ?? 0) + 1
    if (wlog.__axisChipDrawLogs <= 4) {
      const t = spec.text
      const textTop = t.y - t.height * t.anchor.y
      const textBottom = textTop + t.height
      const chipTop = y
      const chipBottom = y + h
      fetch('http://127.0.0.1:7610/ingest/eb0805a2-0e65-4c38-a391-44461ee36c8d', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-Debug-Session-Id': '02571e' },
        body: JSON.stringify({
          sessionId: '02571e',
          runId: 'post-fix',
          hypothesisId: 'C-D-E',
          location: 'pixiTokens.ts:drawChip',
          message: 'chip vs text vertical bounds',
          data: {
            label: t.text,
            cy,
            textY: t.y,
            textH: t.height,
            textScaleY: t.scale.y,
            anchorY: t.anchor.y,
            chipTop,
            chipBottom,
            chipH: h,
            textTop,
            textBottom,
            overhangTop: chipTop - textTop,
            overhangBottom: textBottom - chipBottom,
            textCenterVsChipCenter: t.y - cy,
            dpr: window.devicePixelRatio || 1,
            outerWidth: window.outerWidth,
            innerWidth: window.innerWidth,
            visualViewportScale: window.visualViewport?.scale ?? null,
          },
          timestamp: Date.now(),
        }),
      }).catch(() => {})
    }
  }
  // #endregion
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

type LaidOutStack = {
  kind: 'stack'
  stack: UnitStackIds
  layer: BoardLayer
  stackIndex: number
}

type LaidOutStructure = {
  kind: 'structure'
  structureId: StructureId
  damage: number
  power: number
}

type LaidOutChip = LaidOutStack | LaidOutStructure

function stacksForTerritory(state: GameState, id: TerritoryId): LaidOutStack[] {
  const out: LaidOutStack[] = []
  for (const layer of BOARD_LAYERS) {
    const stacks = state.board[layer][String(id)]
    if (!stacks || stacks.length === 0) continue
    stacks.forEach((stack, stackIndex) => {
      out.push({ kind: 'stack', stack, layer, stackIndex })
    })
  }
  return out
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

  for (const id of territoryIdsWithTokens(state)) {
    const structure = structureForTerritory(state, id)
    const stacks = stacksForTerritory(state, id)
    if (!structure && stacks.length === 0) continue
    const pos = layer.geometry.labelPosition(id)
    if (!pos) continue

    // Structures sort above unit stacks; stacks keep layer → unit → power order.
    const ordered: LaidOutChip[] = [
      ...(structure ? [structure] : []),
      ...[...stacks].sort((a, b) => {
        const layerCmp = BOARD_LAYERS.indexOf(a.layer) - BOARD_LAYERS.indexOf(b.layer)
        if (layerCmp !== 0) return layerCmp
        const unitCmp = a.stack.unit - b.stack.unit
        if (unitCmp !== 0) return unitCmp
        return a.stack.power - b.stack.power
      }),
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
        const { stack, layer: boardLayer, stackIndex } = entry
        const selected =
          selectedStack?.territoryId === id &&
          selectedStack.layer === boardLayer &&
          selectedStack.stackIndex === stackIndex
        const drafted =
          boardLayer === 'default'
            ? (draftedByStack.get(stackDraftKey(id, stackIndex)) ?? 0)
            : 0
        const remaining = Math.max(0, stack.count - drafted)
        const queued = drafted > 0
        const movable =
          boardLayer === 'default' && movableStackKeys.has(stackDraftKey(id, stackIndex))
        // Fully queued land units stay visible but are not re-selectable.
        // Transports remain selectable so further load/travel/unload can be queued.
        const selectable = movable && canSelectStackAfterDraft(stack, remaining, drafted)
        const displayCount = selected
          ? selectedStack.selectedCount
          : stackDraftDisplayCount(stack, remaining, drafted)
        spec = measureStackChip(
          layer.gameConfig,
          stack,
          boardLayer,
          selected,
          queued,
          selectable,
          displayCount,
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

      // Unselectable chips (structures, enemy, emptied drafts) pass hits through.
      if (!spec.selectable || entry.kind !== 'stack') continue
      const { layer: boardLayer, stackIndex } = entry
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
        const sameChip =
          selectedStack?.territoryId === id &&
          selectedStack.layer === boardLayer &&
          selectedStack.stackIndex === stackIndex
        if (
          touchTapQueuesMove(event.pointerType, selectedStack !== null) &&
          !sameChip &&
          handlers.onQueueMoveTo(id)
        ) {
          return
        }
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
        beginLongPress(event.clientX, event.clientY, () => handlers.onQueueMoveTo(id))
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
