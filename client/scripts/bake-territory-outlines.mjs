/**
 * Stitch authored (unbaked) board geometry + SVG hex stubs into closed Pixi
 * path `d` strings, normalize from the dots' bounding box, then write the
 * baked playtime geometry file served at `geometry_url`.
 *
 * Run via `npm run bake:territory-paths` (also hooked from predev / prebuild).
 *
 *   public/geometry/unbaked_aa_1942.json  → editor / authoring source
 *   public/geometry/aa_1942.json          → baked (0–100 height paths + labels)
 *
 * Bake space:
 *   1. offset so (minX, minY) → (0, 0)
 *   2. uniform scale so maxY → NORMALIZED_HEIGHT (width → 0–N)
 */
import { readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const svgPath = join(root, 'src/data/aa_1942.svg')
const unbakedPath = join(root, 'public/geometry/unbaked_aa_1942.json')
const bakedPath = join(root, 'public/geometry/aa_1942.json')

/** Destination vertical extent after normalize (SVG user units). */
const NORMALIZED_HEIGHT = 100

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
  for (const key of Object.keys(payload.territoryDots ?? {})) {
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

/**
 * Axis-aligned bounds of editor dots. Source space for normalize — not the SVG
 * viewBox (which includes empty margins around the authored topology).
 */
function dotsBounds(dots) {
  if (!Array.isArray(dots) || dots.length === 0) {
    throw new Error('unbaked geometry has no dots')
  }
  let minX = Infinity
  let minY = Infinity
  let maxX = -Infinity
  let maxY = -Infinity
  for (const dot of dots) {
    const x = Number(dot.x)
    const y = Number(dot.y)
    if (!Number.isFinite(x) || !Number.isFinite(y)) {
      throw new Error(`dot ${dot.id ?? '?'} has non-finite coordinates`)
    }
    if (x < minX) minX = x
    if (y < minY) minY = y
    if (x > maxX) maxX = x
    if (y > maxY) maxY = y
  }
  const height = maxY - minY
  if (!(height > 0)) {
    throw new Error(`dots vertical span must be positive (got ${height})`)
  }
  return { minX, minY, maxX, maxY, width: maxX - minX, height }
}

/**
 * Offset then scale: (minX, minY) → (0, 0), maxY → NORMALIZED_HEIGHT.
 * `scale` is NORMALIZED_HEIGHT / (maxY − minY); X uses the same factor.
 */
function normalizeTransform(bounds) {
  const offsetX = bounds.minX
  const offsetY = bounds.minY
  const scale = NORMALIZED_HEIGHT / bounds.height
  return {
    offsetX,
    offsetY,
    scale,
    width: Number(fmt(bounds.width * scale)),
    height: NORMALIZED_HEIGHT,
  }
}

function normalizePathD(d, offsetX, offsetY, scale) {
  const closed = /\s*Z\s*$/i.test(d)
  const body = d.replace(/\s*Z\s*$/i, '').trim()
  const cmds = parsePathCommands(body)
  const out = []
  for (const c of cmds) {
    const pts = c.pts.map(([x, y]) => [(x - offsetX) * scale, (y - offsetY) * scale])
    if (c.cmd === 'M' || c.cmd === 'L') {
      const [x, y] = pts[0]
      out.push(`${c.cmd} ${fmt(x)} ${fmt(y)}`)
    } else {
      const [cp1, cp2, end] = pts
      out.push(
        `C ${fmt(cp1[0])} ${fmt(cp1[1])},` +
          ` ${fmt(cp2[0])} ${fmt(cp2[1])},` +
          ` ${fmt(end[0])} ${fmt(end[1])}`,
      )
    }
  }
  const joined = out.join(' ')
  return closed ? `${joined} Z` : joined
}

function normalizeTerritoryPaths(paths, transform) {
  const { offsetX, offsetY, scale } = transform
  return paths.map((p) => ({
    id: p.id,
    d: normalizePathD(p.d, offsetX, offsetY, scale),
  }))
}

function normalizeLabels(labels, transform) {
  const { offsetX, offsetY, scale } = transform
  if (!Array.isArray(labels)) return []
  return labels.map((pos) => {
    if (!Array.isArray(pos) || pos.length < 2) return null
    const x = Number(pos[0])
    const y = Number(pos[1])
    if (!Number.isFinite(x) || !Number.isFinite(y)) return null
    return [Number(fmt((x - offsetX) * scale)), Number(fmt((y - offsetY) * scale))]
  })
}

function bake() {
  const svgRaw = readFileSync(svgPath, 'utf8')
  const payload = JSON.parse(readFileSync(unbakedPath, 'utf8'))
  const bounds = dotsBounds(payload.dots)
  const transform = normalizeTransform(bounds)
  const base = parseTerritoryPathsFromSvg(svgRaw)
  const overlays = buildTerritoryOutlines(payload)
  const merged = mergeTerritoryPaths(base, overlays).sort((a, b) => a.id - b.id)
  const paths = normalizeTerritoryPaths(merged, transform)
  const labels = normalizeLabels(payload.labels, transform)
  const placedLabels = labels.filter((pos) => pos != null).length
  // Tokens / structures / name labels all key off this array by territory id.
  // An empty bake used to succeed silently and hide every unit on the board.
  if (placedLabels === 0) {
    throw new Error(
      `bake refused: unbaked geometry has no label positions (got ${labels.length} slots). ` +
        'Unit chips render at label centroids — restore labels before baking.',
    )
  }
  if (labels.length < paths.length) {
    throw new Error(
      `bake refused: labels length ${labels.length} < paths length ${paths.length}`,
    )
  }

  const overlayIds = new Set(overlays.map((p) => p.id))
  const authored = paths.filter((p) => overlayIds.has(p.id)).length

  const output = {
    version: 1,
    generatedBy: 'scripts/bake-territory-outlines.mjs',
    width: transform.width,
    height: transform.height,
    labels,
    paths,
  }
  writeFileSync(bakedPath, `${JSON.stringify(output, null, 2)}\n`)

  console.log(
    `baked ${paths.length} territory paths (${authored} from geometry rings, ${paths.length - authored} svg stubs) → ${bakedPath} [${transform.width}×${transform.height}]` +
      ` (dots offset ${fmt(transform.offsetX)},${fmt(transform.offsetY)}; scale ${fmt(transform.scale)}; ${placedLabels} labels)`,
  )
}

bake()
