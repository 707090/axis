import { useEffect, useRef } from 'react'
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

  useEffect(() => {
    const el = scrollRef.current
    if (!el) return

    function onWheel(event: WheelEvent) {
      console.log("wheel event")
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
    })
  }, [state, selectedId])

  function onMapClick(event: React.MouseEvent<HTMLDivElement>) {
    const id = territoryIdFromEventTarget(event.target)
    if (id === null) return
    onSelectTerritory(id)
  }

  return (
    <div className="board">
      <div className="board-map-wrap" ref={scrollRef}>
        <div className="board-map" onClick={onMapClick}>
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
