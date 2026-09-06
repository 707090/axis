import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import boardMap from '../assets/aa_1942_board.jpg'
import {
  BOARD_HEIGHT,
  BOARD_WIDTH,
  DOT_HIT_RADIUS,
  type EditorMode,
  type IntersectionDot,
  type TerritoryDots,
} from './editorTypes'
import { TerritoryPanel } from './TerritoryPanel'
import './BoardEditor.css'

type ViewTransform = {
  zoom: number
  pan: { x: number; y: number }
}

function nextDotId(): string {
  return `dot-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`
}

function clientToBoard(
  clientX: number,
  clientY: number,
  viewport: HTMLDivElement,
  transform: ViewTransform,
): [number, number] | null {
  const rect = viewport.getBoundingClientRect()
  const rawX = (clientX - rect.left - transform.pan.x) / transform.zoom
  const rawY = (clientY - rect.top - transform.pan.y) / transform.zoom
  if (rawX < 0 || rawX > BOARD_WIDTH || rawY < 0 || rawY > BOARD_HEIGHT) {
    return null
  }
  return [Math.round(rawX * 100) / 100, Math.round(rawY * 100) / 100]
}

function findNearestDot(
  x: number,
  y: number,
  dots: IntersectionDot[],
  radius: number,
): IntersectionDot | null {
  let best: IntersectionDot | null = null
  let bestDist = radius
  for (const dot of dots) {
    const dist = Math.hypot(dot.x - x, dot.y - y)
    if (dist <= bestDist) {
      best = dot
      bestDist = dist
    }
  }
  return best
}

function removeDotFromAllTerritories(
  territoryDots: TerritoryDots,
  dotId: string,
): TerritoryDots {
  const next: TerritoryDots = {}
  for (const [key, ids] of Object.entries(territoryDots)) {
    const filtered = ids.filter((id) => id !== dotId)
    if (filtered.length > 0) {
      next[Number(key)] = filtered
    }
  }
  return next
}

function appendDotToTerritory(
  territoryDots: TerritoryDots,
  territoryId: number,
  dotId: string,
): TerritoryDots {
  const existing = territoryDots[territoryId] ?? []
  if (existing.includes(dotId)) return territoryDots
  return {
    ...territoryDots,
    [territoryId]: [...existing, dotId],
  }
}

export function BoardEditor() {
  const viewportRef = useRef<HTMLDivElement>(null)
  const [mode, setMode] = useState<EditorMode>('create')
  const [dots, setDots] = useState<IntersectionDot[]>([])
  const [selectedDotId, setSelectedDotId] = useState<string | null>(null)
  const [selectedTerritoryId, setSelectedTerritoryId] = useState(0)
  const [territoryDots, setTerritoryDots] = useState<TerritoryDots>({})

  const [transform, setTransform] = useState<ViewTransform>({
    zoom: 1.0,
    pan: { x: 0, y: 0 },
  })

  const transformRef = useRef<ViewTransform>(transform)
  transformRef.current = transform

  const modeRef = useRef<EditorMode>(mode)
  modeRef.current = mode

  const dotsRef = useRef<IntersectionDot[]>(dots)
  dotsRef.current = dots

  const selectedDotIdRef = useRef<string | null>(selectedDotId)
  selectedDotIdRef.current = selectedDotId

  const selectedTerritoryIdRef = useRef(selectedTerritoryId)
  selectedTerritoryIdRef.current = selectedTerritoryId

  const isPanningRef = useRef(false)
  const dragStartRef = useRef<{ x: number; y: number } | null>(null)
  const panStartRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 })
  const leftDownPosRef = useRef<{ x: number; y: number } | null>(null)

  const dotsById = useMemo(() => {
    const map = new Map<string, IntersectionDot>()
    for (const dot of dots) map.set(dot.id, dot)
    return map
  }, [dots])

  const activeTerritoryDotIds = territoryDots[selectedTerritoryId] ?? []
  const activeTerritoryDotSet = useMemo(
    () => new Set(activeTerritoryDotIds),
    [activeTerritoryDotIds],
  )

  const canAssignSelected =
    selectedDotId !== null && !activeTerritoryDotSet.has(selectedDotId)

  // Smooth wheel zoom centered on cursor
  useEffect(() => {
    const viewport = viewportRef.current
    if (!viewport) return

    function onWheel(e: WheelEvent) {
      e.preventDefault()

      const rect = viewport!.getBoundingClientRect()
      const cursorX = e.clientX - rect.left
      const cursorY = e.clientY - rect.top

      const current = transformRef.current
      const oldZoom = current.zoom

      const delta = -e.deltaY * 0.0025
      const rawFactor = Math.exp(delta)
      const clampedFactor = Math.min(Math.max(rawFactor, 0.75), 1.35)

      const newZoom = Math.min(Math.max(oldZoom * clampedFactor, 0.4), 12.0)
      const actualFactor = newZoom / oldZoom

      const newPanX = cursorX - (cursorX - current.pan.x) * actualFactor
      const newPanY = cursorY - (cursorY - current.pan.y) * actualFactor

      setTransform({
        zoom: newZoom,
        pan: { x: newPanX, y: newPanY },
      })
    }

    viewport.addEventListener('wheel', onWheel, { passive: false })
    return () => viewport.removeEventListener('wheel', onWheel)
  }, [])

  // Delete / Backspace removes the selected dot globally
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.key !== 'Delete' && e.key !== 'Backspace') return

      const target = e.target
      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement
      ) {
        return
      }

      const id = selectedDotIdRef.current
      if (!id) return

      e.preventDefault()
      setDots((prev) => prev.filter((d) => d.id !== id))
      setTerritoryDots((prev) => removeDotFromAllTerritories(prev, id))
      setSelectedDotId(null)
    }

    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [])

  function handlePointerDown(e: React.PointerEvent<HTMLDivElement>) {
    if (e.button === 2) {
      isPanningRef.current = true
      dragStartRef.current = { x: e.clientX, y: e.clientY }
      panStartRef.current = { ...transformRef.current.pan }
      e.currentTarget.setPointerCapture(e.pointerId)
    } else if (e.button === 0) {
      leftDownPosRef.current = { x: e.clientX, y: e.clientY }
    }
  }

  function handlePointerMove(e: React.PointerEvent<HTMLDivElement>) {
    if (isPanningRef.current && dragStartRef.current) {
      const dx = e.clientX - dragStartRef.current.x
      const dy = e.clientY - dragStartRef.current.y

      setTransform((prev) => ({
        ...prev,
        pan: {
          x: panStartRef.current.x + dx,
          y: panStartRef.current.y + dy,
        },
      }))
    }
  }

  function handlePointerUp(e: React.PointerEvent<HTMLDivElement>) {
    if (e.button === 2 && isPanningRef.current) {
      isPanningRef.current = false
      dragStartRef.current = null
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId)
      }
    }
  }

  function handleCanvasClick(e: React.MouseEvent<HTMLDivElement>) {
    if (leftDownPosRef.current) {
      const dx = Math.abs(e.clientX - leftDownPosRef.current.x)
      const dy = Math.abs(e.clientY - leftDownPosRef.current.y)
      leftDownPosRef.current = null
      if (dx > 5 || dy > 5) return
    }

    const viewport = viewportRef.current
    if (!viewport) return

    const coords = clientToBoard(
      e.clientX,
      e.clientY,
      viewport,
      transformRef.current,
    )
    if (!coords) return

    const [x, y] = coords
    const currentMode = modeRef.current

    if (currentMode === 'create') {
      const newDot: IntersectionDot = { id: nextDotId(), x, y }
      const territoryId = selectedTerritoryIdRef.current
      setDots((prev) => [...prev, newDot])
      setTerritoryDots((prev) =>
        appendDotToTerritory(prev, territoryId, newDot.id),
      )
      setSelectedDotId(newDot.id)
      console.log('Dot created for territory', territoryId, newDot)
      return
    }

    const hit = findNearestDot(x, y, dotsRef.current, DOT_HIT_RADIUS)
    setSelectedDotId(hit?.id ?? null)
    if (hit) {
      console.log('Dot selected:', hit)
    }
  }

  const handleAssignSelectedDot = useCallback(() => {
    if (!selectedDotId) return
    setTerritoryDots((prev) =>
      appendDotToTerritory(prev, selectedTerritoryId, selectedDotId),
    )
  }, [selectedDotId, selectedTerritoryId])

  const handleRemoveDotFromTerritory = useCallback(
    (dotId: string) => {
      setTerritoryDots((prev) => {
        const existing = prev[selectedTerritoryId] ?? []
        const filtered = existing.filter((id) => id !== dotId)
        const next = { ...prev }
        if (filtered.length === 0) {
          delete next[selectedTerritoryId]
        } else {
          next[selectedTerritoryId] = filtered
        }
        return next
      })
    },
    [selectedTerritoryId],
  )

  const handleMoveDot = useCallback(
    (dotId: string, direction: -1 | 1) => {
      setTerritoryDots((prev) => {
        const existing = [...(prev[selectedTerritoryId] ?? [])]
        const index = existing.indexOf(dotId)
        if (index < 0) return prev
        const target = index + direction
        if (target < 0 || target >= existing.length) return prev
        ;[existing[index], existing[target]] = [
          existing[target],
          existing[index],
        ]
        return { ...prev, [selectedTerritoryId]: existing }
      })
    },
    [selectedTerritoryId],
  )

  const handleStepZoom = useCallback((factor: number) => {
    const viewport = viewportRef.current
    if (!viewport) return

    const rect = viewport.getBoundingClientRect()
    const cursorX = rect.width / 2
    const cursorY = rect.height / 2

    const current = transformRef.current
    const oldZoom = current.zoom

    const newZoom = Math.min(Math.max(oldZoom * factor, 0.4), 12.0)
    const actualFactor = newZoom / oldZoom

    const newPanX = cursorX - (cursorX - current.pan.x) * actualFactor
    const newPanY = cursorY - (cursorY - current.pan.y) * actualFactor

    setTransform({
      zoom: newZoom,
      pan: { x: newPanX, y: newPanY },
    })
  }, [])

  const handleResetView = useCallback(() => {
    setTransform({ zoom: 1.0, pan: { x: 0, y: 0 } })
  }, [])

  const selectedDot = selectedDotId
    ? (dots.find((d) => d.id === selectedDotId) ?? null)
    : null

  return (
    <div className="board-editor">
      <div className="board-editor-main">
        <div className="board-editor-toolbar">
          <div className="toolbar-left">
            <h2>Vector Board Editor — Step 3</h2>
            <div className="mode-controls" role="group" aria-label="Editor mode">
              <button
                type="button"
                className={
                  mode === 'create' ? 'mode-btn mode-btn--active' : 'mode-btn'
                }
                onClick={() => setMode('create')}
              >
                Create
              </button>
              <button
                type="button"
                className={
                  mode === 'select' ? 'mode-btn mode-btn--active' : 'mode-btn'
                }
                onClick={() => setMode('select')}
              >
                Select
              </button>
            </div>
            <div className="view-controls">
              <button
                type="button"
                className="tool-btn"
                onClick={() => handleStepZoom(1 / 1.25)}
                title="Zoom Out"
              >
                −
              </button>
              <span className="zoom-label">
                {Math.round(transform.zoom * 100)}%
              </span>
              <button
                type="button"
                className="tool-btn"
                onClick={() => handleStepZoom(1.25)}
                title="Zoom In"
              >
                +
              </button>
              <button
                type="button"
                className="tool-btn reset-btn"
                onClick={handleResetView}
                title="Reset View"
              >
                Reset View
              </button>
            </div>
          </div>

          <div className="toolbar-right">
            {selectedDot ? (
              <div className="coord-badge">
                Selected:{' '}
                <strong>
                  [{selectedDot.x}, {selectedDot.y}]
                </strong>
              </div>
            ) : (
              <span className="muted">
                {mode === 'create'
                  ? 'Create mode appends dots to the active territory'
                  : 'Select a dot, then Assign to add it to the territory'}
              </span>
            )}
          </div>
        </div>

        <div
          ref={viewportRef}
          className={
            mode === 'select'
              ? 'board-editor-viewport board-editor-viewport--select'
              : 'board-editor-viewport'
          }
          onContextMenu={(e) => e.preventDefault()}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
        >
          <div
            className="board-editor-canvas"
            style={{
              transform: `translate(${transform.pan.x}px, ${transform.pan.y}px) scale(${transform.zoom})`,
              transformOrigin: '0 0',
            }}
            onClick={handleCanvasClick}
          >
            <img
              src={boardMap}
              alt="Axis & Allies 1942 Board Map"
              className="board-editor-bg"
              draggable={false}
            />
            <svg
              className="board-editor-overlay"
              viewBox={`0 0 ${BOARD_WIDTH} ${BOARD_HEIGHT}`}
              width={BOARD_WIDTH}
              height={BOARD_HEIGHT}
              aria-hidden
            >
              {dots.map((dot) => {
                const selected = dot.id === selectedDotId
                const inTerritory = activeTerritoryDotSet.has(dot.id)
                const orderIndex = inTerritory
                  ? activeTerritoryDotIds.indexOf(dot.id)
                  : -1
                let className = 'editor-dot'
                if (selected) className += ' editor-dot--selected'
                else if (inTerritory) className += ' editor-dot--territory'
                return (
                  <g key={dot.id}>
                    <circle
                      className={className}
                      cx={dot.x}
                      cy={dot.y}
                      r={selected ? 4.5 : inTerritory ? 4 : 3.5}
                    />
                    {orderIndex >= 0 ? (
                      <text
                        className="editor-dot-label"
                        x={dot.x + 6}
                        y={dot.y - 6}
                      >
                        {orderIndex + 1}
                      </text>
                    ) : null}
                  </g>
                )
              })}
            </svg>
          </div>
        </div>
      </div>

      <aside className="board-editor-sidebar">
        <TerritoryPanel
          selectedTerritoryId={selectedTerritoryId}
          onSelectTerritory={setSelectedTerritoryId}
          territoryDotIds={activeTerritoryDotIds}
          dotsById={dotsById}
          selectedDotId={selectedDotId}
          onSelectDot={(id) => {
            setSelectedDotId(id)
            setMode('select')
          }}
          onAssignSelectedDot={handleAssignSelectedDot}
          onRemoveDotFromTerritory={handleRemoveDotFromTerritory}
          onMoveDot={handleMoveDot}
          canAssignSelected={canAssignSelected}
        />

        <div className="sidebar-divider" />

        <h3>All dots ({dots.length})</h3>
        <p className="muted">
          Delete removes a map dot from every territory.
        </p>
        {dots.length === 0 ? (
          <p className="muted empty-logs">No dots yet.</p>
        ) : (
          <ul className="log-list">
            {[...dots].reverse().map((dot) => (
              <li
                key={dot.id}
                className={
                  dot.id === selectedDotId
                    ? 'log-item log-item--selected'
                    : 'log-item'
                }
              >
                <button
                  type="button"
                  className="log-item-btn"
                  onClick={() => {
                    setSelectedDotId(dot.id)
                    setMode('select')
                  }}
                >
                  <code className="log-coord">
                    [{dot.x}, {dot.y}]
                  </code>
                  {activeTerritoryDotSet.has(dot.id) ? (
                    <span className="dot-badge">T</span>
                  ) : null}
                </button>
              </li>
            ))}
          </ul>
        )}
      </aside>
    </div>
  )
}
