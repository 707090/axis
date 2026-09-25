import {
  useLayoutEffect,
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from 'react'
import { Application, Container, type Filter } from 'pixi.js'
import type {
  BoardLayer,
  GameState,
  MobilizationAction,
  TerritoryId,
  TerritoryTrait,
  UnitStacks,
} from '../api/types'
import type { Highlight } from './boardHighlights'
import type { DraftTrailMove, SelectedStack, StackDraftKey } from '../movement/moveQueue'
import {
  BOARD_LAYERS,
  canSelectStackAfterDraft,
  stackDraftKey,
  stacksAt,
} from '../movement/moveQueue'
import {
  controlFill,
  catalogEntryIds,
  describeTerritory,
  formatStack,
  NEUTRAL_SEA,
  powerName,
  ruleset,
  stackCount,
  structureName,
  territoryPaths,
} from './catalog'
import {
  BOARD_HEIGHT,
  BOARD_WIDTH,
  buildTerritoryLayer,
  syncTerritoryFills,
  type TerritoryLayer,
} from './pixiTerritories'
import {
  buildTokenLayer,
  setTokenTextResolution,
  syncTokenLayer,
  type HoveredStack,
  type TokenLayer,
} from './pixiTokens'
import {
  buildStructureLayer,
  setStructureTextResolution,
  syncStructureLayer,
  type StructureLayer,
} from './pixiStructures'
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
  trackLongPressMove,
} from './touchGestures'
import {
  clearGlowPointer,
  createTerritoryGlowFilter,
  glowRadiusForView,
  setGlowPointer,
  setGlowRadius,
} from './territoryGlowFilter'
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
function fitZoom(viewportW: number, viewportH: number): number {
  if (viewportW <= 0 || viewportH <= 0) return 1
  return Math.max(viewportW / BOARD_WIDTH, viewportH / BOARD_HEIGHT)
}

function maxZoom(minZoom: number): number {
  return minZoom * MAX_ZOOM_FACTOR
}

function clampPan(
  pan: { x: number; y: number },
  zoom: number,
  viewportW: number,
  viewportH: number,
): { x: number; y: number } {
  const scaledW = BOARD_WIDTH * zoom
  const scaledH = BOARD_HEIGHT * zoom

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
): ViewTransform {
  return {
    zoom,
    pan: clampPan(
      {
        x: (viewportW - BOARD_WIDTH * zoom) / 2,
        y: (viewportH - BOARD_HEIGHT * zoom) / 2,
      },
      zoom,
      viewportW,
      viewportH,
    ),
  }
}

type BoardProps = {
  state: GameState | null
  selectedId: TerritoryId | null
  selectedStack: SelectedStack | null
  draftedByStack: ReadonlyMap<StackDraftKey, number>
  draftMoves: readonly DraftTrailMove[]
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
  onQueueMoveTo: (destination: TerritoryId) => void
}

type BoardTerritoryDetailProps = {
  state: GameState | null
  selectedId: TerritoryId | null
}

function stacksFor(
  state: GameState | null,
  id: TerritoryId,
): Array<{ layer: string; stack: UnitStacks[number]; index: number }> {
  if (!state) return []
  const out: Array<{ layer: string; stack: UnitStacks[number]; index: number }> = []
  for (const layer of BOARD_LAYERS) {
    const stacks = stacksAt(state, id, layer)
    stacks.forEach((stack, index) => {
      out.push({ layer, stack, index })
    })
  }
  return out
}

function layerLabel(layer: string): string {
  switch (layer) {
    case 'beaches':
      return 'beach'
    case 'structure_airspace':
      return 'airspace'
    case 'retreated':
      return 'retreated'
    default:
      return ''
  }
}

const TRAIT_LABEL: Partial<Record<TerritoryTrait, string>> = {
  VictoryCity: 'Victory city',
  Capital: 'Capital',
}

export function BoardTerritoryDetail({ state, selectedId }: BoardTerritoryDetailProps) {
  const selected = selectedId === null ? null : describeTerritory(selectedId)
  const selectedStacks =
    selectedId === null ? [] : stacksFor(state, selectedId)
  const selectedOwner =
    selectedId === null || !state ? null : (state.control[selectedId] ?? null)
  const selectedStructure =
    selectedId === null || !state
      ? null
      : (state.structures[String(selectedId)] ?? null)

  return (
    <section className="panel board-detail-panel">
      <h2>Territory</h2>
      {selectedId === null || !selected ? (
        <p className="muted">Click a territory on the map.</p>
      ) : (
        <dl className="board-detail-list">
          <div>
            <dt>Name</dt>
            <dd>{selected.name}</dd>
          </div>
          <div>
            <dt>Id</dt>
            <dd>
              <code>{selectedId}</code>
            </dd>
          </div>
          <div>
            <dt>Kind</dt>
            <dd>{selected.kind}</dd>
          </div>
          <div>
            <dt>IPC</dt>
            <dd>{selected.ipc}</dd>
          </div>
          <div>
            <dt>Control</dt>
            <dd>{powerName(selectedOwner)}</dd>
          </div>
          <div>
            <dt>Traits</dt>
            <dd>
              {selected.traits.length === 0 ? (
                '—'
              ) : (
                <span className="territory-trait-list">
                  {selected.traits.map((trait) => (
                    <span key={trait} className={`territory-trait-tag territory-trait-${trait}`}>
                      {TRAIT_LABEL[trait] ?? trait}
                    </span>
                  ))}
                </span>
              )}
            </dd>
          </div>
          <div>
            <dt>Structure</dt>
            <dd>
              {selectedStructure
                ? selectedStructure.damage > 0
                  ? `${structureName(selectedStructure.structure)} (${selectedStructure.damage} damage)`
                  : structureName(selectedStructure.structure)
                : '—'}
            </dd>
          </div>
          <div>
            <dt>Stacks</dt>
            <dd>
              {selectedStacks.length === 0 ? (
                '—'
              ) : (
                <ul className="stack-list">
                  {selectedStacks.map(({ layer, stack, index }) => {
                    const tag = layerLabel(layer)
                    return (
                      <li key={`${layer}:${index}`}>
                        {tag ? (
                          <span className={`stack-layer-tag stack-layer-${layer}`}>
                            {tag}
                          </span>
                        ) : null}
                        {formatStack(stack)}
                      </li>
                    )
                  })}
                </ul>
              )}
            </dd>
          </div>
        </dl>
      )}
      <div className="board-legend">
        <h3>Powers</h3>
        <ul>
          {catalogEntryIds(ruleset.catalogs.powers).map((id) => {
            const power = ruleset.catalogs.powers[id]
            if (!power) return null
            return (
            <li key={power.name}>
              <span
                className="swatch"
                style={{ background: controlFill(id, 'Land') }}
              />
              {power.name}
            </li>
            )
          })}
        </ul>
        <h3>Stack layers</h3>
        <ul>
          <li>
            <span className="swatch" style={{ background: '#d2b48c' }} />
            Beaches
          </li>
          <li>
            <span className="swatch" style={{ background: '#ffffff', border: '1px solid #999' }} />
            Airspace
          </li>
          <li>
            <span className="swatch" style={{ background: '#3b82f6' }} />
            Retreated
          </li>
        </ul>
      </div>
    </section>
  )
}

type BoardRuntime = {
  app: Application
  world: Container | null
  territoryLayer: TerritoryLayer | null
  labelLayer: TerritoryLabelLayer | null
  structureLayer: StructureLayer | null
  tokenLayer: TokenLayer | null
  movePathLayer: MovePathLayer | null
  glowFilter: Filter | null
  hoveredId: TerritoryId | null
  selectedId: TerritoryId | null
  selectedStack: SelectedStack | null
  draftedByStack: ReadonlyMap<StackDraftKey, number>
  draftMoves: readonly DraftTrailMove[]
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
  draftMoves,
  territoryHighlights,
  mobilizationDraft = null,
  onSelectTerritory,
  onSelectStack,
  onAdjustSelectedCount,
  onQueueMoveTo,
}: BoardProps) {
  const viewportRef = useRef<HTMLDivElement>(null)
  const hostRef = useRef<HTMLDivElement>(null)
  const runtimeRef = useRef<BoardRuntime | null>(null)
  const onSelectTerritoryRef = useRef(onSelectTerritory)
  const onSelectStackRef = useRef(onSelectStack)
  const onAdjustSelectedCountRef = useRef(onAdjustSelectedCount)
  const onQueueMoveToRef = useRef(onQueueMoveTo)
  const stateRef = useRef(state)
  const selectedRef = useRef(selectedId)
  const selectedStackRef = useRef(selectedStack)
  const draftedByStackRef = useRef(draftedByStack)
  const draftMovesRef = useRef(draftMoves)
  const territoryHighlightsRef = useRef(territoryHighlights)
  const mobilizationDraftRef = useRef(mobilizationDraft)
  const hoveredStackRef = useRef<HoveredStack | null>(null)
  const suppressHoverStackClearRef = useRef(false)
  onSelectTerritoryRef.current = onSelectTerritory
  onSelectStackRef.current = onSelectStack
  onAdjustSelectedCountRef.current = onAdjustSelectedCount
  onQueueMoveToRef.current = onQueueMoveTo
  stateRef.current = state
  selectedRef.current = selectedId
  selectedStackRef.current = selectedStack
  draftedByStackRef.current = draftedByStack
  draftMovesRef.current = draftMoves
  territoryHighlightsRef.current = territoryHighlights
  mobilizationDraftRef.current = mobilizationDraft

  const [, setTransform] = useState<ViewTransform>({
    zoom: 1,
    pan: { x: 0, y: 0 },
  })
  const [isPanning, setIsPanning] = useState(false)
  const transformRef = useRef<ViewTransform>({ zoom: 1, pan: { x: 0, y: 0 } })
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

  /** A pan or pinch swallows the tap Pixi emits on release. */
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

      const nextMin = fitZoom(vw, vh)
      const prevMin = minZoomRef.current
      minZoomRef.current = nextMin

      const prev = transformRef.current
      let next: ViewTransform
      if (!hasFittedRef.current) {
        hasFittedRef.current = true
        next = centeredTransform(nextMin, vw, vh)
      } else if (
        prev.zoom <= prevMin + 1e-6 &&
        Math.abs(nextMin - prevMin) > 1e-6
      ) {
        next = centeredTransform(nextMin, vw, vh)
      } else {
        const zoom = Math.min(maxZoom(nextMin), Math.max(nextMin, prev.zoom))
        next = {
          zoom,
          pan: clampPan(prev.pan, zoom, vw, vh),
        }
      }
      commitTransform(next)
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

      const hovered = hoveredStackRef.current
      if (hovered) {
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
      structureLayer: null,
      tokenLayer: null,
      movePathLayer: null,
      glowFilter: null,
      hoveredId: null,
      selectedId: selectedRef.current,
      selectedStack: selectedStackRef.current,
      draftedByStack: draftedByStackRef.current,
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
        if (this.structureLayer) {
          setStructureTextResolution(this.structureLayer, view.zoom)
        }
        if (this.tokenLayer) {
          setTokenTextResolution(this.tokenLayer, view.zoom)
        }
        if (this.movePathLayer) {
          setMovePathTextResolution(this.movePathLayer, view.zoom)
        }
        if (this.glowFilter) {
          // Halo size tracks board units on screen so it stays usable when zoomed.
          setGlowRadius(
            this.glowFilter,
            glowRadiusForView(BOARD_WIDTH * view.zoom, BOARD_HEIGHT * view.zoom),
          )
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
          !this.structureLayer ||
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
        syncStructureLayer(this.structureLayer, this.state)
        suppressHoverStackClearRef.current = true
        try {
          syncTokenLayer(
            this.tokenLayer,
            this.state,
            this.selectedStack,
            this.draftedByStack,
            {
              onSelectStack: (territoryId, layer, stackIndex) => {
                if (tapSuppressed()) return
                onSelectTerritoryRef.current(territoryId)
                const stacks = stateRef.current
                  ? stacksAt(stateRef.current, territoryId, layer)
                  : undefined
                const stack = stacks?.[stackIndex]
                const full = stack ? stackCount(stack) : 1
                const drafted =
                  layer === 'default'
                    ? (draftedByStackRef.current.get(
                        stackDraftKey(territoryId, stackIndex),
                      ) ?? 0)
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
              },
              onQueueMoveTo: (id) => {
                if (suppressQueueRef.current) return
                onQueueMoveToRef.current(id)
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
        syncMovePathLayer(this.movePathLayer, this.draftMoves)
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

      let glowFilter: Filter | null = null
      try {
        glowFilter = createTerritoryGlowFilter()
      } catch (err) {
        console.error('Territory glow filter failed', err)
      }
      runtime.glowFilter = glowFilter
      const territoryLayer = buildTerritoryLayer(
        [...territoryPaths()],
        glowFilter,
        (id) => {
          if (tapSuppressed()) return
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
      const labelLayer = buildTerritoryLabelLayer()
      runtime.labelLayer = labelLayer
      const structureLayer = buildStructureLayer()
      runtime.structureLayer = structureLayer
      const tokenLayer = buildTokenLayer()
      runtime.tokenLayer = tokenLayer
      const movePathLayer = buildMovePathLayer()
      runtime.movePathLayer = movePathLayer

      // Territories → name/IPC → tokens → structures → move trails.
      world.addChild(
        territoryLayer.container,
        labelLayer.container,
        tokenLayer.container,
        structureLayer.container,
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
      function onPointerMove(event: PointerEvent) {
        if (!runtime.ready || !runtime.glowFilter) return
        const bounds = runtime.app.canvas.getBoundingClientRect()
        if (bounds.width <= 0 || bounds.height <= 0) return
        // Filter frames are in renderer buffer space (device pixels with autoDensity).
        const x =
          ((event.clientX - bounds.left) / bounds.width) *
          runtime.app.renderer.width
        const y =
          ((event.clientY - bounds.top) / bounds.height) *
          runtime.app.renderer.height
        setGlowPointer(runtime.glowFilter, x, y)
        if (runtime.hoveredId !== null) runtime.app.render()
      }
      function onPointerLeave() {
        if (!runtime.ready || !runtime.glowFilter) return
        clearGlowPointer(runtime.glowFilter)
        hoveredStackRef.current = null
        runtime.app.render()
      }
      runtime.app.canvas.addEventListener('contextmenu', onContextMenu)
      runtime.app.canvas.addEventListener('pointermove', onPointerMove)
      runtime.app.canvas.addEventListener('pointerleave', onPointerLeave)
      removeCanvasListeners = () => {
        runtime.app.canvas.removeEventListener('contextmenu', onContextMenu)
        runtime.app.canvas.removeEventListener('pointermove', onPointerMove)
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
    runtime.draftMoves = draftMoves
    runtime.territoryHighlights = territoryHighlights
    runtime.mobilizationDraft = mobilizationDraft
    runtime.paint()
  }, [
    state,
    selectedId,
    selectedStack,
    draftedByStack,
    draftMoves,
    territoryHighlights,
    mobilizationDraft,
  ])

  return (
    <div className="board">
      <div
        className={
          isPanning ? 'board-map-wrap board-map-wrap--panning' : 'board-map-wrap'
        }
        ref={viewportRef}
        onContextMenu={(event) => event.preventDefault()}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
      >
        <div className="board-map-pixi" ref={hostRef} />
      </div>
    </div>
  )
}
