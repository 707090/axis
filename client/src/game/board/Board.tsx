import {
  useLayoutEffect,
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from 'react'
import { Application, Container } from 'pixi.js'
import clsx from 'clsx'
import type {
  BoardLayer,
  GameState,
  MobilizationAction,
  TerritoryId,
  UnitMove,
} from '../api/types'
import type { Highlight } from './boardHighlights'
import type { SelectedStack, StackDraftKey } from '../movement/moveQueue'
import {
  canSelectStackAfterDraft,
  stackDraftKey,
  stacksAt,
} from '../movement/moveQueue'
import { NEUTRAL_SEA } from './gameConfig'
import { useGame } from '../GameContext'
import { TerritoryInfoPopover } from './TerritoryInfoPopover'
import {
  StackGroupPopover,
  type ExpandedStackGroup,
} from './StackGroupPopover'
import {
  buildTerritoryLayer,
  syncTerritoryFills,
  type TerritoryLayer,
} from './pixiTerritories'
import {
  buildTokenLayer,
  setTokenTextResolution,
  syncTokenLayer,
  type HoveredStack,
  type StackGroupHit,
  type TokenLayer,
} from './pixiTokens'
import {
  buildMovePathLayer,
  setMovePathTextResolution,
  syncMovePathLayer,
  type MovePathLayer,
} from './pixiMovePaths'
import {
  buildTerritoryLabelLayer,
  setTerritoryLabelView,
  type TerritoryLabelLayer,
} from './pixiTerritoryLabels'
import {
  cancelLongPress,
  clearLongPressFired,
  longPressJustFired,
  touchTapQueuesMove,
  trackLongPressMove,
} from './touchGestures'
import './Board.css'

/**
 * Max zoom as a multiple of the cover-fit floor. Absolute zoom is pixels per
 * board unit, so a fixed cap would collapse after path normalization.
 */
const MAX_ZOOM_FACTOR = 12
const PAN_DRAG_THRESHOLD_PX = 4
const TOUCH_PAN_THRESHOLD_PX = 8

/**
 * Tear down a board Application without clearing Pixi's process-wide pools.
 * `app.destroy(true)` sets `releaseGlobalResources`, which empties the shared
 * TexturePool while React StrictMode may already have another Application's
 * canvas-text textures checked out — later hover renders then crash in
 * `TexturePool.returnTexture` (`_texturePool[key]` undefined).
 */
function destroyBoardApp(app: Application): void {
  app.destroy(
    { removeView: true, releaseGlobalResources: false },
    { children: true },
  )
}

type ViewTransform = {
  zoom: number
  pan: { x: number; y: number }
}

/** Zoom floor: stop zooming out once height or width first fills the viewport (cover). */
function fitZoom(viewportW: number, viewportH: number, boardW: number, boardH: number): number {
  if (viewportW <= 0 || viewportH <= 0) return 1
  return Math.max(viewportW / boardW, viewportH / boardH)
}

function maxZoom(minZoom: number): number {
  return minZoom * MAX_ZOOM_FACTOR
}

function clampPan(
  pan: { x: number; y: number },
  zoom: number,
  viewportW: number,
  viewportH: number,
  boardW: number,
  boardH: number,
): { x: number; y: number } {
  const scaledW = boardW * zoom
  const scaledH = boardH * zoom

  let minX: number
  let maxX: number
  if (scaledW <= viewportW) {
    minX = maxX = (viewportW - scaledW) / 2
  } else {
    minX = viewportW - scaledW
    maxX = 0
  }

  let minY: number
  let maxY: number
  if (scaledH <= viewportH) {
    minY = maxY = (viewportH - scaledH) / 2
  } else {
    minY = viewportH - scaledH
    maxY = 0
  }

  return {
    x: Math.min(maxX, Math.max(minX, pan.x)),
    y: Math.min(maxY, Math.max(minY, pan.y)),
  }
}

function centeredTransform(
  zoom: number,
  viewportW: number,
  viewportH: number,
  boardW: number,
  boardH: number,
): ViewTransform {
  return {
    zoom,
    pan: clampPan(
      {
        x: (viewportW - boardW * zoom) / 2,
        y: (viewportH - boardH * zoom) / 2,
      },
      zoom,
      viewportW,
      viewportH,
      boardW,
      boardH,
    ),
  }
}

type BoardProps = {
  state: GameState | null
  selectedId: TerritoryId | null
  selectedStack: SelectedStack | null
  draftedByStack: ReadonlyMap<StackDraftKey, number>
  /** Precomputed movable default-layer stacks; avoids WASM per chip on every paint. */
  movableStackKeys: ReadonlySet<StackDraftKey>
  draftMoves: readonly UnitMove[]
  /** Overlay paints (combat-move dests, combat family, mobilization dests). */
  territoryHighlights: ReadonlyMap<TerritoryId, Highlight>
  /** Live mobilization draft action; board extracts destination stacks for overlay. */
  mobilizationDraft?: MobilizationAction | null
  onSelectTerritory: (id: TerritoryId | null) => void
  onSelectStack: (stack: SelectedStack | null) => void
  onAdjustSelectedCount: (
    territoryId: TerritoryId,
    layer: BoardLayer,
    stackIndex: number,
    delta: number,
  ) => void
  onQueueMoveTo: (destination: TerritoryId) => boolean
  /** Click a drafted travel trail segment to filter the move list. */
  onSelectMoveEdge?: (from: TerritoryId, to: TerritoryId) => void
}

type BoardRuntime = {
  app: Application
  world: Container | null
  territoryLayer: TerritoryLayer | null
  labelLayer: TerritoryLabelLayer | null
  tokenLayer: TokenLayer | null
  movePathLayer: MovePathLayer | null
  hoveredId: TerritoryId | null
  selectedId: TerritoryId | null
  selectedStack: SelectedStack | null
  draftedByStack: ReadonlyMap<StackDraftKey, number>
  movableStackKeys: ReadonlySet<StackDraftKey>
  draftMoves: readonly UnitMove[]
  territoryHighlights: ReadonlyMap<TerritoryId, Highlight>
  mobilizationDraft: MobilizationAction | null
  state: GameState | null
  ready: boolean
  /** Territory fill/hover only (safe during token pointer events). */
  paintFills: () => void
  /** Full sync: fills + stack tokens + move trails. */
  paint: () => void
  applyView: (transform: ViewTransform) => void
}

export function Board({
  state,
  selectedId,
  selectedStack,
  draftedByStack,
  movableStackKeys,
  draftMoves,
  territoryHighlights,
  mobilizationDraft = null,
  onSelectTerritory,
  onSelectStack,
  onAdjustSelectedCount,
  onQueueMoveTo,
  onSelectMoveEdge,
}: BoardProps) {
  const { config: gameConfig, queries } = useGame()
  const { geometry } = gameConfig
  const viewportRef = useRef<HTMLDivElement>(null)
  const hostRef = useRef<HTMLDivElement>(null)
  const runtimeRef = useRef<BoardRuntime | null>(null)
  const onSelectTerritoryRef = useRef(onSelectTerritory)
  const onSelectStackRef = useRef(onSelectStack)
  const onAdjustSelectedCountRef = useRef(onAdjustSelectedCount)
  const onQueueMoveToRef = useRef(onQueueMoveTo)
  const onSelectMoveEdgeRef = useRef(onSelectMoveEdge)
  const stateRef = useRef(state)
  const selectedRef = useRef(selectedId)
  const selectedStackRef = useRef(selectedStack)
  const draftedByStackRef = useRef(draftedByStack)
  const movableStackKeysRef = useRef(movableStackKeys)
  const draftMovesRef = useRef(draftMoves)
  const territoryHighlightsRef = useRef(territoryHighlights)
  const mobilizationDraftRef = useRef(mobilizationDraft)
  const hoveredStackRef = useRef<HoveredStack | null>(null)
  const suppressHoverStackClearRef = useRef(false)
  onSelectTerritoryRef.current = onSelectTerritory
  onSelectStackRef.current = onSelectStack
  onAdjustSelectedCountRef.current = onAdjustSelectedCount
  onQueueMoveToRef.current = onQueueMoveTo
  onSelectMoveEdgeRef.current = onSelectMoveEdge
  stateRef.current = state
  selectedRef.current = selectedId
  selectedStackRef.current = selectedStack
  draftedByStackRef.current = draftedByStack
  movableStackKeysRef.current = movableStackKeys
  draftMovesRef.current = draftMoves
  territoryHighlightsRef.current = territoryHighlights
  mobilizationDraftRef.current = mobilizationDraft

  const [transform, setTransform] = useState<ViewTransform>({
    zoom: 1,
    pan: { x: 0, y: 0 },
  })
  const [viewportSize, setViewportSize] = useState({ w: 0, h: 0 })
  /** Territory info popover — opened via Ctrl/Cmd+click, not normal selection. */
  const [infoTerritoryId, setInfoTerritoryId] = useState<TerritoryId | null>(null)
  /** Collapsed multi-stack chip member picker (fuel-split aircraft, etc.). */
  const [expandedStackGroup, setExpandedStackGroup] = useState<ExpandedStackGroup | null>(null)
  const [isPanning, setIsPanning] = useState(false)
  const transformRef = useRef<ViewTransform>({ zoom: 1, pan: { x: 0, y: 0 } })
  const setInfoTerritoryIdRef = useRef(setInfoTerritoryId)
  setInfoTerritoryIdRef.current = setInfoTerritoryId
  const setExpandedStackGroupRef = useRef(setExpandedStackGroup)
  setExpandedStackGroupRef.current = setExpandedStackGroup
  const minZoomRef = useRef(1)
  const hasFittedRef = useRef(false)
  const suppressQueueRef = useRef(false)
  const isPanningRef = useRef(false)
  const dragStartRef = useRef<{ x: number; y: number } | null>(null)
  const panStartRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 })
  const panMovedRef = useRef(false)
  const suppressTapRef = useRef(false)
  const touchPointsRef = useRef(new Map<number, { x: number; y: number }>())
  const touchPanRef = useRef<{
    startX: number
    startY: number
    startPan: { x: number; y: number }
    moved: boolean
  } | null>(null)
  const pinchRef = useRef<{
    startDistance: number
    startZoom: number
    startPan: { x: number; y: number }
    startMid: { x: number; y: number }
  } | null>(null)

  /** Toggle or switch the Ctrl/Cmd+click territory info popover. */
  function inspectTerritory(id: TerritoryId) {
    setExpandedStackGroupRef.current(null)
    setInfoTerritoryIdRef.current((prev) => (prev === id ? null : id))
  }

  function closeStackGroupPopover() {
    setExpandedStackGroupRef.current(null)
  }

  function toggleStackGroup(group: StackGroupHit) {
    setInfoTerritoryIdRef.current(null)
    onSelectTerritoryRef.current(group.territoryId)
    setExpandedStackGroupRef.current((prev) => {
      if (
        prev &&
        prev.territoryId === group.territoryId &&
        prev.groupKey === group.groupKey
      ) {
        return null
      }
      return {
        territoryId: group.territoryId,
        groupKey: group.groupKey,
        layer: group.layer,
        boardX: group.boardX,
        boardY: group.boardY,
        members: group.members,
      }
    })
  }

  /** Select a board stack (singleton chip or popover member). */
  function selectBoardStack(
    territoryId: TerritoryId,
    layer: BoardLayer,
    stackIndex: number,
  ) {
    onSelectTerritoryRef.current(territoryId)
    const stacks = stateRef.current
      ? stacksAt(stateRef.current, territoryId, layer)
      : undefined
    const stack = stacks?.[stackIndex]
    const full = stack ? stack.count : 1
    const drafted =
      layer === 'default'
        ? (draftedByStackRef.current.get(stackDraftKey(territoryId, stackIndex)) ?? 0)
        : 0
    const remaining = Math.max(0, full - drafted)
    if (remaining < 1) {
      if (!stack || !canSelectStackAfterDraft(stack, remaining, drafted)) return
      onSelectStackRef.current({
        territoryId,
        layer,
        stackIndex,
        selectedCount: drafted,
      })
      return
    }
    onSelectStackRef.current({
      territoryId,
      layer,
      stackIndex,
      selectedCount: remaining,
    })
  }

  /** A pan, pinch, or long-press swallows the tap Pixi emits on release. */
  function tapSuppressed(): boolean {
    return suppressTapRef.current || longPressJustFired()
  }

  function commitTransform(next: ViewTransform) {
    transformRef.current = next
    setTransform(next)
    runtimeRef.current?.applyView(next)
  }

  // Fit board to viewport; re-clamp when the available space changes.
  useLayoutEffect(() => {
    const viewport = viewportRef.current
    if (!viewport) return

    function applyViewportSize() {
      const vw = viewport!.clientWidth
      const vh = viewport!.clientHeight
      if (vw <= 0 || vh <= 0) return

      const nextMin = fitZoom(vw, vh, geometry.width, geometry.height)
      const prevMin = minZoomRef.current
      minZoomRef.current = nextMin

      const prev = transformRef.current
      let next: ViewTransform
      if (!hasFittedRef.current) {
        hasFittedRef.current = true
        next = centeredTransform(nextMin, vw, vh, geometry.width, geometry.height)
      } else if (
        prev.zoom <= prevMin + 1e-6 &&
        Math.abs(nextMin - prevMin) > 1e-6
      ) {
        next = centeredTransform(nextMin, vw, vh, geometry.width, geometry.height)
      } else {
        const zoom = Math.min(maxZoom(nextMin), Math.max(nextMin, prev.zoom))
        next = {
          zoom,
          pan: clampPan(prev.pan, zoom, vw, vh, geometry.width, geometry.height),
        }
      }
      commitTransform(next)
      setViewportSize({ w: vw, h: vh })
    }

    applyViewportSize()
    const observer = new ResizeObserver(applyViewportSize)
    observer.observe(viewport)
    return () => observer.disconnect()
  }, [])

  // Cursor-centered wheel zoom (same feel as the board editor).
  useEffect(() => {
    const viewport = viewportRef.current
    if (!viewport) return

    function onWheel(event: WheelEvent) {
      event.preventDefault()

      // Peel count only when the hovered chip is already the selected stack;
      // otherwise the wheel always zooms the board (no select-via-scroll).
      const hovered = hoveredStackRef.current
      const selected = selectedStackRef.current
      if (
        hovered &&
        selected &&
        selected.territoryId === hovered.territoryId &&
        selected.layer === hovered.layer &&
        selected.stackIndex === hovered.stackIndex
      ) {
        const countDelta = event.deltaY < 0 ? 1 : event.deltaY > 0 ? -1 : 0
        if (countDelta !== 0) {
          onAdjustSelectedCountRef.current(
            hovered.territoryId,
            hovered.layer,
            hovered.stackIndex,
            countDelta,
          )
        }
        return
      }

      const rect = viewport!.getBoundingClientRect()
      const cursorX = event.clientX - rect.left
      const cursorY = event.clientY - rect.top
      const vw = viewport!.clientWidth
      const vh = viewport!.clientHeight

      const current = transformRef.current
      const oldZoom = current.zoom
      const minZoom = minZoomRef.current

      const delta = -event.deltaY * 0.0025
      const rawFactor = Math.exp(delta)
      const clampedFactor = Math.min(Math.max(rawFactor, 0.75), 1.35)
      const newZoom = Math.min(
        Math.max(oldZoom * clampedFactor, minZoom),
        maxZoom(minZoom),
      )
      const actualFactor = newZoom / oldZoom
      if (actualFactor === 1) return

      commitTransform({
        zoom: newZoom,
        pan: clampPan(
          {
            x: cursorX - (cursorX - current.pan.x) * actualFactor,
            y: cursorY - (cursorY - current.pan.y) * actualFactor,
          },
          newZoom,
          vw,
          vh,
          geometry.width,
          geometry.height,
        ),
      })
    }

    viewport.addEventListener('wheel', onWheel, { passive: false })
    return () => viewport.removeEventListener('wheel', onWheel)
  }, [])

  // Clear right-drag state if the button is released outside the viewport
  // before the pan threshold (no pointer capture yet).
  useEffect(() => {
    function onWindowPointerUp(event: PointerEvent) {
      if (event.button !== 2 || !isPanningRef.current) return
      if (panMovedRef.current) return
      isPanningRef.current = false
      dragStartRef.current = null
    }
    window.addEventListener('pointerup', onWindowPointerUp)
    window.addEventListener('pointercancel', onWindowPointerUp)
    return () => {
      window.removeEventListener('pointerup', onWindowPointerUp)
      window.removeEventListener('pointercancel', onWindowPointerUp)
    }
  }, [])

  /** Viewport-local midpoint of the two active touches. */
  function touchMidpoint(
    a: { x: number; y: number },
    b: { x: number; y: number },
  ): { x: number; y: number } {
    const rect = viewportRef.current?.getBoundingClientRect()
    return {
      x: (a.x + b.x) / 2 - (rect?.left ?? 0),
      y: (a.y + b.y) / 2 - (rect?.top ?? 0),
    }
  }

  function handleTouchDown(event: ReactPointerEvent<HTMLDivElement>) {
    const points = touchPointsRef.current
    points.set(event.pointerId, { x: event.clientX, y: event.clientY })
    if (points.size === 1) {
      clearLongPressFired()
      suppressTapRef.current = false
      touchPanRef.current = {
        startX: event.clientX,
        startY: event.clientY,
        startPan: { ...transformRef.current.pan },
        moved: false,
      }
      return
    }
    if (points.size === 2) {
      // Second finger: pinch takes over, and neither a tap nor a long press applies.
      cancelLongPress()
      suppressTapRef.current = true
      touchPanRef.current = null
      const [a, b] = [...points.values()]
      if (!a || !b) return
      pinchRef.current = {
        startDistance: Math.hypot(b.x - a.x, b.y - a.y),
        startZoom: transformRef.current.zoom,
        startPan: { ...transformRef.current.pan },
        startMid: touchMidpoint(a, b),
      }
    }
  }

  function handleTouchMove(event: ReactPointerEvent<HTMLDivElement>) {
    const points = touchPointsRef.current
    if (!points.has(event.pointerId)) return
    points.set(event.pointerId, { x: event.clientX, y: event.clientY })
    trackLongPressMove(event.clientX, event.clientY)

    const viewport = viewportRef.current
    if (!viewport) return
    const vw = viewport.clientWidth
    const vh = viewport.clientHeight

    const pinch = pinchRef.current
    if (pinch && points.size >= 2) {
      const [a, b] = [...points.values()]
      if (!a || !b || pinch.startDistance <= 0) return
      const minZoom = minZoomRef.current
      const zoom = Math.min(
        Math.max(
          (pinch.startZoom * Math.hypot(b.x - a.x, b.y - a.y)) / pinch.startDistance,
          minZoom,
        ),
        maxZoom(minZoom),
      )
      const factor = zoom / pinch.startZoom
      const mid = touchMidpoint(a, b)
      commitTransform({
        zoom,
        // Anchor the board point under the initial midpoint, then follow the
        // midpoint so a two-finger drag pans while zooming.
        pan: clampPan(
          {
            x: mid.x - (pinch.startMid.x - pinch.startPan.x) * factor,
            y: mid.y - (pinch.startMid.y - pinch.startPan.y) * factor,
          },
          zoom,
          vw,
          vh,
          geometry.width,
          geometry.height,
        ),
      })
      return
    }

    const pan = touchPanRef.current
    if (!pan || points.size !== 1) return
    const dx = event.clientX - pan.startX
    const dy = event.clientY - pan.startY
    if (!pan.moved) {
      if (Math.hypot(dx, dy) < TOUCH_PAN_THRESHOLD_PX) return
      pan.moved = true
      suppressTapRef.current = true
      suppressQueueRef.current = true
      cancelLongPress()
      setIsPanning(true)
    }

    const zoom = transformRef.current.zoom
    commitTransform({
      zoom,
      pan: clampPan(
        { x: pan.startPan.x + dx, y: pan.startPan.y + dy },
        zoom,
        vw,
        vh,
        geometry.width,
        geometry.height,
      ),
    })
  }

  function handleTouchUp(event: ReactPointerEvent<HTMLDivElement>) {
    const points = touchPointsRef.current
    points.delete(event.pointerId)
    cancelLongPress()
    if (points.size < 2) pinchRef.current = null
    if (points.size > 0) return

    touchPanRef.current = null
    setIsPanning(false)
    // Pixi emits its tap/queue events on this same release; clear after that tick.
    queueMicrotask(() => {
      suppressTapRef.current = false
      suppressQueueRef.current = false
    })
  }

  function handlePointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.pointerType !== 'mouse') {
      handleTouchDown(event)
      return
    }
    // Right-drag pans (editor-style). Plain right-click still queues moves via Pixi.
    if (event.button !== 2) return
    isPanningRef.current = true
    panMovedRef.current = false
    dragStartRef.current = { x: event.clientX, y: event.clientY }
    panStartRef.current = { ...transformRef.current.pan }
  }

  function handlePointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.pointerType !== 'mouse') {
      handleTouchMove(event)
      return
    }
    if (!isPanningRef.current || !dragStartRef.current) return
    if ((event.buttons & 2) === 0) {
      isPanningRef.current = false
      dragStartRef.current = null
      panMovedRef.current = false
      setIsPanning(false)
      return
    }

    const dx = event.clientX - dragStartRef.current.x
    const dy = event.clientY - dragStartRef.current.y
    if (!panMovedRef.current) {
      if (Math.hypot(dx, dy) < PAN_DRAG_THRESHOLD_PX) return
      panMovedRef.current = true
      suppressQueueRef.current = true
      closeStackGroupPopover()
      setIsPanning(true)
      event.currentTarget.setPointerCapture(event.pointerId)
    }

    const viewport = viewportRef.current
    if (!viewport) return
    const zoom = transformRef.current.zoom
    commitTransform({
      zoom,
      pan: clampPan(
        {
          x: panStartRef.current.x + dx,
          y: panStartRef.current.y + dy,
        },
        zoom,
        viewport.clientWidth,
        viewport.clientHeight,
        geometry.width,
        geometry.height,
      ),
    })
  }

  function endPanGesture(event: ReactPointerEvent<HTMLDivElement>) {
    if (!isPanningRef.current) return
    isPanningRef.current = false
    dragStartRef.current = null
    setIsPanning(false)
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId)
    }
    // Pixi may still emit rightclick on release; clear suppress after that tick.
    if (panMovedRef.current) {
      panMovedRef.current = false
      queueMicrotask(() => {
        suppressQueueRef.current = false
      })
    }
  }

  function handlePointerUp(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.pointerType !== 'mouse') {
      handleTouchUp(event)
      return
    }
    if (event.button !== 2) return
    endPanGesture(event)
  }

  useEffect(() => {
    const host = hostRef.current
    if (!host) return

    let cancelled = false
    let appDestroyed = false
    let resizeObserver: ResizeObserver | null = null
    let removeCanvasListeners: (() => void) | null = null

    function destroyApp() {
      if (appDestroyed) return
      // init() may still be in flight — only destroy once the renderer exists.
      if (!runtime.app.renderer) return
      appDestroyed = true
      destroyBoardApp(runtime.app)
    }

    const runtime: BoardRuntime = {
      app: new Application(),
      world: null,
      territoryLayer: null,
      labelLayer: null,
      tokenLayer: null,
      movePathLayer: null,
      hoveredId: null,
      selectedId: selectedRef.current,
      selectedStack: selectedStackRef.current,
      draftedByStack: draftedByStackRef.current,
      movableStackKeys: movableStackKeysRef.current,
      draftMoves: draftMovesRef.current,
      territoryHighlights: territoryHighlightsRef.current,
      mobilizationDraft: mobilizationDraftRef.current,
      state: stateRef.current,
      ready: false,
      applyView(view) {
        if (!this.ready || !this.world) return
        this.world.position.set(view.pan.x, view.pan.y)
        this.world.scale.set(view.zoom)
        if (this.labelLayer) {
          setTerritoryLabelView(this.labelLayer, view.zoom)
        }
        if (this.tokenLayer) {
          setTokenTextResolution(this.tokenLayer, view.zoom)
        }
        if (this.movePathLayer) {
          setMovePathTextResolution(this.movePathLayer, view.zoom)
        }
        this.app.render()
      },
      paintFills() {
        if (!this.ready || !this.territoryLayer) return
        syncTerritoryFills(
          this.territoryLayer,
          this.state,
          this.selectedId,
          this.hoveredId,
          this.territoryHighlights,
        )
        this.app.render()
      },
      paint() {
        if (
          !this.ready ||
          !this.territoryLayer ||
          !this.tokenLayer ||
          !this.movePathLayer
        )
          return
        syncTerritoryFills(
          this.territoryLayer,
          this.state,
          this.selectedId,
          this.hoveredId,
          this.territoryHighlights,
        )
        // Chip destroy fires pointerout; keep hover across rebuild so wheel peel stays active.
        suppressHoverStackClearRef.current = true
        try {
          syncTokenLayer(
            this.tokenLayer,
            this.state,
            this.selectedStack,
            this.draftedByStack,
            this.movableStackKeys,
            {
              onSelectStack: (territoryId, layer, stackIndex) => {
                if (tapSuppressed()) return
                closeStackGroupPopover()
                selectBoardStack(territoryId, layer, stackIndex)
              },
              onToggleStackGroup: (group) => {
                if (tapSuppressed()) return
                toggleStackGroup(group)
              },
              onInspectTerritory: (territoryId) => {
                if (tapSuppressed()) return
                inspectTerritory(territoryId)
              },
              onQueueMoveTo: (id) => {
                if (suppressQueueRef.current) return false
                return onQueueMoveToRef.current(id)
              },
              onHover: (id) => {
                const current = runtimeRef.current
                if (!current) return
                current.hoveredId = id
                // Defer past Pixi's event dispatch — clear+render inside pointerover
                // corrupts the active render group (null renderable / renderPipeId).
                queueMicrotask(() => {
                  if (runtimeRef.current === current) current.paintFills()
                })
              },
              onHoverStack: (stack) => {
                if (stack === null && suppressHoverStackClearRef.current) return
                hoveredStackRef.current = stack
              },
            },
            this.mobilizationDraft,
          )
        } catch (err) {
          console.error('Token layer sync failed', err)
        }
        suppressHoverStackClearRef.current = false
        syncMovePathLayer(this.movePathLayer, this.draftMoves, (from, to) => {
          if (tapSuppressed()) return
          onSelectMoveEdgeRef.current?.(from, to)
        })
        this.app.render()
      },
    }
    runtimeRef.current = runtime

    void (async () => {
      for (let i = 0; i < 120; i++) {
        if (cancelled) return
        if (host.clientWidth > 1 && host.clientHeight > 1) break
        await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()))
      }
      const width = Math.max(1, host.clientWidth)
      const height = Math.max(1, host.clientHeight)

      const initOptions = {
        width,
        height,
        background: NEUTRAL_SEA,
        backgroundAlpha: 1,
        resolution: Math.min(window.devicePixelRatio || 1, 2),
        autoDensity: true,
        preference: 'webgl' as const,
      }
      try {
        await runtime.app.init({ ...initOptions, antialias: true })
      } catch (err) {
        console.warn('Pixi WebGL init with antialias failed, retrying', err)
        if (runtime.app.renderer) destroyBoardApp(runtime.app)
        runtime.app = new Application()
        await runtime.app.init({ ...initOptions, antialias: false, resolution: 1 })
      }
      if (cancelled) {
        destroyApp()
        return
      }

      // Manual renders: pan/zoom and paint call app.render() explicitly.
      runtime.app.ticker.stop()

      const world = new Container()
      runtime.world = world

      const territoryLayer = buildTerritoryLayer(
        gameConfig,
        (id, event) => {
          if (tapSuppressed()) return
          if (id === null) {
            closeStackGroupPopover()
            onSelectTerritoryRef.current(null)
            onSelectStackRef.current(null)
            return
          }
          if (event.ctrlKey || event.metaKey) {
            inspectTerritory(id)
            return
          }
          // Touch tap on a destination queues like RMB; illegal dests fall through to LMB.
          if (
            touchTapQueuesMove(event.pointerType, selectedStackRef.current !== null) &&
            !suppressQueueRef.current &&
            onQueueMoveToRef.current(id)
          ) {
            return
          }
          closeStackGroupPopover()
          onSelectTerritoryRef.current(id)
          onSelectStackRef.current(null)
        },
        (id) => {
          const current = runtimeRef.current
          if (!current) return
          current.hoveredId = id
          // Defer past Pixi's event dispatch — clear+render inside pointerover
          // corrupts the active render group (null renderable / renderPipeId).
          queueMicrotask(() => {
            if (runtimeRef.current === current) current.paintFills()
          })
        },
        (id) => {
          if (suppressQueueRef.current) return
          onQueueMoveToRef.current(id)
        },
      )
      runtime.territoryLayer = territoryLayer
      const labelLayer = buildTerritoryLabelLayer(gameConfig)
      runtime.labelLayer = labelLayer
      const tokenLayer = buildTokenLayer(gameConfig, queries)
      runtime.tokenLayer = tokenLayer
      const movePathLayer = buildMovePathLayer(gameConfig)
      runtime.movePathLayer = movePathLayer

      // Territories → name/IPC → tokens (units + ICs) → move trails.
      world.addChild(
        territoryLayer.container,
        labelLayer.container,
        tokenLayer.container,
        movePathLayer.container,
      )
      runtime.app.stage.addChild(world)

      if (cancelled) {
        destroyApp()
        return
      }

      host.appendChild(runtime.app.canvas)
      runtime.app.canvas.classList.add('board-pixi-canvas')
      if (import.meta.env.DEV) {
        ;(runtime.app.canvas as HTMLCanvasElement & { __axisRuntime?: BoardRuntime }).__axisRuntime =
          runtime
      }

      function onContextMenu(event: Event) {
        event.preventDefault()
      }
      function onPointerLeave() {
        if (!runtime.ready) return
        hoveredStackRef.current = null
        runtime.app.render()
      }
      runtime.app.canvas.addEventListener('contextmenu', onContextMenu)
      runtime.app.canvas.addEventListener('pointerleave', onPointerLeave)
      removeCanvasListeners = () => {
        runtime.app.canvas.removeEventListener('contextmenu', onContextMenu)
        runtime.app.canvas.removeEventListener('pointerleave', onPointerLeave)
      }

      function layout() {
        if (cancelled) return
        const nextWidth = host.clientWidth
        const nextHeight = host.clientHeight
        if (nextWidth <= 0 || nextHeight <= 0) return
        runtime.app.renderer.resize(nextWidth, nextHeight)
        runtime.applyView(transformRef.current)
      }

      runtime.state = stateRef.current
      runtime.selectedId = selectedRef.current
      runtime.selectedStack = selectedStackRef.current
      runtime.draftedByStack = draftedByStackRef.current
      runtime.movableStackKeys = movableStackKeysRef.current
      runtime.draftMoves = draftMovesRef.current
      runtime.territoryHighlights = territoryHighlightsRef.current
      runtime.mobilizationDraft = mobilizationDraftRef.current
      runtime.ready = true
      layout()
      runtime.paint()
      requestAnimationFrame(layout)

      resizeObserver = new ResizeObserver(layout)
      resizeObserver.observe(host)
    })().catch((err: unknown) => {
      if (cancelled) return
      console.error('Board Pixi init failed', err)
      host.replaceChildren()
      const status = document.createElement('p')
      status.className = 'boot-status boot-error'
      status.textContent = err instanceof Error ? err.message : String(err)
      host.append(status)
    })

    return () => {
      cancelled = true
      resizeObserver?.disconnect()
      removeCanvasListeners?.()
      runtimeRef.current = null
      destroyApp()
    }
  }, [])

  useEffect(() => {
    const runtime = runtimeRef.current
    if (!runtime) return
    runtime.state = state
    runtime.selectedId = selectedId
    runtime.selectedStack = selectedStack
    runtime.draftedByStack = draftedByStack
    runtime.movableStackKeys = movableStackKeys
    runtime.draftMoves = draftMoves
    runtime.territoryHighlights = territoryHighlights
    runtime.mobilizationDraft = mobilizationDraft
    runtime.paint()
  }, [
    state,
    selectedId,
    selectedStack,
    draftedByStack,
    movableStackKeys,
    draftMoves,
    territoryHighlights,
    mobilizationDraft,
  ])

  // Drop the member picker if the underlying stacks moved or disappeared.
  useEffect(() => {
    if (!expandedStackGroup || !state) return
    const stacks = stacksAt(
      state,
      expandedStackGroup.territoryId,
      expandedStackGroup.layer,
    )
    const stillValid = expandedStackGroup.members.every((member) => {
      const live = stacks[member.stackIndex]
      return (
        live !== undefined &&
        live.unit === member.stack.unit &&
        live.power === member.stack.power
      )
    })
    if (!stillValid) closeStackGroupPopover()
  }, [state, expandedStackGroup])

  let stackGroupPopover: ExpandedStackGroup | null = null
  let stackGroupSelectable = new Set<number>()
  if (expandedStackGroup && state) {
    const liveStacks = stacksAt(
      state,
      expandedStackGroup.territoryId,
      expandedStackGroup.layer,
    )
    const members = expandedStackGroup.members.flatMap((member) => {
      const live = liveStacks[member.stackIndex]
      if (!live) return []
      return [{ ...member, stack: live }]
    })
    if (members.length > 0) {
      stackGroupPopover = { ...expandedStackGroup, members }
      stackGroupSelectable = new Set(
        members
          .filter((member) => {
            const drafted =
              member.layer === 'default'
                ? (draftedByStack.get(
                    stackDraftKey(expandedStackGroup.territoryId, member.stackIndex),
                  ) ?? 0)
                : 0
            const remaining = Math.max(0, member.stack.count - drafted)
            const movable =
              member.layer === 'default' &&
              movableStackKeys.has(
                stackDraftKey(expandedStackGroup.territoryId, member.stackIndex),
              )
            return movable && canSelectStackAfterDraft(member.stack, remaining, drafted)
          })
          .map((member) => member.stackIndex),
      )
    }
  }

  return (
    <div className="board">
      <div
        className={clsx('board-map-wrap', { 'board-map-wrap--panning': isPanning })}
        ref={viewportRef}
        onContextMenu={(event) => event.preventDefault()}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
      >
        <div className="board-map-pixi" ref={hostRef} />
        {infoTerritoryId !== null ? (
          <TerritoryInfoPopover
            state={state}
            selectedId={infoTerritoryId}
            transform={transform}
            viewportWidth={viewportSize.w}
            viewportHeight={viewportSize.h}
            onClose={() => setInfoTerritoryId(null)}
          />
        ) : null}
        {stackGroupPopover !== null ? (
          <StackGroupPopover
            expanded={stackGroupPopover}
            selectedStackIndex={
              selectedStack &&
              selectedStack.territoryId === stackGroupPopover.territoryId &&
              selectedStack.layer === stackGroupPopover.layer
                ? selectedStack.stackIndex
                : null
            }
            selectableStackIndexes={stackGroupSelectable}
            transform={transform}
            viewportWidth={viewportSize.w}
            viewportHeight={viewportSize.h}
            onSelectMember={(stackIndex) => {
              selectBoardStack(
                stackGroupPopover.territoryId,
                stackGroupPopover.layer,
                stackIndex,
              )
              closeStackGroupPopover()
            }}
            onClose={closeStackGroupPopover}
          />
        ) : null}
      </div>
    </div>
  )
}
