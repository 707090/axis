import type { GameConfig } from '../game/board/gameConfig'
import type { TerritoryId } from '../game/api/types'
import type {
  BorderSection,
  EditorTerritoryRef,
  PathDraft,
  Point2,
  TerritoryDots,
  TerritoryHitzones,
} from './editorTypes'
import { BOARD_EDGE_ID } from './editorTypes'

function undirectedDotEdgeKey(a: string, b: string): string {
  return a < b ? `${a}|${b}` : `${b}|${a}`
}

/** Board-edge is adjacent to every real territory. */
export function arePathNeighbors(
  gameConfig: GameConfig,
  a: EditorTerritoryRef,
  b: EditorTerritoryRef,
): boolean {
  if (a === b) return false
  if (a === BOARD_EDGE_ID || b === BOARD_EDGE_ID) return true
  return gameConfig.adjacentTerritories(a as TerritoryId).includes(b as TerritoryId)
}

/** Canonical pair order: numeric ascending; `edge` always second when present. */
export function canonicalizeTerritoryPair(
  a: EditorTerritoryRef,
  b: EditorTerritoryRef,
): [EditorTerritoryRef, EditorTerritoryRef] {
  if (a === BOARD_EDGE_ID && b === BOARD_EDGE_ID) {
    return [BOARD_EDGE_ID, BOARD_EDGE_ID]
  }
  if (a === BOARD_EDGE_ID) return [b, BOARD_EDGE_ID]
  if (b === BOARD_EDGE_ID) return [a, BOARD_EDGE_ID]
  return a < b ? [a, b] : [b, a]
}

export function parseTerritorySelectValue(
  value: string,
): EditorTerritoryRef | null {
  if (value === '' || value === 'Select…') return null
  if (value === BOARD_EDGE_ID) return BOARD_EDGE_ID
  const n = Number(value)
  return Number.isFinite(n) ? n : null
}

/**
 * True when the territory's ordered dots form a closed ring: every consecutive
 * pair (including last→first) has a border path involving that territory.
 */
export function territoryHasClosedRing(
  territoryId: number,
  orderedDotIds: readonly string[],
  borderSections: Iterable<BorderSection>,
): boolean {
  if (orderedDotIds.length < 3) return false

  const edges = new Set<string>()
  for (const section of borderSections) {
    if (
      section.territory1 !== territoryId &&
      section.territory2 !== territoryId
    ) {
      continue
    }
    edges.add(undirectedDotEdgeKey(section.startDotId, section.endDotId))
  }

  for (let i = 0; i < orderedDotIds.length; i++) {
    const a = orderedDotIds[i]!
    const b = orderedDotIds[(i + 1) % orderedDotIds.length]!
    if (!edges.has(undirectedDotEdgeKey(a, b))) return false
  }
  return true
}

/** Normalize authored/imported hitzone map (string keys → numeric). */
export function normalizeTerritoryHitzones(raw: unknown): TerritoryHitzones {
  if (raw === null || typeof raw !== 'object') return {}
  const out: TerritoryHitzones = {}
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    const id = Number(key)
    if (!Number.isFinite(id) || typeof value !== 'string' || value.length === 0) continue
    out[id] = value
  }
  return out
}

/**
 * Normalize authored/imported territoryDots: wrap legacy `string[]` as one ring,
 * drop empty rings, drop territories with no rings.
 */
export function normalizeTerritoryDots(raw: unknown): TerritoryDots {
  if (raw === null || typeof raw !== 'object') return {}
  const out: TerritoryDots = {}
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    const id = Number(key)
    if (!Number.isFinite(id)) continue
    if (!Array.isArray(value) || value.length === 0) continue
    let rings: string[][]
    if (typeof value[0] === 'string') {
      rings = [value as string[]]
    } else {
      rings = (value as unknown[])
        .filter((ring): ring is string[] => Array.isArray(ring))
        .map((ring) => ring.filter((dotId): dotId is string => typeof dotId === 'string'))
        .filter((ring) => ring.length > 0)
    }
    if (rings.length > 0) out[id] = rings
  }
  return out
}

/** Territory ids whose every ring is a closed loop. */
export function closedRingTerritoryIds(
  territoryDots: TerritoryDots,
  borderSections: Iterable<BorderSection>,
): Set<number> {
  const closed = new Set<number>()
  for (const [key, rings] of Object.entries(territoryDots)) {
    const id = Number(key)
    if (!Array.isArray(rings) || rings.length === 0) continue
    if (rings.every((ordered) => territoryHasClosedRing(id, ordered, borderSections))) {
      closed.add(id)
    }
  }
  return closed
}

/** Convert an ordered point list into an SVG cubic Bezier path (Catmull-Rom). */
export function pointsToCubicPath(points: Point2[]): string {
  if (points.length === 0) return ''
  if (points.length === 1) {
    return `M ${fmt(points[0][0])} ${fmt(points[0][1])}`
  }
  if (points.length === 2) {
    return (
      `M ${fmt(points[0][0])} ${fmt(points[0][1])} ` +
      `L ${fmt(points[1][0])} ${fmt(points[1][1])}`
    )
  }

  let d = `M ${fmt(points[0][0])} ${fmt(points[0][1])}`
  for (let i = 0; i < points.length - 1; i++) {
    const p0 = points[i - 1] ?? points[i]
    const p1 = points[i]
    const p2 = points[i + 1]
    const p3 = points[i + 2] ?? p2

    const cp1x = p1[0] + (p2[0] - p0[0]) / 6
    const cp1y = p1[1] + (p2[1] - p0[1]) / 6
    const cp2x = p2[0] - (p3[0] - p1[0]) / 6
    const cp2y = p2[1] - (p3[1] - p1[1]) / 6

    d +=
      ` C ${fmt(cp1x)} ${fmt(cp1y)},` +
      ` ${fmt(cp2x)} ${fmt(cp2y)},` +
      ` ${fmt(p2[0])} ${fmt(p2[1])}`
  }
  return d
}

function fmt(n: number): string {
  return (Math.round(n * 100) / 100).toFixed(2)
}

/** Canonical key: orderedTerritoryRef|orderedTerritoryRef|sectionId */
export function borderSectionKey(
  territoryA: EditorTerritoryRef,
  territoryB: EditorTerritoryRef,
  sectionId: number,
): string {
  const [t1, t2] = canonicalizeTerritoryPair(territoryA, territoryB)
  return `${t1}|${t2}|${sectionId}`
}

/** Next unused section index for a territory pair. */
export function nextSectionId(
  sections: Record<string, BorderSection>,
  territoryA: EditorTerritoryRef,
  territoryB: EditorTerritoryRef,
): number {
  const [t1, t2] = canonicalizeTerritoryPair(territoryA, territoryB)
  const prefix = `${t1}|${t2}|`
  let max = -1
  for (const id of Object.keys(sections)) {
    if (!id.startsWith(prefix)) continue
    const sectionId = Number(id.slice(prefix.length))
    if (Number.isFinite(sectionId) && sectionId > max) max = sectionId
  }
  return max + 1
}

export function territoriesSharingDots(
  territoryDots: TerritoryDots,
  startDotId: string,
  endDotId: string,
): number[] {
  const shared: number[] = []
  for (const [key, rings] of Object.entries(territoryDots)) {
    const hasBoth = rings.some(
      (ids) => ids.includes(startDotId) && ids.includes(endDotId),
    )
    if (hasBoth) shared.push(Number(key))
  }
  return shared.sort((a, b) => a - b)
}

/** Find a committed border path whose endpoints match (either direction). */
export function findSectionByEndpoints(
  sections: Iterable<BorderSection>,
  dotA: string,
  dotB: string,
): BorderSection | null {
  for (const section of sections) {
    if (
      (section.startDotId === dotA && section.endDotId === dotB) ||
      (section.startDotId === dotB && section.endDotId === dotA)
    ) {
      return section
    }
  }
  return null
}

export function draftFromBorderSection(section: BorderSection): PathDraft {
  return {
    startDotId: section.startDotId,
    endDotId: section.endDotId,
    waypoints: section.waypoints.map(([x, y]) => [x, y] as Point2),
    territory1: section.territory1,
    territory2: section.territory2,
    editingPathId: section.id,
  }
}

/** True when draft already uses these two dots as endpoints (either order). */
export function draftMatchesEndpoints(
  draft: {
    startDotId: string | null
    endDotId: string | null
  },
  dotA: string,
  dotB: string,
): boolean {
  if (!draft.startDotId || !draft.endDotId) return false
  return (
    (draft.startDotId === dotA && draft.endDotId === dotB) ||
    (draft.startDotId === dotB && draft.endDotId === dotA)
  )
}

export function buildBorderSection(params: {
  territory1: EditorTerritoryRef
  territory2: EditorTerritoryRef
  sectionId: number
  startDotId: string
  endDotId: string
  start: Point2
  end: Point2
  waypoints: Point2[]
}): BorderSection {
  const [t1, t2] = canonicalizeTerritoryPair(
    params.territory1,
    params.territory2,
  )
  const id = borderSectionKey(t1, t2, params.sectionId)
  const points: Point2[] = [params.start, ...params.waypoints, params.end]
  return {
    id,
    territory1: t1,
    territory2: t2,
    sectionId: params.sectionId,
    startDotId: params.startDotId,
    endDotId: params.endDotId,
    waypoints: params.waypoints.map(
      ([x, y]) =>
        [Math.round(x * 100) / 100, Math.round(y * 100) / 100] as Point2,
    ),
    pathD: pointsToCubicPath(points),
  }
}
