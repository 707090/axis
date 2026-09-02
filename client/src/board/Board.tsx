import { useCallback, useEffect, useRef } from 'react'
import type { GameState, TerritoryId, UnitStacks } from '../api/types'
import {
  controlFill,
  describeTerritory,
  formatStack,
  powerName,
  ruleset,
} from './catalog'
import boardMap from '../assets/aa_1942_board.jpg'
import boardSvg from '../data/aa_1942.svg?raw'
import './Board.css'

type BoardProps = {
  state: GameState | null
  selectedId: TerritoryId | null
  onSelectTerritory: (id: TerritoryId | null) => void
}

type BoardTerritoryDetailProps = {
  state: GameState | null
  selectedId: TerritoryId | null
}

/** Strip XML prolog so browsers parse the SVG cleanly via innerHTML. */
const svgMarkup = boardSvg.replace(/^\s*<\?xml[^>]*>\s*/i, '')

/**
 * Drag territories to calibrate overlay alignment, then apply offsets with
 * `scripts/apply_board_offsets.py`. See that script for the full workflow.
 */
const TERRITORY_DRAG_CALIBRATION_ENABLED = false

type SvgPoint = [number, number]

type DragState = {
  territoryId: TerritoryId | 'overlay'
  pointerId: number
  startClientX: number
  startClientY: number
  originOffset: SvgPoint
}

const DRAG_CLICK_THRESHOLD_PX = 5

function clientDeltaToSvg(
  svg: SVGSVGElement,
  deltaX: number,
  deltaY: number,
): SvgPoint {
  const rect = svg.getBoundingClientRect()
  const viewBox = svg.viewBox.baseVal
  const scaleX = viewBox.width / rect.width
  const scaleY = viewBox.height / rect.height
  return [deltaX * scaleX, deltaY * scaleY]
}

function svgOffsetToClient(
  svg: SVGSVGElement,
  offset: SvgPoint,
): SvgPoint {
  const rect = svg.getBoundingClientRect()
  const viewBox = svg.viewBox.baseVal
  const scaleX = rect.width / viewBox.width
  const scaleY = rect.height / viewBox.height
  return [offset[0] * scaleX, offset[1] * scaleY]
}

function roundSvgPoint([x, y]: SvgPoint): SvgPoint {
  return [Math.round(x * 100) / 100, Math.round(y * 100) / 100]
}

function stacksFor(
  state: GameState | null,
  id: TerritoryId,
): UnitStacks {
  if (!state) return []
  return state.stacks[String(id)] ?? []
}

function territoryIdFromEventTarget(target: EventTarget | null): TerritoryId | null {
  let node: Element | null = target instanceof Element ? target : null
  while (node) {
    const raw = node.getAttribute('data-territory-id')
    if (raw !== null) {
      const id = Number(raw)
      return Number.isFinite(id) ? id : null
    }
    node = node.parentElement
  }
  return null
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

export function Board({ state, selectedId, onSelectTerritory }: BoardProps) {
  const hostRef = useRef<HTMLDivElement>(null)
  const scrollRef = useRef<HTMLDivElement>(null)
  const mapRef = useRef<HTMLDivElement>(null)
  const offsetsRef = useRef<Map<TerritoryId | 'overlay', SvgPoint>>(new Map())
  const dragRef = useRef<DragState | null>(null)
  const draggedRef = useRef(false)

  const logOffsets = useCallback(() => {
    const host = hostRef.current
    if (!host) return

    const offsets: Array<[TerritoryId | 'overlay', number, number]> = []
    const paths = host.querySelectorAll<SVGPathElement>('[data-territory-id]')
    paths.forEach((path) => {
      const id = Number(path.getAttribute('data-territory-id')) as TerritoryId
      const [dx, dy] = offsetsRef.current.get(id) ?? [0, 0]
      offsets.push([id, dx, dy])
    })

    const [overlayDx, overlayDy] = offsetsRef.current.get('overlay') ?? [0, 0]
    offsets.push(['overlay', overlayDx, overlayDy])
    console.log('offsets', JSON.stringify(offsets))
  }, [])

  const applyPathOffset = useCallback((path: SVGPathElement, offset: SvgPoint) => {
    const [dx, dy] = offset
    if (dx === 0 && dy === 0) {
      path.removeAttribute('transform')
      return
    }
    path.setAttribute('transform', `translate(${dx} ${dy})`)
  }, [])

  const applyOverlayOffset = useCallback((offset: SvgPoint) => {
    const host = hostRef.current
    if (!host) return
    const svg = host.querySelector('svg')
    if (!svg) return
    const [dx, dy] = svgOffsetToClient(svg, offset)
    host.style.transform = dx === 0 && dy === 0 ? '' : `translate(${dx}px, ${dy}px)`
  }, [])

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
    const paths = host.querySelectorAll<SVGPathElement>('[data-territory-id]')
    paths.forEach((path) => {
      const id = Number(path.getAttribute('data-territory-id'))
      const info = describeTerritory(id)
      const owner = state?.control[id] ?? null
      path.style.fill = controlFill(owner, info.kind)
      path.classList.toggle('selected', selectedId === id)
      path.setAttribute('data-kind', info.kind.toLowerCase())
      if (TERRITORY_DRAG_CALIBRATION_ENABLED) {
        applyPathOffset(path, offsetsRef.current.get(id) ?? [0, 0])
      }
    })
    if (TERRITORY_DRAG_CALIBRATION_ENABLED) {
      applyOverlayOffset(offsetsRef.current.get('overlay') ?? [0, 0])
    }
  }, [state, selectedId, applyPathOffset, applyOverlayOffset])

  useEffect(() => {
    if (!TERRITORY_DRAG_CALIBRATION_ENABLED) return

    const map = mapRef.current
    const host = hostRef.current
    if (!map || !host) return

    function svgElement(): SVGSVGElement | null {
      return host.querySelector('svg')
    }

    function pathForTerritory(id: TerritoryId): SVGPathElement | null {
      return host.querySelector<SVGPathElement>(
        `[data-territory-id="${id}"]`,
      )
    }

    function finishDrag(event: PointerEvent) {
      const drag = dragRef.current
      if (!drag || drag.pointerId !== event.pointerId) return

      map.classList.remove('board-map--dragging')
      if (map.hasPointerCapture(event.pointerId)) {
        map.releasePointerCapture(event.pointerId)
      }

      if (draggedRef.current) {
        logOffsets()
      } else if (drag.territoryId !== 'overlay') {
        onSelectTerritory(drag.territoryId)
      }

      dragRef.current = null
      draggedRef.current = false
    }

    function onPointerDown(event: PointerEvent) {
      if (event.button !== 0) return

      const territoryId = territoryIdFromEventTarget(event.target)
      const key: TerritoryId | 'overlay' = territoryId ?? 'overlay'
      const originOffset = offsetsRef.current.get(key) ?? [0, 0]

      dragRef.current = {
        territoryId: key,
        pointerId: event.pointerId,
        startClientX: event.clientX,
        startClientY: event.clientY,
        originOffset,
      }
      draggedRef.current = false
      map.setPointerCapture(event.pointerId)
    }

    function onPointerMove(event: PointerEvent) {
      const drag = dragRef.current
      if (!drag || drag.pointerId !== event.pointerId) return

      const deltaX = event.clientX - drag.startClientX
      const deltaY = event.clientY - drag.startClientY
      if (
        !draggedRef.current &&
        Math.hypot(deltaX, deltaY) < DRAG_CLICK_THRESHOLD_PX
      ) {
        return
      }

      const svg = svgElement()
      if (!svg) return

      draggedRef.current = true
      map.classList.add('board-map--dragging')

      const [deltaSvgX, deltaSvgY] = clientDeltaToSvg(svg, deltaX, deltaY)
      const nextOffset = roundSvgPoint([
        drag.originOffset[0] + deltaSvgX,
        drag.originOffset[1] + deltaSvgY,
      ])
      offsetsRef.current.set(drag.territoryId, nextOffset)

      if (drag.territoryId === 'overlay') {
        applyOverlayOffset(nextOffset)
      } else {
        const path = pathForTerritory(drag.territoryId)
        if (path) applyPathOffset(path, nextOffset)
      }

      logOffsets()
    }

    map.addEventListener('pointerdown', onPointerDown)
    map.addEventListener('pointermove', onPointerMove)
    map.addEventListener('pointerup', finishDrag)
    map.addEventListener('pointercancel', finishDrag)

    return () => {
      map.removeEventListener('pointerdown', onPointerDown)
      map.removeEventListener('pointermove', onPointerMove)
      map.removeEventListener('pointerup', finishDrag)
      map.removeEventListener('pointercancel', finishDrag)
    }
  }, [applyOverlayOffset, applyPathOffset, logOffsets, onSelectTerritory])

  function onMapClick(event: React.MouseEvent<HTMLDivElement>) {
    if (TERRITORY_DRAG_CALIBRATION_ENABLED) return
    const id = territoryIdFromEventTarget(event.target)
    if (id === null) return
    onSelectTerritory(id)
  }

  return (
    <div className="board">
      <div className="board-map-wrap" ref={scrollRef}>
        <div
          className={
            TERRITORY_DRAG_CALIBRATION_ENABLED
              ? 'board-map board-map--calibration'
              : 'board-map'
          }
          ref={mapRef}
          onClick={onMapClick}
        >
          <img
            src={boardMap}
            alt="Axis & Allies 1942 board map"
            className="board-map-bg"
          />
          <div
            ref={hostRef}
            className="board-map-svg"
            dangerouslySetInnerHTML={{ __html: svgMarkup }}
          />
        </div>
      </div>
    </div>
  )
}
