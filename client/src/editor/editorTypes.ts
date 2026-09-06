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

/** Ordered intersection dots belonging to each territory. */
export type TerritoryDots = Record<number, string[]>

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

export type EditorExportPayload = {
  version: 1
  dots: IntersectionDot[]
  territoryDots: TerritoryDots
  borderSections: Record<string, BorderSection>
}

export const BOARD_WIDTH = 1024
export const BOARD_HEIGHT = 667

/** Hit radius in board-space units for selecting dots. */
export const DOT_HIT_RADIUS = 6

export const EMPTY_PATH_DRAFT: PathDraft = {
  startDotId: null,
  endDotId: null,
  waypoints: [],
  territory1: null,
  territory2: null,
  editingPathId: null,
}

export const EDITOR_STORAGE_KEY = 'axis-board-editor-v1'
