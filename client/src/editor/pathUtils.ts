import type { BorderSection, Point2 } from './editorTypes'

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

/** Canonical key: smallerTerritoryId|largerTerritoryId|sectionId */
export function borderSectionKey(
  territoryA: number,
  territoryB: number,
  sectionId: number,
): string {
  const t1 = Math.min(territoryA, territoryB)
  const t2 = Math.max(territoryA, territoryB)
  return `${t1}|${t2}|${sectionId}`
}

export function parseBorderSectionKey(id: string): {
  territory1: number
  territory2: number
  sectionId: number
} | null {
  const parts = id.split('|')
  if (parts.length !== 3) return null
  const territory1 = Number(parts[0])
  const territory2 = Number(parts[1])
  const sectionId = Number(parts[2])
  if (
    !Number.isFinite(territory1) ||
    !Number.isFinite(territory2) ||
    !Number.isFinite(sectionId)
  ) {
    return null
  }
  return { territory1, territory2, sectionId }
}

/** Next unused section index for a territory pair. */
export function nextSectionId(
  sections: Record<string, BorderSection>,
  territoryA: number,
  territoryB: number,
): number {
  const t1 = Math.min(territoryA, territoryB)
  const t2 = Math.max(territoryA, territoryB)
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
  territoryDots: Record<number, string[]>,
  startDotId: string,
  endDotId: string,
): number[] {
  const shared: number[] = []
  for (const [key, ids] of Object.entries(territoryDots)) {
    if (ids.includes(startDotId) && ids.includes(endDotId)) {
      shared.push(Number(key))
    }
  }
  return shared.sort((a, b) => a - b)
}

export function buildBorderSection(params: {
  territory1: number
  territory2: number
  sectionId: number
  startDotId: string
  endDotId: string
  start: Point2
  end: Point2
  waypoints: Point2[]
}): BorderSection {
  const t1 = Math.min(params.territory1, params.territory2)
  const t2 = Math.max(params.territory1, params.territory2)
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
