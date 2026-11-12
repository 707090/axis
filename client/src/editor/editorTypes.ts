export type Point2 = [number, number]

/** Real territory index, or the synthetic board-edge partner. */
export type EditorTerritoryRef = number | 'edge'

export const BOARD_EDGE_ID = 'edge' as const

export type IntersectionDot = {
  id: string
  x: number
  y: number
}

export type EditorMode = 'create' | 'select' | 'path'

/**
 * Ordered intersection dots per territory, grouped into rings.
 * Ring 0 is the outer boundary; further rings are extra islands or SZ holes.
 */
export type TerritoryDots = Record<number, string[][]>

/**
 * One shared border arc between two territories, keyed as
 * `${territoryID1}|${territoryID2}|${bordersectionID}` with sorted refs
 * (numeric ids ascending; `edge` always last when present).
 */
export type BorderSection = {
  id: string
  territory1: EditorTerritoryRef
  territory2: EditorTerritoryRef
  sectionId: number
  startDotId: string
  endDotId: string
  waypoints: Point2[]
  pathD: string
}

export type PathDraft = {
  startDotId: string | null
  endDotId: string | null
  waypoints: Point2[]
  territory1: EditorTerritoryRef | null
  territory2: EditorTerritoryRef | null
  /** When set, Finish updates this border section instead of creating a new one. */
  editingPathId: string | null
}

/** Authored hit-zone path `d` strings in source space, keyed by territory id. */
export type TerritoryHitzones = Record<number, string>

/** Authored (unbaked) map geometry — board editor export / bake input. */
export type EditorExportPayload = {
  version: 1
  view_box: string
  dots: IntersectionDot[]
  territoryDots: TerritoryDots
  borderSections: Record<string, BorderSection>
  /** Source-space label positions, indexed by territory id. */
  labels: Point2[]
  /** Optional pick outlines (not drawn as fills). */
  hitzones?: TerritoryHitzones
}

export const BOARD_WIDTH = 1024
export const BOARD_HEIGHT = 667
export const DEFAULT_VIEW_BOX = `0 0 ${BOARD_WIDTH} ${BOARD_HEIGHT}`

/**
 * Marker radii in screen pixels. Divided by view zoom when drawing so they
 * stay that size on screen as you zoom in.
 */
export const DOT_RADIUS_DEFAULT = 4
export const DOT_RADIUS_TERRITORY = 4.5
export const DOT_RADIUS_EMPHASIS = 5
export const DOT_RADIUS_WAYPOINT = 3
export const DOT_RADIUS_ORTHO_GHOST = 4

/** Border path stroke in screen pixels — half the matching dot radius. */
export const BORDER_STROKE_WIDTH = DOT_RADIUS_DEFAULT / 2
export const BORDER_STROKE_WIDTH_DRAFT = DOT_RADIUS_TERRITORY / 2
export const BORDER_STROKE_WIDTH_SELECTED = DOT_RADIUS_EMPHASIS / 2

/** Hitzone stroke in screen pixels (pick outline overlay). */
export const HITZONE_STROKE_WIDTH = DOT_RADIUS_DEFAULT / 2

/** Order-index label next to a territory's dots, in screen pixels. */
export const DOT_LABEL_FONT_SIZE = 18
export const DOT_LABEL_OFFSET = 7

/** Hit radius in screen pixels for selecting dots (scaled by 1/zoom in board space). */
export const DOT_HIT_RADIUS = 8

export const EMPTY_PATH_DRAFT: PathDraft = {
  startDotId: null,
  endDotId: null,
  waypoints: [],
  territory1: null,
  territory2: null,
  editingPathId: null,
}

export const EDITOR_STORAGE_KEY = 'axis-board-editor-v1'

/** Editor-only board backdrop under `client/public/editor/boards/{profileId}.jpg`. */
export function editorBoardImageUrl(profileId: string): string {
  const base = import.meta.env.BASE_URL ?? '/'
  const root = base.endsWith('/') ? base : `${base}/`
  return `${root}editor/boards/${encodeURIComponent(profileId)}.jpg`
}
