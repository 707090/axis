export type IntersectionDot = {
  id: string
  x: number
  y: number
}

export type EditorMode = 'create' | 'select'

/** Ordered intersection dots belonging to each territory. */
export type TerritoryDots = Record<number, string[]>

export const BOARD_WIDTH = 1024
export const BOARD_HEIGHT = 667

/** Hit radius in board-space units for selecting dots. */
export const DOT_HIT_RADIUS = 6
