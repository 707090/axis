import type { TerritoryId } from '../api/types'
import type { TerritoryPath } from './pixiTerritories'

type Point2 = [number, number]

type BorderSection = {
  startDotId: string
  endDotId: string
  pathD: string
}

/** Editor export / `aa_1942_border_sections.json` shape (waypoints typed loosely for JSON). */
export type BorderSectionsPayload = {
  dots: readonly { id: string; x: number; y: number }[]
  territoryDots: Record<string, readonly string[] | string[]>
  borderSections: Record<string, BorderSection>
}

const TOKEN_RE =
  /[MLC]|[-+]?(?:\d*\.\d+|\d+)(?:[eE][-+]?\d+)?/g

function fmt(n: number): string {
  return (Math.round(n * 100) / 100).toFixed(2)
}

type PathCmd =
  | { cmd: 'M' | 'L'; pts: [Point2] }
  | { cmd: 'C'; pts: [Point2, Point2, Point2] }

function parsePathCommands(d: string): PathCmd[] {
  const tokens = d.match(TOKEN_RE)
  if (!tokens) throw new Error(`empty path: ${d}`)
  const cmds: PathCmd[] = []
  let i = 0
  while (i < tokens.length) {
    const cmd = tokens[i++]
    if (cmd === 'M' || cmd === 'L') {
      const x = Number(tokens[i++])
      const y = Number(tokens[i++])
      cmds.push({ cmd, pts: [[x, y]] })
    } else if (cmd === 'C') {
      const pts: Point2[] = []
      for (let k = 0; k < 3; k++) {
        pts.push([Number(tokens[i++]), Number(tokens[i++])])
      }
      cmds.push({ cmd: 'C', pts: pts as [Point2, Point2, Point2] })
    } else {
      throw new Error(`unsupported path command ${cmd} in ${d}`)
    }
  }
  return cmds
}

/** Reverse an absolute M/L/C path so it runs end → start. */
export function reversePathD(d: string): string {
  const cmds = parsePathCommands(d)
  if (cmds.length === 0 || cmds[0].cmd !== 'M') {
    throw new Error(`path must start with M: ${d}`)
  }
  let cur = cmds[0].pts[0]
  const segs: { from: Point2; cmd: 'L' | 'C'; pts: Point2[] }[] = []
  for (const c of cmds.slice(1)) {
    segs.push({ from: cur, cmd: c.cmd as 'L' | 'C', pts: [...c.pts] })
    cur = c.pts[c.pts.length - 1]
  }
  const end = cur
  const out = [`M ${fmt(end[0])} ${fmt(end[1])}`]
  for (let i = segs.length - 1; i >= 0; i--) {
    const { from, cmd, pts } = segs[i]
    if (cmd === 'L') {
      out.push(`L ${fmt(from[0])} ${fmt(from[1])}`)
    } else {
      const [cp1, cp2] = pts
      out.push(
        `C ${fmt(cp2[0])} ${fmt(cp2[1])},` +
          ` ${fmt(cp1[0])} ${fmt(cp1[1])},` +
          ` ${fmt(from[0])} ${fmt(from[1])}`,
      )
    }
  }
  return out.join(' ')
}

function stripLeadingMove(d: string): string {
  return d.replace(/^M\s+[-\d.eE+]+\s+[-\d.eE+]+\s*/, '')
}

function findSection(
  sections: BorderSection[],
  a: string,
  b: string,
): { section: BorderSection; reversed: boolean } | null {
  for (const section of sections) {
    if (section.startDotId === a && section.endDotId === b) {
      return { section, reversed: false }
    }
    if (section.startDotId === b && section.endDotId === a) {
      return { section, reversed: true }
    }
  }
  return null
}

/**
 * Walk ordered territory dots and stitch border-section pathD arcs into one
 * closed SVG path. Returns null if the territory has no usable ring.
 */
export function buildTerritoryOutlineD(
  territoryId: number,
  payload: BorderSectionsPayload,
): string | null {
  const order = payload.territoryDots[String(territoryId)]
  if (!order || order.length < 3) return null

  const sections = Object.values(payload.borderSections)
  const dots = new Map(payload.dots.map((d) => [d.id, d]))
  const parts: string[] = []

  for (let i = 0; i < order.length; i++) {
    const a = order[i]
    const b = order[(i + 1) % order.length]
    const hit = findSection(sections, a, b)
    let d: string
    if (hit) {
      d = hit.reversed ? reversePathD(hit.section.pathD) : hit.section.pathD
    } else {
      const da = dots.get(a)
      const db = dots.get(b)
      if (!da || !db) return null
      // Incomplete authoring: straight chord so the ring still closes.
      d = `M ${fmt(da.x)} ${fmt(da.y)} L ${fmt(db.x)} ${fmt(db.y)}`
    }
    parts.push(i === 0 ? d : stripLeadingMove(d))
  }

  return `${parts.join(' ')} Z`
}

/** Closed outlines for every territory that has ordered dots in the payload. */
export function buildTerritoryOutlines(
  payload: BorderSectionsPayload,
): TerritoryPath[] {
  const out: TerritoryPath[] = []
  for (const key of Object.keys(payload.territoryDots)) {
    const id = Number(key) as TerritoryId
    if (!Number.isFinite(id)) continue
    const d = buildTerritoryOutlineD(id, payload)
    if (d) out.push({ id, d })
  }
  return out
}

/** Replace SVG hex stubs with authored outlines where available. */
export function mergeTerritoryPaths(
  base: TerritoryPath[],
  overlays: TerritoryPath[],
): TerritoryPath[] {
  if (overlays.length === 0) return base
  const byId = new Map(overlays.map((p) => [p.id, p.d]))
  return base.map((p) => {
    const d = byId.get(p.id)
    return d === undefined ? p : { ...p, d }
  })
}
