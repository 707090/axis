/**
 * Stitch authored (unbaked) board geometry + SVG hex stubs into closed Pixi
 * path `d` strings, then write the baked playtime geometry file served at
 * `geometry_url`. Run via `npm run bake:territory-paths` (also hooked from
 * predev / prebuild).
 *
 *   public/geometry/unbaked_aa_1942.json  → editor / authoring source
 *   public/geometry/aa_1942.json          → baked (paths + labels) for play
 */
import { readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const svgPath = join(root, 'src/data/aa_1942.svg')
const unbakedPath = join(root, 'public/geometry/unbaked_aa_1942.json')
const bakedPath = join(root, 'public/geometry/aa_1942.json')

const TOKEN_RE = /[MLC]|[-+]?(?:\d*\.\d+|\d+)(?:[eE][-+]?\d+)?/g

function fmt(n) {
  return (Math.round(n * 100) / 100).toFixed(2)
}

function parsePathCommands(d) {
  const tokens = d.match(TOKEN_RE)
  if (!tokens) throw new Error(`empty path: ${d}`)
  const cmds = []
  let i = 0
  while (i < tokens.length) {
    const cmd = tokens[i++]
    if (cmd === 'M' || cmd === 'L') {
      const x = Number(tokens[i++])
      const y = Number(tokens[i++])
      cmds.push({ cmd, pts: [[x, y]] })
    } else if (cmd === 'C') {
      const pts = []
      for (let k = 0; k < 3; k++) {
        pts.push([Number(tokens[i++]), Number(tokens[i++])])
      }
      cmds.push({ cmd: 'C', pts })
    } else {
      throw new Error(`unsupported path command ${cmd} in ${d}`)
    }
  }
  return cmds
}

function reversePathD(d) {
  const cmds = parsePathCommands(d)
  if (cmds.length === 0 || cmds[0].cmd !== 'M') {
    throw new Error(`path must start with M: ${d}`)
  }
  let cur = cmds[0].pts[0]
  const segs = []
  for (const c of cmds.slice(1)) {
    segs.push({ from: cur, cmd: c.cmd, pts: [...c.pts] })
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

function stripLeadingMove(d) {
  return d.replace(/^M\s+[-\d.eE+]+\s+[-\d.eE+]+\s*/, '')
}

function findSection(sections, a, b) {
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

function parseTerritoryPathsFromSvg(svgRaw) {
  const out = []
  const re = /<path\b([^>]*)\/?>/gi
  let match
  while ((match = re.exec(svgRaw))) {
    const attrs = match[1]
    const idMatch = /\bdata-territory-id="(\d+)"/.exec(attrs)
    const dMatch = /\bd="([^"]+)"/.exec(attrs)
    if (!idMatch || !dMatch) continue
    const id = Number(idMatch[1])
    if (!Number.isFinite(id)) continue
    out.push({ id, d: dMatch[1] })
  }
  return out
}

function buildTerritoryOutlineD(territoryId, payload) {
  const order = payload.territoryDots[String(territoryId)]
  if (!order || order.length < 3) return null

  const sections = Object.values(payload.borderSections)
  const dots = new Map(payload.dots.map((d) => [d.id, d]))
  const parts = []

  for (let i = 0; i < order.length; i++) {
    const a = order[i]
    const b = order[(i + 1) % order.length]
    const hit = findSection(sections, a, b)
    let d
    if (hit) {
      d = hit.reversed ? reversePathD(hit.section.pathD) : hit.section.pathD
    } else {
      const da = dots.get(a)
      const db = dots.get(b)
      if (!da || !db) return null
      d = `M ${fmt(da.x)} ${fmt(da.y)} L ${fmt(db.x)} ${fmt(db.y)}`
    }
    parts.push(i === 0 ? d : stripLeadingMove(d))
  }

  return `${parts.join(' ')} Z`
}

function buildTerritoryOutlines(payload) {
  const out = []
  for (const key of Object.keys(payload.territoryDots)) {
    const id = Number(key)
    if (!Number.isFinite(id)) continue
    const d = buildTerritoryOutlineD(id, payload)
    if (d) out.push({ id, d })
  }
  return out
}

function mergeTerritoryPaths(base, overlays) {
  if (overlays.length === 0) return base
  const byId = new Map(overlays.map((p) => [p.id, p.d]))
  return base.map((p) => {
    const d = byId.get(p.id)
    return d === undefined ? p : { ...p, d }
  })
}

function bake() {
  const svgRaw = readFileSync(svgPath, 'utf8')
  const payload = JSON.parse(readFileSync(unbakedPath, 'utf8'))
  const base = parseTerritoryPathsFromSvg(svgRaw)
  const overlays = buildTerritoryOutlines(payload)
  const paths = mergeTerritoryPaths(base, overlays).sort((a, b) => a.id - b.id)

  const overlayIds = new Set(overlays.map((p) => p.id))
  const authored = paths.filter((p) => overlayIds.has(p.id)).length

  const output = {
    version: 1,
    generatedBy: 'scripts/bake-territory-outlines.mjs',
    view_box:
      typeof payload.view_box === 'string' && payload.view_box.length > 0
        ? payload.view_box
        : '0 0 1024 667',
    labels: Array.isArray(payload.labels) ? payload.labels : [],
    paths,
  }
  writeFileSync(bakedPath, `${JSON.stringify(output, null, 2)}\n`)

  console.log(
    `baked ${paths.length} territory paths (${authored} from geometry rings, ${paths.length - authored} svg stubs) → ${bakedPath}`,
  )
}

bake()
