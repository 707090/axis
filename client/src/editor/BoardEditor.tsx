import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import boardMap from '../assets/aa_1942_board.jpg'
import {
  BOARD_HEIGHT,
  BOARD_WIDTH,
  BORDER_STROKE_WIDTH,
  BORDER_STROKE_WIDTH_DRAFT,
  BORDER_STROKE_WIDTH_SELECTED,
  DEFAULT_VIEW_BOX,
  HITZONE_STROKE_WIDTH,
  DOT_HIT_RADIUS,
  DOT_LABEL_FONT_SIZE,
  DOT_LABEL_OFFSET,
  DOT_RADIUS_DEFAULT,
  DOT_RADIUS_EMPHASIS,
  DOT_RADIUS_ORTHO_GHOST,
  DOT_RADIUS_TERRITORY,
  DOT_RADIUS_WAYPOINT,
  EDITOR_STORAGE_KEY,
  EMPTY_PATH_DRAFT,
  type BorderSection,
  type EditorExportPayload,
  type EditorMode,
  type EditorTerritoryRef,
  type IntersectionDot,
  type PathDraft,
  type Point2,
  type TerritoryDots,
  type TerritoryHitzones,
} from './editorTypes'
import { PathPanel } from './PathPanel'
import {
  buildBorderSection,
  closedRingTerritoryIds,
  arePathNeighbors,
  draftFromBorderSection,
  draftMatchesEndpoints,
  findSectionByEndpoints,
  nextSectionId,
  normalizeTerritoryDots,
  normalizeTerritoryHitzones,
  pointsToCubicPath,
  territoriesSharingDots,
  territoryHasClosedRing,
} from './pathUtils'
import { TerritoryPanel } from './TerritoryPanel'
import { territoryOptions } from './territoryOptions'
import { FeatureBoot } from '../boot'
import { GameConfig } from '../game/board/gameConfig'
import { createEngineQueries, type EngineQueries } from '../game/engine'
import { appPath } from '../routes'
import {
  listEditorConfigs,
  loadEditorConfig,
  type EditorConfigSummary,
} from './editorConfigs'
import './BoardEditor.css'

type ViewTransform = {
  zoom: number
  pan: { x: number; y: number }
}

const MIN_ZOOM = 0.25
const MAX_ZOOM = 12

/** Scale the board to fill the viewport on one axis (contain) and center it. */
function fitBoardToViewport(width: number, height: number): ViewTransform {
  if (width <= 0 || height <= 0) {
    return { zoom: 1, pan: { x: 0, y: 0 } }
  }
  const zoom = Math.min(width / BOARD_WIDTH, height / BOARD_HEIGHT)
  return {
    zoom,
    pan: {
      x: (width - BOARD_WIDTH * zoom) / 2,
      y: (height - BOARD_HEIGHT * zoom) / 2,
    },
  }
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

/** Snap mouse point to horizontal or vertical from an anchor (closer axis wins). */
type OrthoAxis = 'horizontal' | 'vertical'

function snapOrthogonal(
  anchorX: number,
  anchorY: number,
  mouseX: number,
  mouseY: number,
): { point: Point2; axis: OrthoAxis } {
  const dx = Math.abs(mouseX - anchorX)
  const dy = Math.abs(mouseY - anchorY)
  if (dx >= dy) {
    // Closer to horizontal → lock Y
    return {
      point: [Math.round(mouseX * 100) / 100, anchorY],
      axis: 'horizontal',
    }
  }
  // Closer to vertical → lock X
  return {
    point: [anchorX, Math.round(mouseY * 100) / 100],
    axis: 'vertical',
  }
}

/** Complete a square corner: lock one axis to the anchor, take the other from `other`. */
function squareCornerFromDot(
  anchor: IntersectionDot,
  other: IntersectionDot,
  axis: OrthoAxis,
): Point2 {
  if (axis === 'horizontal') {
    // Left-right mode: keep anchor Y, use other X
    return [other.x, anchor.y]
  }
  // Up-down mode: keep anchor X, use other Y
  return [anchor.x, other.y]
}

function removeDotFromAllTerritories(
  territoryDots: TerritoryDots,
  dotId: string,
): TerritoryDots {
  const next: TerritoryDots = {}
  for (const [key, rings] of Object.entries(territoryDots)) {
    const filtered = rings
      .map((ring) => ring.filter((id) => id !== dotId))
      .filter((ring) => ring.length > 0)
    if (filtered.length > 0) next[Number(key)] = filtered
  }
  return next
}

function appendDotToTerritory(
  territoryDots: TerritoryDots,
  territoryId: number,
  dotId: string,
  ringIndex = 0,
): TerritoryDots {
  const rings = (territoryDots[territoryId] ?? []).map((ring) => [...ring])
  if (rings.some((ring) => ring.includes(dotId))) return territoryDots
  while (rings.length <= ringIndex) rings.push([])
  rings[ringIndex] = [...(rings[ringIndex] ?? []), dotId]
  return { ...territoryDots, [territoryId]: rings }
}

const CONFIG_SELECTION_KEY = 'axis-board-editor-config'

/** 1942 keeps the original key so existing authored paths stay attached to it. */
function editorStorageKey(configId: string): string {
  return configId === '1942' ? EDITOR_STORAGE_KEY : `${EDITOR_STORAGE_KEY}:${configId}`
}

function loadStoredEditor(configId: string): Partial<EditorExportPayload> | null {
  try {
    const raw = localStorage.getItem(editorStorageKey(configId))
    if (!raw) return null
    return JSON.parse(raw) as EditorExportPayload
  } catch {
    return null
  }
}

function initialConfigId(choices: readonly EditorConfigSummary[]): string {
  const saved = localStorage.getItem(CONFIG_SELECTION_KEY)
  if (saved && choices.some((choice) => choice.id === saved)) return saved
  return choices.find((choice) => choice.id === '1942')?.id ?? choices[0]!.id
}

export function BoardEditor() {
  // Match SeatApp: fixed .app-fill must not leave the document free to rubber-band.
  useEffect(() => {
    document.documentElement.classList.add('no-page-scroll')
    return () => document.documentElement.classList.remove('no-page-scroll')
  }, [])

  return (
    <FeatureBoot>
      <div className="app-fill">
        <BoardEditorBoot />
      </div>
    </FeatureBoot>
  )
}

function BoardEditorBoot() {
  const [choices, setChoices] = useState<EditorConfigSummary[] | null>(null)
  const [configId, setConfigId] = useState<string | null>(null)
  const [gameConfig, setGameConfig] = useState<GameConfig | null>(null)
  const [queries, setQueries] = useState<EngineQueries | null>(null)
  const [configError, setConfigError] = useState<string | null>(null)

  useEffect(() => {
    let cancelled = false
    void listEditorConfigs()
      .then((listed) => {
        if (cancelled) return
        if (listed.length === 0) {
          setChoices([])
          setConfigError('No game configs on this server.')
          return
        }
        setChoices(listed)
        setConfigId(initialConfigId(listed))
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setChoices([])
          setConfigError(err instanceof Error ? err.message : String(err))
        }
      })
    return () => {
      cancelled = true
    }
  }, [])

  useEffect(() => {
    if (!configId || !choices) return
    const choice = choices.find((entry) => entry.id === configId)
    if (!choice) return
    let cancelled = false
    setGameConfig(null)
    setQueries(null)
    setConfigError(null)
    localStorage.setItem(CONFIG_SELECTION_KEY, configId)
    void (async () => {
      try {
        const doc = await loadEditorConfig(configId)
        // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
        const loaded = GameConfig.fromDocument(doc.config, 'en')
        if (cancelled) return
        const engineQueries = createEngineQueries(loaded.document)
        setGameConfig(loaded)
        setQueries(engineQueries)
      } catch (err: unknown) {
        if (!cancelled) setConfigError(err instanceof Error ? err.message : String(err))
      }
    })()
    return () => {
      cancelled = true
    }
  }, [configId, choices])

  const header = (
    <header className="board-editor-shell-header">
      <div className="board-editor-shell-heading">
        <h1>Board editor</h1>
        {choices && choices.length > 0 && configId ? (
          <label className="board-editor-config">
            <span>Game config</span>
            <select
              value={configId}
              aria-label="Game config"
              onChange={(event) => setConfigId(event.target.value)}
            >
              {choices.map((choice) => (
                <option key={choice.id} value={choice.id}>
                  {choice.name}
                </option>
              ))}
            </select>
          </label>
        ) : null}
      </div>
      <a href={appPath('/')}>Home</a>
    </header>
  )

  let body: React.ReactNode
  if (!choices || (configId && !gameConfig && !configError)) {
    body = <p className="boot-status">Loading…</p>
  } else if (configError) {
    body = <p className="boot-status boot-error">{configError}</p>
  } else if (gameConfig && queries && configId) {
    // `queries` is retained so the editor owns a WasmQueries for this config (no singleton).
    void queries
    body = <BoardEditorInner key={configId} configId={configId} gameConfig={gameConfig} />
  } else {
    body = <p className="boot-status">Loading…</p>
  }

  return (
    <div className="board-editor-shell">
      {header}
      {body}
    </div>
  )
}

function BoardEditorInner({
  configId,
  gameConfig,
}: {
  configId: string
  gameConfig: GameConfig
}) {
  const stored = useMemo(() => loadStoredEditor(configId), [configId])
  const options = useMemo(() => territoryOptions(gameConfig), [gameConfig])

  const viewportRef = useRef<HTMLDivElement>(null)
  const [mode, setMode] = useState<EditorMode>('create')
  const [dots, setDots] = useState<IntersectionDot[]>(() => stored?.dots ?? [])
  const [selectedDotId, setSelectedDotId] = useState<string | null>(null)
  const [selectedTerritoryId, setSelectedTerritoryId] = useState(
    () => territoryOptions(gameConfig)[0]?.id ?? 0,
  )
  /** Which ring of the selected territory receives new/edited dots. */
  const [activeRingIndex, setActiveRingIndex] = useState(0)
  const [territoryDots, setTerritoryDots] = useState<TerritoryDots>(
    () => normalizeTerritoryDots(stored?.territoryDots ?? {}),
  )
  const [borderSections, setBorderSections] = useState<
    Record<string, BorderSection>
  >(() => stored?.borderSections ?? {})
  const [labels, setLabels] = useState<Point2[]>(() =>
    Array.isArray(stored?.labels) ? stored.labels : [],
  )
  const [hitzones, setHitzones] = useState<TerritoryHitzones>(() =>
    normalizeTerritoryHitzones(stored?.hitzones ?? {}),
  )
  /** Non-null while placing a freeform hitzone (waypoints in source space). */
  const [hitzoneDraft, setHitzoneDraft] = useState<Point2[] | null>(null)
  const [viewBox, setViewBox] = useState(
    () => stored?.view_box ?? DEFAULT_VIEW_BOX,
  )
  const [pendingLabelPlacement, setPendingLabelPlacement] = useState(false)
  const [pathDraft, setPathDraft] = useState<PathDraft>(EMPTY_PATH_DRAFT)
  const [selectedPathId, setSelectedPathId] = useState<string | null>(null)
  /** Shift-ortho snap preview while placing dots in Create mode. */
  const [orthoPreview, setOrthoPreview] = useState<Point2 | null>(null)
  const orthoAxisRef = useRef<OrthoAxis | null>(null)

  const [transform, setTransform] = useState<ViewTransform>({
    zoom: 1.0,
    pan: { x: 0, y: 0 },
  })

  const transformRef = useRef<ViewTransform>(transform)
  transformRef.current = transform

  // Fit the board to the viewport on first layout (contain + center).
  useLayoutEffect(() => {
    const viewport = viewportRef.current
    if (!viewport) return

    const applyFit = () => {
      const { width, height } = viewport.getBoundingClientRect()
      if (width <= 0 || height <= 0) return false
      setTransform(fitBoardToViewport(width, height))
      return true
    }

    if (applyFit()) return

    const observer = new ResizeObserver(() => {
      if (applyFit()) observer.disconnect()
    })
    observer.observe(viewport)
    return () => observer.disconnect()
  }, [])

  const modeRef = useRef<EditorMode>(mode)
  modeRef.current = mode

  const dotsRef = useRef<IntersectionDot[]>(dots)
  dotsRef.current = dots

  const selectedDotIdRef = useRef<string | null>(selectedDotId)
  selectedDotIdRef.current = selectedDotId

  const selectedTerritoryIdRef = useRef(selectedTerritoryId)
  selectedTerritoryIdRef.current = selectedTerritoryId

  const activeRingIndexRef = useRef(activeRingIndex)
  activeRingIndexRef.current = activeRingIndex

  const pathDraftRef = useRef(pathDraft)
  pathDraftRef.current = pathDraft

  const borderSectionsRef = useRef(borderSections)
  borderSectionsRef.current = borderSections

  const territoryDotsRef = useRef(territoryDots)
  territoryDotsRef.current = territoryDots

  const selectedPathIdRef = useRef(selectedPathId)
  selectedPathIdRef.current = selectedPathId

  const pendingLabelPlacementRef = useRef(pendingLabelPlacement)
  pendingLabelPlacementRef.current = pendingLabelPlacement

  const hitzoneDraftRef = useRef(hitzoneDraft)
  hitzoneDraftRef.current = hitzoneDraft

  const isPanningRef = useRef(false)
  const dragStartRef = useRef<{ x: number; y: number } | null>(null)
  const panStartRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 })
  const leftDownPosRef = useRef<{ x: number; y: number } | null>(null)

  const dotsById = useMemo(() => {
    const map = new Map<string, IntersectionDot>()
    for (const dot of dots) map.set(dot.id, dot)
    return map
  }, [dots])

  const activeTerritoryRings = territoryDots[selectedTerritoryId] ?? []
  const clampedRingIndex =
    activeTerritoryRings.length === 0
      ? 0
      : Math.min(activeRingIndex, activeTerritoryRings.length - 1)
  useEffect(() => {
    if (clampedRingIndex !== activeRingIndex) setActiveRingIndex(clampedRingIndex)
  }, [clampedRingIndex, activeRingIndex])
  const activeTerritoryDotIds = activeTerritoryRings[clampedRingIndex] ?? []
  const activeTerritoryDotSet = useMemo(
    () => new Set(activeTerritoryRings.flat()),
    [activeTerritoryRings],
  )

  const canAssignSelected =
    selectedDotId !== null && !activeTerritoryDotSet.has(selectedDotId)

  const borderSectionList = useMemo(
    () => Object.values(borderSections).sort((a, b) => a.id.localeCompare(b.id)),
    [borderSections],
  )

  const closedRings = useMemo(
    () => closedRingTerritoryIds(territoryDots, borderSectionList),
    [territoryDots, borderSectionList],
  )
  const activeRingClosed = useMemo(
    () =>
      territoryHasClosedRing(
        selectedTerritoryId,
        activeTerritoryDotIds,
        borderSectionList,
      ),
    [selectedTerritoryId, activeTerritoryDotIds, borderSectionList],
  )

  const draftPathD = useMemo(() => {
    const { startDotId, endDotId, waypoints } = pathDraft
    if (!startDotId) return null
    const start = dotsById.get(startDotId)
    if (!start) return null
    const points: Point2[] = [[start.x, start.y]]
    for (const wp of waypoints) points.push(wp)
    if (endDotId) {
      const end = dotsById.get(endDotId)
      if (end) points.push([end.x, end.y])
    }
    if (points.length < 2) return null
    return pointsToCubicPath(points)
  }, [pathDraft, dotsById])

  const territoriesAreNeighbors =
    pathDraft.territory1 !== null &&
    pathDraft.territory2 !== null &&
    arePathNeighbors(gameConfig, pathDraft.territory1, pathDraft.territory2)

  const canFinishPath =
    pathDraft.startDotId !== null &&
    pathDraft.endDotId !== null &&
    pathDraft.territory1 !== null &&
    pathDraft.territory2 !== null &&
    pathDraft.territory1 !== pathDraft.territory2 &&
    territoriesAreNeighbors

  // Persist editor state
  useEffect(() => {
    const payload: EditorExportPayload = {
      version: 1,
      view_box: viewBox,
      dots,
      territoryDots,
      borderSections,
      labels,
      hitzones,
    }
    localStorage.setItem(editorStorageKey(configId), JSON.stringify(payload))
  }, [configId, dots, territoryDots, borderSections, labels, hitzones, viewBox])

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

      const newZoom = Math.min(Math.max(oldZoom * clampedFactor, MIN_ZOOM), MAX_ZOOM)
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

  const finishPathDraft = useCallback(() => {
    const draft = pathDraftRef.current
    if (
      !draft.startDotId ||
      !draft.endDotId ||
      draft.territory1 === null ||
      draft.territory2 === null ||
      draft.territory1 === draft.territory2 ||
      !arePathNeighbors(gameConfig, draft.territory1, draft.territory2)
    ) {
      return
    }

    const start = dotsRef.current.find((d) => d.id === draft.startDotId)
    const end = dotsRef.current.find((d) => d.id === draft.endDotId)
    if (!start || !end) return

    const existing = draft.editingPathId
      ? borderSectionsRef.current[draft.editingPathId]
      : undefined

    let sectionId: number
    if (existing) {
      const samePair =
        (existing.territory1 === draft.territory1 &&
          existing.territory2 === draft.territory2) ||
        (existing.territory1 === draft.territory2 &&
          existing.territory2 === draft.territory1)
      if (samePair) {
        sectionId = existing.sectionId
      } else {
        const withoutCurrent = { ...borderSectionsRef.current }
        delete withoutCurrent[existing.id]
        sectionId = nextSectionId(
          withoutCurrent,
          draft.territory1,
          draft.territory2,
        )
      }
    } else {
      sectionId = nextSectionId(
        borderSectionsRef.current,
        draft.territory1,
        draft.territory2,
      )
    }

    const section = buildBorderSection({
      territory1: draft.territory1,
      territory2: draft.territory2,
      sectionId,
      startDotId: draft.startDotId,
      endDotId: draft.endDotId,
      start: [start.x, start.y],
      end: [end.x, end.y],
      waypoints: draft.waypoints,
    })

    setBorderSections((prev) => {
      const next = { ...prev }
      if (draft.editingPathId && draft.editingPathId !== section.id) {
        delete next[draft.editingPathId]
      }
      next[section.id] = section
      return next
    })
    setSelectedPathId(section.id)
    setPathDraft(EMPTY_PATH_DRAFT)
    console.log(
      draft.editingPathId ? 'Border section updated:' : 'Border section created:',
      section.id,
      section,
    )
  }, [gameConfig])

  const cancelPathDraft = useCallback(() => {
    setPathDraft(EMPTY_PATH_DRAFT)
  }, [])

  // Keyboard: path draft controls + delete selected
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const target = e.target
      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement
      ) {
        return
      }

      if (modeRef.current === 'path') {
        if (e.key === 'Enter') {
          e.preventDefault()
          finishPathDraft()
          return
        }
        if (e.key === 'Escape') {
          e.preventDefault()
          cancelPathDraft()
          return
        }
        if (e.key === 'Backspace' || e.key === 'Delete') {
          const draft = pathDraftRef.current
          if (draft.waypoints.length > 0) {
            e.preventDefault()
            setPathDraft((prev) => ({
              ...prev,
              waypoints: prev.waypoints.slice(0, -1),
            }))
            return
          }
          if (draft.endDotId) {
            e.preventDefault()
            setPathDraft((prev) => ({
              ...prev,
              endDotId: null,
              waypoints: [],
              territory1: null,
              territory2: null,
              editingPathId: null,
            }))
            setSelectedPathId(null)
            return
          }
          if (draft.startDotId) {
            e.preventDefault()
            setPathDraft(EMPTY_PATH_DRAFT)
            return
          }
          const pathId = selectedPathIdRef.current
          if (pathId) {
            e.preventDefault()
            setBorderSections((prev) => {
              const next = { ...prev }
              delete next[pathId]
              return next
            })
            setSelectedPathId(null)
          }
          return
        }
      }

      if (e.key === 'Escape' && pendingLabelPlacementRef.current) {
        e.preventDefault()
        setPendingLabelPlacement(false)
        return
      }

      if (hitzoneDraftRef.current !== null) {
        if (e.key === 'Escape') {
          e.preventDefault()
          setHitzoneDraft(null)
          return
        }
        if (e.key === 'Enter') {
          const draft = hitzoneDraftRef.current
          if (!draft || draft.length < 3) return
          e.preventDefault()
          const closed = [...draft, draft[0]!] as Point2[]
          const d = `${pointsToCubicPath(closed)} Z`
          const territoryId = selectedTerritoryIdRef.current
          setHitzones((prev) => ({ ...prev, [territoryId]: d }))
          setHitzoneDraft(null)
          return
        }
      }

      if (e.key !== 'Delete' && e.key !== 'Backspace') return

      if (selectedPathIdRef.current && modeRef.current !== 'path') {
        const pathId = selectedPathIdRef.current
        e.preventDefault()
        setBorderSections((prev) => {
          const next = { ...prev }
          delete next[pathId]
          return next
        })
        setSelectedPathId(null)
        return
      }

      const id = selectedDotIdRef.current
      if (!id) return

      e.preventDefault()
      setDots((prev) => prev.filter((d) => d.id !== id))
      setTerritoryDots((prev) => removeDotFromAllTerritories(prev, id))
      setBorderSections((prev) => {
        const next: Record<string, BorderSection> = {}
        for (const [key, section] of Object.entries(prev)) {
          if (section.startDotId === id || section.endDotId === id) continue
          next[key] = section
        }
        return next
      })
      setSelectedDotId(null)
      setPathDraft((prev) => {
        if (prev.startDotId === id || prev.endDotId === id) {
          return EMPTY_PATH_DRAFT
        }
        return prev
      })
    }

    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [cancelPathDraft, finishPathDraft])

  function placeCreateDot(x: number, y: number) {
    const newDot: IntersectionDot = { id: nextDotId(), x, y }
    const territoryId = selectedTerritoryIdRef.current
    const ringIndex = activeRingIndexRef.current
    setDots((prev) => [...prev, newDot])
    setTerritoryDots((prev) =>
      appendDotToTerritory(prev, territoryId, newDot.id, ringIndex),
    )
    setSelectedDotId(newDot.id)
    setOrthoPreview(null)
    orthoAxisRef.current = null
  }

  function handlePointerDown(e: React.PointerEvent<HTMLDivElement>) {
    if (e.button === 2) {
      // Shift+right-click another dot in Create mode → square corner
      if (modeRef.current === 'create' && e.shiftKey) {
        const viewport = viewportRef.current
        const anchorId = selectedDotIdRef.current
        if (viewport && anchorId) {
          const coords = clientToBoard(
            e.clientX,
            e.clientY,
            viewport,
            transformRef.current,
          )
          const anchor = dotsRef.current.find((d) => d.id === anchorId)
          if (coords && anchor) {
            const hit = findNearestDot(
              coords[0],
              coords[1],
              dotsRef.current,
              DOT_HIT_RADIUS / transformRef.current.zoom,
            )
            if (hit && hit.id !== anchorId) {
              let axis = orthoAxisRef.current
              if (!axis) {
                axis = snapOrthogonal(
                  anchor.x,
                  anchor.y,
                  coords[0],
                  coords[1],
                ).axis
              }
              const [px, py] = squareCornerFromDot(anchor, hit, axis)
              placeCreateDot(px, py)
              return
            }
          }
        }
      }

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
      setOrthoPreview(null)
      orthoAxisRef.current = null
      return
    }

    if (modeRef.current !== 'create' || !e.shiftKey) {
      setOrthoPreview(null)
      orthoAxisRef.current = null
      return
    }

    const anchorId = selectedDotIdRef.current
    const viewport = viewportRef.current
    if (!anchorId || !viewport) {
      setOrthoPreview(null)
      orthoAxisRef.current = null
      return
    }
    const anchor = dotsRef.current.find((d) => d.id === anchorId)
    if (!anchor) {
      setOrthoPreview(null)
      orthoAxisRef.current = null
      return
    }
    const coords = clientToBoard(
      e.clientX,
      e.clientY,
      viewport,
      transformRef.current,
    )
    if (!coords) {
      setOrthoPreview(null)
      orthoAxisRef.current = null
      return
    }
    const snapped = snapOrthogonal(anchor.x, anchor.y, coords[0], coords[1])
    orthoAxisRef.current = snapped.axis
    setOrthoPreview(snapped.point)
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

  function applySharedTerritories(startDotId: string, endDotId: string) {
    const shared = territoriesSharingDots(
      territoryDotsRef.current,
      startDotId,
      endDotId,
    )

    // Prefer a pair that are neighbors in board topology.
    for (let i = 0; i < shared.length; i++) {
      const a = shared[i]!
      for (let j = i + 1; j < shared.length; j++) {
        const b = shared[j]!
        if (arePathNeighbors(gameConfig, a, b)) {
          setPathDraft((prev) => ({
            ...prev,
            territory1: a,
            territory2: b,
          }))
          return
        }
      }
    }

    if (shared.length >= 1) {
      setPathDraft((prev) => ({
        ...prev,
        territory1: shared[0]!,
        territory2: null,
      }))
    }
  }

  function setPathTerritory1(id: EditorTerritoryRef) {
    setPathDraft((prev) => {
      const territory2 =
        prev.territory2 !== null && arePathNeighbors(gameConfig, id, prev.territory2)
          ? prev.territory2
          : null
      return { ...prev, territory1: id, territory2 }
    })
  }

  function setPathTerritory2(id: EditorTerritoryRef) {
    setPathDraft((prev) => {
      const territory1 =
        prev.territory1 !== null && arePathNeighbors(gameConfig, id, prev.territory1)
          ? prev.territory1
          : null
      return { ...prev, territory2: id, territory1 }
    })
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

    if (
      pendingLabelPlacementRef.current &&
      (currentMode === 'create' || currentMode === 'select')
    ) {
      const territoryId = selectedTerritoryIdRef.current
      setLabels((prev) => {
        const next = prev.slice()
        next[territoryId] = [x, y]
        return next
      })
      setPendingLabelPlacement(false)
      return
    }

    if (hitzoneDraftRef.current !== null) {
      setHitzoneDraft((prev) => (prev === null ? [[x, y]] : [...prev, [x, y]]))
      return
    }

    if (currentMode === 'create') {
      let placeX = x
      let placeY = y
      if (e.shiftKey && selectedDotIdRef.current) {
        const anchor = dotsRef.current.find(
          (d) => d.id === selectedDotIdRef.current,
        )
        if (anchor) {
          const snapped = snapOrthogonal(anchor.x, anchor.y, x, y)
          placeX = snapped.point[0]
          placeY = snapped.point[1]
        }
      }
      placeCreateDot(placeX, placeY)
      return
    }

    if (currentMode === 'path') {
      const draft = pathDraftRef.current
      const hit = findNearestDot(
        x,
        y,
        dotsRef.current,
        DOT_HIT_RADIUS / transformRef.current.zoom,
      )

      if (!draft.startDotId) {
        if (!hit) return
        setPathDraft({
          ...EMPTY_PATH_DRAFT,
          startDotId: hit.id,
        })
        setSelectedDotId(hit.id)
        setSelectedPathId(null)
        return
      }

      if (!draft.endDotId) {
        if (!hit || hit.id === draft.startDotId) return

        // Re-open a committed path between these two dots.
        const existing = findSectionByEndpoints(
          Object.values(borderSectionsRef.current),
          draft.startDotId,
          hit.id,
        )
        if (existing) {
          setPathDraft(draftFromBorderSection(existing))
          setSelectedDotId(hit.id)
          setSelectedPathId(existing.id)
          console.log('Opened existing border path:', existing.id)
          return
        }

        setPathDraft((prev) => ({
          ...prev,
          endDotId: hit.id,
          waypoints: [],
          editingPathId: null,
        }))
        setSelectedDotId(hit.id)
        applySharedTerritories(draft.startDotId, hit.id)
        return
      }

      // Both endpoints already set: selecting the same pair again keeps the draft.
      if (hit && draftMatchesEndpoints(draft, draft.startDotId, hit.id)) {
        setSelectedDotId(hit.id)
        if (draft.editingPathId) setSelectedPathId(draft.editingPathId)
        return
      }

      // Clicking either endpoint again does nothing; otherwise add a waypoint.
      if (hit && (hit.id === draft.startDotId || hit.id === draft.endDotId)) {
        return
      }
      setPathDraft((prev) => ({
        ...prev,
        waypoints: [...prev.waypoints, [x, y]],
      }))
      return
    }

    // Select mode
    const hit = findNearestDot(
      x,
      y,
      dotsRef.current,
      DOT_HIT_RADIUS / transformRef.current.zoom,
    )
    setSelectedDotId(hit?.id ?? null)
    setSelectedPathId(null)
  }

  const handleAssignSelectedDot = useCallback(() => {
    if (!selectedDotId) return
    setTerritoryDots((prev) =>
      appendDotToTerritory(
        prev,
        selectedTerritoryId,
        selectedDotId,
        clampedRingIndex,
      ),
    )
  }, [selectedDotId, selectedTerritoryId, clampedRingIndex])

  const handleRemoveDotFromTerritory = useCallback(
    (dotId: string) => {
      setTerritoryDots((prev) => {
        const rings = prev[selectedTerritoryId]
        if (!rings) return prev
        const nextRings = rings.map((ring, i) =>
          i === clampedRingIndex ? ring.filter((id) => id !== dotId) : ring,
        )
        // Keep empty rings so the active ring slot remains selectable.
        const next = { ...prev }
        if (nextRings.every((ring) => ring.length === 0)) {
          delete next[selectedTerritoryId]
        } else {
          next[selectedTerritoryId] = nextRings
        }
        return next
      })
    },
    [selectedTerritoryId, clampedRingIndex],
  )

  const handleMoveDot = useCallback(
    (dotId: string, direction: -1 | 1) => {
      setTerritoryDots((prev) => {
        const rings = prev[selectedTerritoryId]
        if (!rings || rings.length === 0) return prev
        const existing = [...(rings[clampedRingIndex] ?? [])]
        const index = existing.indexOf(dotId)
        if (index < 0) return prev
        const target = index + direction
        if (target < 0 || target >= existing.length) return prev
        ;[existing[index], existing[target]] = [
          existing[target],
          existing[index],
        ]
        const nextRings = [...rings]
        nextRings[clampedRingIndex] = existing
        return { ...prev, [selectedTerritoryId]: nextRings }
      })
    },
    [selectedTerritoryId, clampedRingIndex],
  )

  const handleAddRing = useCallback(() => {
    const rings = territoryDots[selectedTerritoryId] ?? []
    const nextIndex = rings.length === 0 ? 1 : rings.length
    setTerritoryDots((prev) => {
      const current = [...(prev[selectedTerritoryId] ?? [])]
      if (current.length === 0) current.push([])
      current.push([])
      return { ...prev, [selectedTerritoryId]: current }
    })
    setActiveRingIndex(nextIndex)
  }, [selectedTerritoryId, territoryDots])

  const handleRemoveActiveRing = useCallback(() => {
    setTerritoryDots((prev) => {
      const rings = prev[selectedTerritoryId]
      if (!rings || rings.length === 0) return prev
      if (rings.length === 1) {
        const next = { ...prev }
        delete next[selectedTerritoryId]
        return next
      }
      const nextRings = rings.filter((_, i) => i !== clampedRingIndex)
      return { ...prev, [selectedTerritoryId]: nextRings }
    })
    setActiveRingIndex((prev) => Math.max(0, Math.min(prev, clampedRingIndex - 1)))
  }, [selectedTerritoryId, clampedRingIndex])

  const handleStartHitzoneDraft = useCallback(() => {
    setPendingLabelPlacement(false)
    setHitzoneDraft([])
  }, [])

  const handleCancelHitzoneDraft = useCallback(() => {
    setHitzoneDraft(null)
  }, [])

  const handleFinishHitzoneDraft = useCallback(() => {
    const draft = hitzoneDraftRef.current
    if (!draft || draft.length < 3) return
    const closed = [...draft, draft[0]!] as Point2[]
    const d = `${pointsToCubicPath(closed)} Z`
    const territoryId = selectedTerritoryIdRef.current
    setHitzones((prev) => ({ ...prev, [territoryId]: d }))
    setHitzoneDraft(null)
  }, [])

  const handleClearHitzone = useCallback(() => {
    setHitzones((prev) => {
      if (!(selectedTerritoryId in prev)) return prev
      const next = { ...prev }
      delete next[selectedTerritoryId]
      return next
    })
    setHitzoneDraft(null)
  }, [selectedTerritoryId])

  const hitzoneDraftPathD = useMemo(() => {
    if (!hitzoneDraft || hitzoneDraft.length < 2) return null
    return pointsToCubicPath(hitzoneDraft)
  }, [hitzoneDraft])

  const handleExport = useCallback(() => {
    const payload: EditorExportPayload = {
      version: 1,
      view_box: viewBox,
      dots,
      territoryDots,
      borderSections,
      labels,
      hitzones,
    }
    const blob = new Blob([JSON.stringify(payload, null, 2)], {
      type: 'application/json',
    })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = 'unbaked_aa_1942.json'
    a.click()
    URL.revokeObjectURL(url)
  }, [dots, territoryDots, borderSections, labels, hitzones, viewBox])

  const handleImportFile = useCallback(async (file: File) => {
    const text = await file.text()
    const data = JSON.parse(text) as Partial<EditorExportPayload> & {
      version?: number
      svg?: string
    }
    const hasLabels = Array.isArray(data.labels)
    const hasDots = Array.isArray(data.dots)
    const legacyLabelsOnly = hasLabels && !hasDots && data.version === undefined
    if (!data || (data.version !== 1 && !legacyLabelsOnly)) {
      throw new Error('Invalid geometry file (expected version 1)')
    }
    // Legacy slim geometry (labels only) or full editor export / border-sections.
    setDots(hasDots ? data.dots! : [])
    setTerritoryDots(normalizeTerritoryDots(data.territoryDots ?? {}))
    setBorderSections(data.borderSections ?? {})
    setLabels(hasLabels ? data.labels! : [])
    setHitzones(normalizeTerritoryHitzones(data.hitzones ?? {}))
    setHitzoneDraft(null)
    setViewBox(
      typeof data.view_box === 'string' && data.view_box.length > 0
        ? data.view_box
        : DEFAULT_VIEW_BOX,
    )
    setPathDraft(EMPTY_PATH_DRAFT)
    setSelectedDotId(null)
    setSelectedPathId(null)
    setActiveRingIndex(0)
    setPendingLabelPlacement(false)
  }, [])

  const handleStepZoom = useCallback((factor: number) => {
    const viewport = viewportRef.current
    if (!viewport) return

    const rect = viewport.getBoundingClientRect()
    const cursorX = rect.width / 2
    const cursorY = rect.height / 2

    const current = transformRef.current
    const oldZoom = current.zoom

    const newZoom = Math.min(Math.max(oldZoom * factor, MIN_ZOOM), MAX_ZOOM)
    const actualFactor = newZoom / oldZoom

    const newPanX = cursorX - (cursorX - current.pan.x) * actualFactor
    const newPanY = cursorY - (cursorY - current.pan.y) * actualFactor

    setTransform({
      zoom: newZoom,
      pan: { x: newPanX, y: newPanY },
    })
  }, [])

  const handleResetView = useCallback(() => {
    const viewport = viewportRef.current
    if (!viewport) return
    const { width, height } = viewport.getBoundingClientRect()
    setTransform(fitBoardToViewport(width, height))
  }, [])

  const selectedDot = selectedDotId
    ? (dots.find((d) => d.id === selectedDotId) ?? null)
    : null

  const toolbarHint = hitzoneDraft !== null
    ? 'Hitzone: click waypoints · Enter to finish · Esc to cancel'
    : pendingLabelPlacement
      ? 'Click the map to set the label location · Esc to cancel'
      : mode === 'path'
        ? !pathDraft.startDotId
          ? 'Path mode: click start intersection'
          : !pathDraft.endDotId
            ? 'Path mode: click end intersection'
            : 'Path mode: click waypoints · Enter to finish · Esc to cancel'
        : mode === 'create'
          ? 'Create: Shift+click H/V snap · Shift+right-click dot for square corner'
          : 'Select a dot, then Assign to add it to the territory'

  const selectedLabel =
    selectedTerritoryId < labels.length ? labels[selectedTerritoryId] ?? null : null

  const invZoom = 1 / transform.zoom

  return (
      <div className="board-editor">
      <div className="board-editor-main">
        <div className="board-editor-toolbar">
          <div className="toolbar-left">
            <h2>Vector Board Editor</h2>
            <div className="mode-controls" role="group" aria-label="Editor mode">
              <button
                type="button"
                className={
                  mode === 'create' ? 'mode-btn mode-btn--active' : 'mode-btn'
                }
                onClick={() => {
                  setMode('create')
                  setPathDraft(EMPTY_PATH_DRAFT)
                  setPendingLabelPlacement(false)
                }}
              >
                Create
              </button>
              <button
                type="button"
                className={
                  mode === 'select' ? 'mode-btn mode-btn--active' : 'mode-btn'
                }
                onClick={() => {
                  setMode('select')
                  setPathDraft(EMPTY_PATH_DRAFT)
                  setOrthoPreview(null)
                  setPendingLabelPlacement(false)
                }}
              >
                Select
              </button>
              <button
                type="button"
                className={
                  mode === 'path' ? 'mode-btn mode-btn--active' : 'mode-btn'
                }
                onClick={() => {
                  setMode('path')
                  setOrthoPreview(null)
                  setPendingLabelPlacement(false)
                }}
              >
                Path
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
            {selectedDot && mode !== 'path' ? (
              <div className="coord-badge">
                Selected:{' '}
                <strong>
                  [{selectedDot.x}, {selectedDot.y}]
                </strong>
              </div>
            ) : (
              <span className="muted">{toolbarHint}</span>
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
              {borderSectionList.map((section) => (
                <path
                  key={section.id}
                  className={
                    section.id === selectedPathId
                      ? 'editor-border-path editor-border-path--selected'
                      : 'editor-border-path'
                  }
                  d={section.pathD}
                  fill="none"
                  style={{
                    strokeWidth:
                      (section.id === selectedPathId
                        ? BORDER_STROKE_WIDTH_SELECTED
                        : BORDER_STROKE_WIDTH) * invZoom,
                  }}
                />
              ))}

              {draftPathD ? (
                <path
                  className="editor-border-path editor-border-path--draft"
                  d={draftPathD}
                  fill="none"
                  style={{
                    strokeWidth: BORDER_STROKE_WIDTH_DRAFT * invZoom,
                    strokeDasharray: `${4 * invZoom} ${3 * invZoom}`,
                  }}
                />
              ) : null}

              {Object.entries(hitzones).map(([key, d]) => (
                <path
                  key={`hitzone-${key}`}
                  className={
                    Number(key) === selectedTerritoryId
                      ? 'editor-hitzone-path editor-hitzone-path--selected'
                      : 'editor-hitzone-path'
                  }
                  d={d}
                  fill="none"
                  style={{ strokeWidth: HITZONE_STROKE_WIDTH * invZoom }}
                />
              ))}

              {hitzoneDraftPathD ? (
                <path
                  className="editor-hitzone-path editor-hitzone-path--draft"
                  d={hitzoneDraftPathD}
                  fill="none"
                  style={{
                    strokeWidth: HITZONE_STROKE_WIDTH * invZoom,
                    strokeDasharray: `${4 * invZoom} ${3 * invZoom}`,
                  }}
                />
              ) : null}

              {hitzoneDraft?.map(([wx, wy], index) => (
                <circle
                  key={`hz-${index}`}
                  className="editor-waypoint editor-hitzone-waypoint"
                  cx={wx}
                  cy={wy}
                  r={DOT_RADIUS_WAYPOINT * invZoom}
                  style={{ strokeWidth: invZoom }}
                />
              ))}

              {pathDraft.waypoints.map(([wx, wy], index) => (
                <circle
                  key={`wp-${index}`}
                  className="editor-waypoint"
                  cx={wx}
                  cy={wy}
                  r={DOT_RADIUS_WAYPOINT * invZoom}
                  style={{ strokeWidth: invZoom }}
                />
              ))}

              {orthoPreview && selectedDot ? (
                <g className="editor-ortho-preview">
                  <line
                    className="editor-ortho-guide"
                    x1={selectedDot.x}
                    y1={selectedDot.y}
                    x2={orthoPreview[0]}
                    y2={orthoPreview[1]}
                    style={{
                      strokeWidth: BORDER_STROKE_WIDTH * invZoom,
                      strokeDasharray: `${3 * invZoom} ${2 * invZoom}`,
                    }}
                  />
                  <circle
                    className="editor-ortho-ghost"
                    cx={orthoPreview[0]}
                    cy={orthoPreview[1]}
                    r={DOT_RADIUS_ORTHO_GHOST * invZoom}
                    style={{ strokeWidth: BORDER_STROKE_WIDTH * invZoom }}
                  />
                </g>
              ) : null}

              {dots.map((dot) => {
                const selected = dot.id === selectedDotId
                const isStart = pathDraft.startDotId === dot.id
                const isEnd = pathDraft.endDotId === dot.id
                const inTerritory = activeTerritoryDotSet.has(dot.id)
                const orderIndex = inTerritory
                  ? activeTerritoryDotIds.indexOf(dot.id)
                  : -1
                let className = 'editor-dot'
                let radius = DOT_RADIUS_DEFAULT
                if (isStart || isEnd) {
                  className += ' editor-dot--endpoint'
                  radius = DOT_RADIUS_EMPHASIS
                } else if (selected) {
                  className += ' editor-dot--selected'
                  radius = DOT_RADIUS_EMPHASIS
                } else if (inTerritory) {
                  className += ' editor-dot--territory'
                  radius = DOT_RADIUS_TERRITORY
                }
                return (
                  <g key={dot.id}>
                    <circle
                      className={className}
                      cx={dot.x}
                      cy={dot.y}
                      r={radius * invZoom}
                      style={{ strokeWidth: invZoom }}
                    />
                    {orderIndex >= 0 && mode !== 'path' ? (
                      <text
                        className="editor-dot-label"
                        x={dot.x + DOT_LABEL_OFFSET * invZoom}
                        y={dot.y - DOT_LABEL_OFFSET * invZoom}
                        style={{
                          fontSize: DOT_LABEL_FONT_SIZE * invZoom,
                          strokeWidth: invZoom,
                        }}
                      >
                        {orderIndex + 1}
                      </text>
                    ) : null}
                  </g>
                )
              })}

              {labels.map((pos, territoryId) => {
                if (!pos || pos.length < 2) return null
                const [lx, ly] = pos
                const selected = territoryId === selectedTerritoryId
                const arm = 5 * invZoom
                return (
                  <g
                    key={`label-${territoryId}`}
                    className={
                      selected
                        ? 'editor-label-marker editor-label-marker--selected'
                        : 'editor-label-marker'
                    }
                    style={{
                      strokeWidth: (selected ? 1.75 : 1.35) * invZoom,
                    }}
                  >
                    <line x1={lx - arm} y1={ly} x2={lx + arm} y2={ly} />
                    <line x1={lx} y1={ly - arm} x2={lx} y2={ly + arm} />
                    <circle
                      cx={lx}
                      cy={ly}
                      r={(selected ? 3.5 : 2.5) * invZoom}
                    />
                  </g>
                )
              })}
            </svg>
          </div>
        </div>
      </div>

      <aside className="board-editor-sidebar">
        {mode === 'path' ? (
          <PathPanel
            gameConfig={gameConfig}
            territoryOptions={options}
            draft={pathDraft}
            onSetTerritory1={setPathTerritory1}
            onSetTerritory2={setPathTerritory2}
            onFinishPath={finishPathDraft}
            onCancelDraft={cancelPathDraft}
            onUndoWaypoint={() =>
              setPathDraft((prev) => ({
                ...prev,
                waypoints: prev.waypoints.slice(0, -1),
              }))
            }
            canFinish={canFinishPath}
            borderSections={borderSectionList}
            selectedPathId={selectedPathId}
            onSelectPath={(id) => {
              if (!id) {
                setSelectedPathId(null)
                return
              }
              const section = borderSectionsRef.current[id]
              if (!section) {
                setSelectedPathId(id)
                return
              }
              setPathDraft(draftFromBorderSection(section))
              setSelectedPathId(id)
              setSelectedDotId(section.endDotId)
            }}
            onDeletePath={(id) => {
              setBorderSections((prev) => {
                const next = { ...prev }
                delete next[id]
                return next
              })
              if (selectedPathId === id) setSelectedPathId(null)
              setPathDraft((prev) =>
                prev.editingPathId === id ? EMPTY_PATH_DRAFT : prev,
              )
            }}
            onExport={handleExport}
            onImportFile={(file) => {
              void handleImportFile(file).catch((err) => {
                console.error(err)
                window.alert(
                  err instanceof Error ? err.message : 'Failed to import JSON',
                )
              })
            }}
          />
        ) : (
          <>
            <TerritoryPanel
              territoryOptions={options}
              selectedTerritoryId={selectedTerritoryId}
              onSelectTerritory={(id) => {
                setSelectedTerritoryId(id)
                setActiveRingIndex(0)
                setPendingLabelPlacement(false)
              }}
              territoryRings={activeTerritoryRings}
              activeRingIndex={clampedRingIndex}
              onSelectRing={setActiveRingIndex}
              onAddRing={handleAddRing}
              onRemoveActiveRing={handleRemoveActiveRing}
              activeRingClosed={activeRingClosed}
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
              closedRingTerritoryIds={closedRings}
              labelPosition={selectedLabel}
              pendingLabelPlacement={pendingLabelPlacement}
              onArmLabelPlacement={() =>
                setPendingLabelPlacement((prev) => !prev)
              }
              hitzonePath={hitzones[selectedTerritoryId] ?? null}
              hitzoneDrafting={hitzoneDraft !== null}
              hitzoneDraftPointCount={hitzoneDraft?.length ?? 0}
              onStartHitzoneDraft={handleStartHitzoneDraft}
              onFinishHitzoneDraft={handleFinishHitzoneDraft}
              onCancelHitzoneDraft={handleCancelHitzoneDraft}
              onClearHitzone={handleClearHitzone}
            />

            <div className="sidebar-divider" />

            <div className="io-row">
              <button
                type="button"
                className="tool-btn reset-btn"
                onClick={handleExport}
              >
                Export JSON
              </button>
              <label className="tool-btn reset-btn import-label">
                Import JSON
                <input
                  type="file"
                  accept="application/json,.json"
                  hidden
                  onChange={(e) => {
                    const file = e.target.files?.[0]
                    e.target.value = ''
                    if (file) {
                      void handleImportFile(file).catch((err) => {
                        console.error(err)
                        window.alert(
                          err instanceof Error
                            ? err.message
                            : 'Failed to import JSON',
                        )
                      })
                    }
                  }}
                />
              </label>
            </div>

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
          </>
        )}
      </aside>
    </div>
  )
}
