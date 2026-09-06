import React, { useCallback, useEffect, useRef, useState } from 'react'
import boardMap from '../assets/aa_1942_board.jpg'
import './BoardEditor.css'

export type ClickLogEntry = {
  id: number
  x: number
  y: number
  time: string
}

type ViewTransform = {
  zoom: number
  pan: { x: number; y: number }
}

export function BoardEditor() {
  const viewportRef = useRef<HTMLDivElement>(null)
  const [clickLogs, setClickLogs] = useState<ClickLogEntry[]>([])
  const [lastCoord, setLastCoord] = useState<[number, number] | null>(null)

  // Combined atomic ViewTransform state
  const [transform, setTransform] = useState<ViewTransform>({
    zoom: 1.0,
    pan: { x: 0, y: 0 },
  })

  // Ref to hold current transform for event handlers without stale closures
  const transformRef = useRef<ViewTransform>(transform)
  transformRef.current = transform

  // Drag panning state refs
  const isPanningRef = useRef(false)
  const dragStartRef = useRef<{ x: number; y: number } | null>(null)
  const panStartRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 })
  const leftDownPosRef = useRef<{ x: number; y: number } | null>(null)

  // Smooth wheel zoom centered precisely on cursor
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

      // Smooth exponential zoom factor based on wheel delta
      const delta = -e.deltaY * 0.0025
      const rawFactor = Math.exp(delta)
      const clampedFactor = Math.min(Math.max(rawFactor, 0.75), 1.35)

      const newZoom = Math.min(Math.max(oldZoom * clampedFactor, 0.4), 12.0)
      const actualFactor = newZoom / oldZoom

      // Preserve point under cursor:
      // cursorX = newPanX + (cursorX - oldPanX) * actualFactor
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

  // Right-click pan handlers
  function handlePointerDown(e: React.PointerEvent<HTMLDivElement>) {
    if (e.button === 2) {
      // Right click -> start pan
      isPanningRef.current = true
      dragStartRef.current = { x: e.clientX, y: e.clientY }
      panStartRef.current = { ...transformRef.current.pan }
      e.currentTarget.setPointerCapture(e.pointerId)
    } else if (e.button === 0) {
      // Left click -> track press location for drag detection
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

  // Left-click map coordinate logger
  function handleCanvasClick(e: React.MouseEvent<HTMLDivElement>) {
    if (leftDownPosRef.current) {
      const dx = Math.abs(e.clientX - leftDownPosRef.current.x)
      const dy = Math.abs(e.clientY - leftDownPosRef.current.y)
      leftDownPosRef.current = null
      if (dx > 5 || dy > 5) return // Ignore click on drag release
    }

    const viewport = viewportRef.current
    if (!viewport) return

    const rect = viewport.getBoundingClientRect()
    const { zoom, pan } = transformRef.current

    // Calculate position in 1024x667 base image space
    const rawX = (e.clientX - rect.left - pan.x) / zoom
    const rawY = (e.clientY - rect.top - pan.y) / zoom

    // Bounds check
    if (rawX < 0 || rawX > 1024 || rawY < 0 || rawY > 667) {
      return
    }

    const x = Math.round(rawX * 100) / 100
    const y = Math.round(rawY * 100) / 100

    console.log('Board click:', [x, y], `(x: ${x}, y: ${y})`)

    setLastCoord([x, y])
    const newEntry: ClickLogEntry = {
      id: Date.now(),
      x,
      y,
      time: new Date().toLocaleTimeString(),
    }
    setClickLogs((prev) => [newEntry, ...prev.slice(0, 49)])
  }

  // Center-based zoom for toolbar buttons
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

  return (
    <div className="board-editor">
      <div className="board-editor-main">
        <div className="board-editor-toolbar">
          <div className="toolbar-left">
            <h2>Vector Board Editor — Step 1</h2>
            <div className="view-controls">
              <button
                type="button"
                className="tool-btn"
                onClick={() => handleStepZoom(1 / 1.25)}
                title="Zoom Out"
              >
                −
              </button>
              <span className="zoom-label">{Math.round(transform.zoom * 100)}%</span>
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
            {lastCoord ? (
              <div className="coord-badge">
                Last Click: <strong>[{lastCoord[0]}, {lastCoord[1]}]</strong>
              </div>
            ) : (
              <span className="muted">
                Scroll to zoom • Right-click drag to pan • Left click to log coords
              </span>
            )}
          </div>
        </div>

        <div
          ref={viewportRef}
          className="board-editor-viewport"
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
          </div>
        </div>
      </div>

      <aside className="board-editor-sidebar">
        <h3>Click Logs</h3>
        <p className="muted">
          Displaying recent clicks (also sent to browser console.log)
        </p>
        {clickLogs.length === 0 ? (
          <p className="muted empty-logs">No clicks recorded yet.</p>
        ) : (
          <ul className="log-list">
            {clickLogs.map((log) => (
              <li key={log.id} className="log-item">
                <span className="log-time">{log.time}</span>
                <code className="log-coord">[{log.x}, {log.y}]</code>
              </li>
            ))}
          </ul>
        )}
      </aside>
    </div>
  )
}
