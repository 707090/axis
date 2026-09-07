import { useLayoutEffect, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'
import { Application, type Container, type Filter, type Graphics } from 'pixi.js'
import type { GameState, TerritoryId, UnitStacks } from '../api/types'
import type { QueueKey, SelectedStack } from '../movement/moveQueue'
import {
  controlFill,
  describeTerritory,
  formatStack,
  powerName,
  ruleset,
} from './catalog'
import {
  BOARD_HEIGHT,
  BOARD_WIDTH,
  buildTerritoryLayer,
  syncTerritoryFills,
  type TerritoryGraphic,
  type TerritoryPath,
} from './pixiTerritories'
import { buildTokenLayer, syncTokenLayer } from './pixiTokens'
import {
  bindGlowFilter,
  clearGlowPointer,
  createTerritoryGlowFilter,
  glowRadiusForView,
  setGlowPointer,
  setGlowRadius,
} from './territoryGlowFilter'
import boardMap from '../assets/aa_1942_board.jpg'
import bakedTerritoryPaths from '../data/aa_1942_territory_paths.json'
import './Board.css'

const territoryPaths = bakedTerritoryPaths.paths as TerritoryPath[]

const MAX_ZOOM = 12
const PAN_DRAG_THRESHOLD_PX = 4

type ViewTransform = {
  zoom: number
  pan: { x: number; y: number }
}

/** Largest zoom where the full board fits in the viewport (contain). */
function fitZoom(viewportW: number, viewportH: number): number {
  if (viewportW <= 0 || viewportH <= 0) return 1
  return Math.min(viewportW / BOARD_WIDTH, viewportH / BOARD_HEIGHT)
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
    pan: clampPan({ x: 0, y: 0 }, zoom, viewportW, viewportH),
  }
}

type BoardProps = {
  state: GameState | null
  selectedId: TerritoryId | null
  selectedStack: SelectedStack | null
  queuedKeys: ReadonlySet<QueueKey>
  onSelectTerritory: (id: TerritoryId | null) => void
  onSelectStack: (stack: SelectedStack | null) => void
  onQueueMoveTo: (destination: TerritoryId) => void
}

type BoardTerritoryDetailProps = {
  state: GameState | null
  selectedId: TerritoryId | null
}

function stacksFor(
  state: GameState | null,
  id: TerritoryId,
): UnitStacks {
  if (!state) return []
  return state.stacks[String(id)] ?? []
}

export function BoardTerritoryDetail({ state, selectedId }: BoardTerritoryDetailProps) {
  const selected = selectedId === null ? null : describeTerritory(selectedId)
  const selectedStacks =
    selectedId === null ? [] : stacksFor(state, selectedId)
  const selectedOwner =
    selectedId === null || !state ? null : (state.control[selectedId] ?? null)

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
            <dt>Stacks</dt>
            <dd>
              {selectedStacks.length === 0 ? (
                '—'
              ) : (
                <ul className="stack-list">
                  {selectedStacks.map((stack, index) => (
                    <li key={index}>{formatStack(stack)}</li>
                  ))}
                </ul>
              )}
            </dd>
          </div>
        </dl>
      )}
      <div className="board-legend">
        <h3>Powers</h3>
        <ul>
          {ruleset.catalogs.powers.map((power, id) => (
            <li key={power.name}>
              <span
                className="swatch"
                style={{ background: controlFill(id, 'Land') }}
              />
              {power.name}
            </li>
          ))}
        </ul>
      </div>
    </section>
  )
}

type BoardRuntime = {
  app: Application
  graphics: TerritoryGraphic[]
  tokenLayer: Container | null
  glowFilter: Filter | null
  glowTarget: Graphics | null
  hoveredId: TerritoryId | null
  selectedId: TerritoryId | null
  selectedStack: SelectedStack | null
  queuedKeys: ReadonlySet<QueueKey>
  state: GameState | null
  ready: boolean
  /** Territory fill/hover only (safe during token pointer events). */
  paintFills: () => void
  /** Full sync: fills + stack tokens. */
  paint: () => void
  applyGlow: () => void
}

export function Board({
  state,
  selectedId,
  selectedStack,
  queuedKeys,
  onSelectTerritory,
  onSelectStack,
  onQueueMoveTo,
}: BoardProps) {
  const viewportRef = useRef<HTMLDivElement>(null)
  const hostRef = useRef<HTMLDivElement>(null)
  const runtimeRef = useRef<BoardRuntime | null>(null)
  const onSelectTerritoryRef = useRef(onSelectTerritory)
  const onSelectStackRef = useRef(onSelectStack)
  const onQueueMoveToRef = useRef(onQueueMoveTo)
  const stateRef = useRef(state)
  const selectedRef = useRef(selectedId)
  const selectedStackRef = useRef(selectedStack)
  const queuedKeysRef = useRef(queuedKeys)
  onSelectTerritoryRef.current = onSelectTerritory
  onSelectStackRef.current = onSelectStack
  onQueueMoveToRef.current = onQueueMoveTo
  stateRef.current = state
  selectedRef.current = selectedId
  selectedStackRef.current = selectedStack
  queuedKeysRef.current = queuedKeys

  const [transform, setTransform] = useState<ViewTransform>({
    zoom: 1,
    pan: { x: 0, y: 0 },
  })
  const [isPanning, setIsPanning] = useState(false)
  const transformRef = useRef(transform)
  transformRef.current = transform
  const minZoomRef = useRef(1)
  const hasFittedRef = useRef(false)
  const suppressQueueRef = useRef(false)
  const isPanningRef = useRef(false)
  const dragStartRef = useRef<{ x: number; y: number } | null>(null)
  const panStartRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 })
  const panMovedRef = useRef(false)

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

      setTransform((prev) => {
        if (!hasFittedRef.current) {
          hasFittedRef.current = true
          return centeredTransform(nextMin, vw, vh)
        }
        const zoom = Math.min(MAX_ZOOM, Math.max(nextMin, prev.zoom))
        // If we were at the old fit floor and the viewport changed, re-fit.
        if (prev.zoom <= prevMin + 1e-6 && Math.abs(nextMin - prevMin) > 1e-6) {
          return centeredTransform(nextMin, vw, vh)
        }
        return {
          zoom,
          pan: clampPan(prev.pan, zoom, vw, vh),
        }
      })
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
        MAX_ZOOM,
      )
      const actualFactor = newZoom / oldZoom
      if (actualFactor === 1) return

      const newPan = clampPan(
        {
          x: cursorX - (cursorX - current.pan.x) * actualFactor,
          y: cursorY - (cursorY - current.pan.y) * actualFactor,
        },
        newZoom,
        vw,
        vh,
      )

      setTransform({ zoom: newZoom, pan: newPan })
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

  function handlePointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    // Right-drag pans (editor-style). Plain right-click still queues moves via Pixi.
    if (event.button !== 2) return
    isPanningRef.current = true
    panMovedRef.current = false
    dragStartRef.current = { x: event.clientX, y: event.clientY }
    panStartRef.current = { ...transformRef.current.pan }
  }

  function handlePointerMove(event: ReactPointerEvent<HTMLDivElement>) {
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
    setTransform({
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
    if (event.button !== 2) return
    endPanGesture(event)
  }

  useEffect(() => {
    const host = hostRef.current
    if (!host) return

    let cancelled = false
    let resizeObserver: ResizeObserver | null = null
    let removeCanvasListeners: (() => void) | null = null

    const runtime: BoardRuntime = {
      app: new Application(),
      graphics: [],
      tokenLayer: null,
      glowFilter: null,
      glowTarget: null,
      hoveredId: null,
      selectedId: selectedRef.current,
      selectedStack: selectedStackRef.current,
      queuedKeys: queuedKeysRef.current,
      state: stateRef.current,
      ready: false,
      applyGlow() {
        if (!this.glowFilter) return
        const next =
          this.hoveredId === null
            ? null
            : (this.graphics.find((entry) => entry.id === this.hoveredId)
                ?.graphics ?? null)
        this.glowTarget = bindGlowFilter(this.glowFilter, this.glowTarget, next)
      },
      paintFills() {
        if (!this.ready) return
        syncTerritoryFills(
          this.graphics,
          this.state,
          this.selectedId,
          this.hoveredId,
        )
        this.applyGlow()
        this.app.render()
      },
      paint() {
        if (!this.ready || !this.tokenLayer) return
        syncTerritoryFills(
          this.graphics,
          this.state,
          this.selectedId,
          this.hoveredId,
        )
        this.applyGlow()
        syncTokenLayer(
          this.tokenLayer,
          this.state,
          this.selectedStack,
          this.queuedKeys,
          {
            onSelectStack: (territoryId, stackIndex) => {
              onSelectTerritoryRef.current(territoryId)
              onSelectStackRef.current({ territoryId, stackIndex })
            },
            onQueueMoveTo: (id) => {
              if (suppressQueueRef.current) return
              onQueueMoveToRef.current(id)
            },
            onHover: (id) => {
              const current = runtimeRef.current
              if (!current) return
              current.hoveredId = id
              current.paintFills()
            },
          },
        )
        this.app.render()
      },
    }
    runtimeRef.current = runtime

    void (async () => {
      await runtime.app.init({
        width: BOARD_WIDTH,
        height: BOARD_HEIGHT,
        backgroundAlpha: 0,
        antialias: true,
        resolution: Math.min(window.devicePixelRatio || 1, 2),
        autoDensity: true,
        preference: 'webgl',
      })
      if (cancelled) {
        runtime.app.destroy(true)
        return
      }

      // JPG stays as an HTML <img> under this transparent canvas (same as the
      // pre-Pixi board). Avoids Pixi texture load issues with Vite asset URLs.
      runtime.app.ticker.stop()

      const { layer, graphics } = buildTerritoryLayer(
        territoryPaths,
        (id) => {
          onSelectTerritoryRef.current(id)
          onSelectStackRef.current(null)
        },
        (id) => {
          const current = runtimeRef.current
          if (!current) return
          current.hoveredId = id
          current.paintFills()
        },
        (id) => {
          if (suppressQueueRef.current) return
          onQueueMoveToRef.current(id)
        },
      )
      runtime.graphics = graphics
      const glowFilter = createTerritoryGlowFilter()
      runtime.glowFilter = glowFilter
      const tokenLayer = buildTokenLayer()
      runtime.tokenLayer = tokenLayer
      // Territories under tokens: chip hits take priority for stack select.
      runtime.app.stage.addChild(layer, tokenLayer)

      if (cancelled) {
        runtime.app.destroy(true)
        return
      }

      host.appendChild(runtime.app.canvas)
      runtime.app.canvas.classList.add('board-pixi-canvas')

      function onContextMenu(event: Event) {
        event.preventDefault()
      }
      function onPointerMove(event: PointerEvent) {
        if (!runtime.ready || !runtime.glowFilter) return
        const bounds = runtime.app.canvas.getBoundingClientRect()
        if (bounds.width <= 0 || bounds.height <= 0) return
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
        const width = host.clientWidth
        const height = host.clientHeight
        if (width <= 0 || height <= 0) return
        runtime.app.renderer.resize(width, height)
        runtime.app.stage.scale.set(
          width / BOARD_WIDTH,
          height / BOARD_HEIGHT,
        )
        if (runtime.glowFilter) {
          setGlowRadius(runtime.glowFilter, glowRadiusForView(width, height))
        }
        runtime.app.render()
      }

      runtime.state = stateRef.current
      runtime.selectedId = selectedRef.current
      runtime.selectedStack = selectedStackRef.current
      runtime.queuedKeys = queuedKeysRef.current
      runtime.ready = true
      layout()
      runtime.paint()

      resizeObserver = new ResizeObserver(layout)
      resizeObserver.observe(host)
    })()

    return () => {
      cancelled = true
      resizeObserver?.disconnect()
      removeCanvasListeners?.()
      runtimeRef.current = null
      if (runtime.ready) {
        runtime.app.destroy(true)
      }
    }
  }, [])

  useEffect(() => {
    const runtime = runtimeRef.current
    if (!runtime) return
    runtime.state = state
    runtime.selectedId = selectedId
    runtime.selectedStack = selectedStack
    runtime.queuedKeys = queuedKeys
    runtime.paint()
  }, [state, selectedId, selectedStack, queuedKeys])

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
        <div
          className="board-map"
          style={{
            transform: `translate(${transform.pan.x}px, ${transform.pan.y}px) scale(${transform.zoom})`,
          }}
        >
          <img
            src={boardMap}
            alt="Axis & Allies 1942 board map"
            className="board-map-bg"
            draggable={false}
          />
          <div className="board-map-pixi" ref={hostRef} />
        </div>
      </div>
    </div>
  )
}
