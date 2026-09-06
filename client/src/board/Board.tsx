import { useEffect, useRef } from 'react'
import { Application, type Container } from 'pixi.js'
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
  parseTerritoryPaths,
  syncTerritoryFills,
  type TerritoryGraphic,
} from './pixiTerritories'
import {
  buildTerritoryOutlines,
  mergeTerritoryPaths,
} from './territoryOutlines'
import { buildTokenLayer, syncTokenLayer } from './pixiTokens'
import boardMap from '../assets/aa_1942_board.jpg'
import borderSections from '../data/aa_1942_border_sections.json'
import boardSvg from '../data/aa_1942.svg?raw'
import './Board.css'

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
  const scrollRef = useRef<HTMLDivElement>(null)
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

  useEffect(() => {
    const el = scrollRef.current
    if (!el) return

    function onWheel(event: WheelEvent) {
      if (el.scrollWidth <= el.clientWidth) return
      if (Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return
      event.preventDefault()
      el.scrollLeft += event.deltaY
    }

    el.addEventListener('wheel', onWheel, { passive: false })
    return () => el.removeEventListener('wheel', onWheel)
  }, [])

  useEffect(() => {
    const host = hostRef.current
    if (!host) return

    let cancelled = false
    let resizeObserver: ResizeObserver | null = null
    let removeContextMenu: (() => void) | null = null

    const runtime: BoardRuntime = {
      app: new Application(),
      graphics: [],
      tokenLayer: null,
      hoveredId: null,
      selectedId: selectedRef.current,
      selectedStack: selectedStackRef.current,
      queuedKeys: queuedKeysRef.current,
      state: stateRef.current,
      ready: false,
      paintFills() {
        if (!this.ready) return
        syncTerritoryFills(
          this.graphics,
          this.state,
          this.selectedId,
          this.hoveredId,
        )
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
            onQueueMoveTo: (id) => onQueueMoveToRef.current(id),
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

      const territoryPaths = mergeTerritoryPaths(
        parseTerritoryPaths(boardSvg),
        buildTerritoryOutlines(borderSections),
      )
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
        (id) => onQueueMoveToRef.current(id),
      )
      runtime.graphics = graphics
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
      runtime.app.canvas.addEventListener('contextmenu', onContextMenu)
      removeContextMenu = () =>
        runtime.app.canvas.removeEventListener('contextmenu', onContextMenu)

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
      removeContextMenu?.()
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
      <div className="board-map-wrap" ref={scrollRef}>
        <div className="board-map">
          <img
            src={boardMap}
            alt="Axis & Allies 1942 board map"
            className="board-map-bg"
          />
          <div className="board-map-pixi" ref={hostRef} />
        </div>
      </div>
    </div>
  )
}
