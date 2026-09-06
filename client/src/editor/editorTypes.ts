export type Point2 = [number, number]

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
 * `${territoryID1}|${territoryID2}|${bordersectionID}` with sorted territory ids.
 */
export type BorderSection = {
  id: string
  territory1: number
  territory2: number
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
  territory1: number | null
  territory2: number | null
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
}

export const EDITOR_STORAGE_KEY = 'axis-board-editor-v1'
