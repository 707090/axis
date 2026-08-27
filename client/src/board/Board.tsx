import { useEffect, useMemo, useRef, useState } from 'react'
import type { GameStateIds, TerritoryId, UnitStacksIds } from '../api/types'
import {
  controlFill,
  describeTerritory,
  formatStack,
  powerName,
  ruleset,
} from './catalog'
import boardSvg from '../data/aa_1942.svg?raw'
import './Board.css'

type BoardProps = {
  state: GameStateIds | null
}

function stacksFor(
  state: GameStateIds | null,
  id: TerritoryId,
): UnitStacksIds {
  if (!state) return []
  return state.stacks[String(id)] ?? []
}

export function Board({ state }: BoardProps) {
  const hostRef = useRef<HTMLDivElement>(null)
  const [selectedId, setSelectedId] = useState<TerritoryId | null>(null)

  const svgHtml = useMemo(() => boardSvg, [])

  useEffect(() => {
    const host = hostRef.current
    if (!host) return
    const svg = host.querySelector('svg')
    if (!svg) return

    const onClick = (event: MouseEvent) => {
      const target = event.target
      if (!(target instanceof Element)) return
      const path = target.closest('[data-territory-id]')
      if (!path) return
      const raw = path.getAttribute('data-territory-id')
      if (raw === null) return
      const id = Number(raw)
      if (!Number.isFinite(id)) return
      setSelectedId(id)
    }

    svg.addEventListener('click', onClick)
    return () => svg.removeEventListener('click', onClick)
  }, [svgHtml])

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
  }, [state, selectedId, svgHtml])

  const selected = selectedId === null ? null : describeTerritory(selectedId)
  const selectedStacks =
    selectedId === null ? [] : stacksFor(state, selectedId)
  const selectedOwner =
    selectedId === null || !state ? null : (state.control[selectedId] ?? null)

  return (
    <div className="board">
      <div className="board-map-wrap">
        <div
          className="board-map"
          ref={hostRef}
          dangerouslySetInnerHTML={{ __html: svgHtml }}
        />
      </div>
      <aside className="board-detail">
        <h3>Territory</h3>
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
          <h4>Powers</h4>
          <ul>
            {ruleset.powers.map((power, id) => (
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
      </aside>
    </div>
  )
}
