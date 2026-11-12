/**
 * Stitch authored (unbaked) board geometry into closed Pixi path `d` strings,
 * fill missing territory loops with on-the-fly hex stubs at label centroids,
 * normalize from the dots' bounding box, then write the baked geometry
 * component embedded on GameConfig as `geometry`.
 *
 * The baked document is flattened (powers/units/territories/structures at the
 * geometry root) and wrapped as a component: `{ "geometry": { ... } }`.
 *
 * Run via `npm run bake:territory-paths` (also hooked from predev / prebuild).
 * Discovers every `src/data/unbaked_aa_{edition}.json` and writes
 * `config/components/{edition}/geometry.json` (catalog ids from that edition's
 * `base.json`). Symbol SVGs are resolved by catalog display name so unit id
 * layouts can differ across editions.
 *
 * Bake space (territories):
 *   1. offset so (minX, minY) → (0, 0)
 *   2. uniform scale so maxY → NORMALIZED_HEIGHT (width → 0–N)
 */
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const dataDir = join(root, 'src/data')
const componentsDir = join(root, '../config/components')

/** Catalog unit display name → source SVG and chip slot aspect (2 = naval). */
const UNIT_SYMBOL_BY_NAME = {
  Infantry: { file: 'infantry.svg', aspect: 1 },
  Artillery: { file: 'artillery.svg', aspect: 1 },
  Tank: { file: 'tank.svg', aspect: 1 },
  'Antiaircraft Artillery': { file: 'antiaircraft-artillery.svg', aspect: 1 },
  Fighter: { file: 'fighter.svg', aspect: 1 },
  Bomber: { file: 'heavy-bomber.svg', aspect: 1 },
  Submarine: { file: 'submarine.svg', aspect: 2 },
  Destroyer: { file: 'destroyer.svg', aspect: 2 },
  Cruiser: { file: 'cruiser.svg', aspect: 2 },
  'Aircraft Carrier': { file: 'aircraft-carrier.svg', aspect: 2 },
  Battleship: { file: 'battleship.svg', aspect: 2 },
  Transport: { file: 'transport.svg', aspect: 2 },
}

/** Catalog structure display name → source SVG. */
const STRUCTURE_SYMBOL_BY_NAME = {
  'Industrial Complex': { file: 'factory.svg', aspect: 1 },
}

const UNBAKED_RE = /^unbaked_aa_(.+)\.json$/

function discoverEditions() {
  return readdirSync(dataDir)
    .flatMap((file) => {
      const match = UNBAKED_RE.exec(file)
      if (!match) return []
      const id = match[1]
      return [
        {
          id,
          unbakedPath: join(dataDir, file),
          baseComponentPath: join(componentsDir, id, 'base.json'),
          geometryComponentPath: join(componentsDir, id, 'geometry.json'),
        },
      ]
    })
    .sort((a, b) => a.id.localeCompare(b.id))
}

/**
 * Catalog power id → presentation colors ([`PowerGeometry`] OpenAPI).
 * Explicit values only — no bake-time darken. Neutrals are not powers.
 */
const POWER_COLORS = {
  0: {
    base: '#c45c4a',
    chip_fill: '#a14b3d',
    territory_popover_stripe: '#c45c4a',
  },
  1: {
    base: '#4a4a4a',
    chip_fill: '#3d3d3d',
    territory_popover_stripe: '#4a4a4a',
  },
  2: {
    base: '#f0ed90',
    chip_fill: '#c5c276',
    territory_popover_stripe: '#adab68',
  },
  3: {
    base: '#ca9c03',
    chip_fill: '#a68002',
    territory_popover_stripe: '#ca9c03',
  },
  4: {
    base: '#2d9941',
    chip_fill: '#257d35',
    territory_popover_stripe: '#2d9941',
  },
}

/** Destination vertical extent after normalize (SVG user units). */
const NORMALIZED_HEIGHT = 100

/**
 * Pointy-top hex radius (center → vertex) for territories that lack an authored
 * ring. Matches the former `aa_1942.svg` placeholders.
 */
const STUB_HEX_RADIUS = 8.94

const TOKEN_RE = /[MLCZ]|[-+]?(?:\d*\.\d+|\d+)(?:[eE][-+]?\d+)?/gi

function fmt(n) {
  return (Math.round(n * 100) / 100).toFixed(2)
}

function parsePathCommands(d) {
  const tokens = d.match(TOKEN_RE)
  if (!tokens) throw new Error(`empty path: ${d}`)
  const cmds = []
  let i = 0
  while (i < tokens.length) {
    const cmd = tokens[i++].toUpperCase()
    if (cmd === 'Z') {
      cmds.push({ cmd: 'Z', pts: [] })
    } else if (cmd === 'M' || cmd === 'L') {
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

/** Split a compound `d` into closed/open subpath strings (each may end with Z). */
function splitSubpaths(d) {
  const cmds = parsePathCommands(d)
  if (cmds.length === 0) return []
  const subpaths = []
  let current = []
  for (const c of cmds) {
    if (c.cmd === 'M' && current.length > 0) {
      subpaths.push(current)
      current = [c]
    } else {
      current.push(c)
    }
  }
  if (current.length > 0) subpaths.push(current)
  return subpaths.map((sub) => {
    const parts = []
    let closed = false
    for (const c of sub) {
      if (c.cmd === 'Z') {
        closed = true
        continue
      }
      if (c.cmd === 'M' || c.cmd === 'L') {
        const [x, y] = c.pts[0]
        parts.push(`${c.cmd} ${fmt(x)} ${fmt(y)}`)
      } else {
        const [cp1, cp2, end] = c.pts
        parts.push(
          `C ${fmt(cp1[0])} ${fmt(cp1[1])},` +
            ` ${fmt(cp2[0])} ${fmt(cp2[1])},` +
            ` ${fmt(end[0])} ${fmt(end[1])}`,
        )
      }
    }
    const joined = parts.join(' ')
    return closed ? `${joined} Z` : joined
  })
}

function reversePathD(d) {
  const cmds = parsePathCommands(d).filter((c) => c.cmd !== 'Z')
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

/** Rings for a territory: wrap legacy flat `string[]` as a single ring. */
function territoryRings(territoryDots, territoryId) {
  const raw = territoryDots[String(territoryId)]
  if (!Array.isArray(raw) || raw.length === 0) return []
  if (typeof raw[0] === 'string') return [raw]
  return raw.filter((ring) => Array.isArray(ring) && ring.length >= 3)
}

function buildRingOutlineD(order, sections, dots) {
  if (!order || order.length < 3) return null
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
  const sections = Object.values(payload.borderSections ?? {})
  const dots = new Map((payload.dots ?? []).map((d) => [d.id, d]))
  for (const key of Object.keys(payload.territoryDots ?? {})) {
    const id = Number(key)
    if (!Number.isFinite(id)) continue
    const rings = territoryRings(payload.territoryDots, id)
    const parts = []
    for (const order of rings) {
      const d = buildRingOutlineD(order, sections, dots)
      if (d) parts.push(d)
    }
    if (parts.length > 0) out.push({ id, d: parts.join(' ') })
  }
  return out
}

/** Pointy-top hex centered on a label, used when no authored ring exists. */
function stubHexPath(cx, cy) {
  const halfW = (Math.sqrt(3) / 2) * STUB_HEX_RADIUS
  const halfH = STUB_HEX_RADIUS / 2
  const verts = [
    [cx + halfW, cy + halfH],
    [cx, cy + STUB_HEX_RADIUS],
    [cx - halfW, cy + halfH],
    [cx - halfW, cy - halfH],
    [cx, cy - STUB_HEX_RADIUS],
    [cx + halfW, cy - halfH],
  ]
  return (
    `M ${fmt(verts[0][0])} ${fmt(verts[0][1])} ` +
    verts
      .slice(1)
      .map(([x, y]) => `L ${fmt(x)} ${fmt(y)}`)
      .join(' ') +
    ' Z'
  )
}

/**
 * One path per labeled territory: authored rings when present, otherwise a hex
 * stub at the label centroid. Unlabeled catalog ids are skipped.
 */
function territoryPathsWithStubs(overlays, labels) {
  const byId = new Map(overlays.map((p) => [p.id, p.d]))
  const paths = []
  for (let id = 0; id < labels.length; id++) {
    const label = labels[id]
    if (!Array.isArray(label) || label.length < 2) continue
    const authored = byId.get(id)
    if (authored !== undefined) {
      paths.push({ id, d: authored })
      continue
    }
    const cx = Number(label[0])
    const cy = Number(label[1])
    if (!Number.isFinite(cx) || !Number.isFinite(cy)) {
      throw new Error(`label ${id} has non-finite coordinates`)
    }
    paths.push({ id, d: stubHexPath(cx, cy) })
  }
  return paths.sort((a, b) => a.id - b.id)
}

/**
 * Axis-aligned bounds of editor dots. Source space for normalize.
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

function normalizeSubpathD(d, offsetX, offsetY, scale) {
  const closed = /\s*Z\s*$/i.test(d)
  const body = d.replace(/\s*Z\s*$/i, '').trim()
  const cmds = parsePathCommands(body).filter((c) => c.cmd !== 'Z')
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

/** Normalize a possibly compound path (multiple `M…Z` subpaths). */
function normalizePathD(d, offsetX, offsetY, scale) {
  return splitSubpaths(d)
    .map((sub) => normalizeSubpathD(sub, offsetX, offsetY, scale))
    .join(' ')
}

/**
 * Exact axis-aligned bounds of an SVG path from vertices and cubic controls.
 * Returns `[minX, minY, maxX, maxY]` using the same rounding as path coords.
 */
function pathBBox(d) {
  const cmds = parsePathCommands(d).filter((c) => c.cmd !== 'Z')
  let minX = Infinity
  let minY = Infinity
  let maxX = -Infinity
  let maxY = -Infinity
  for (const c of cmds) {
    for (const [x, y] of c.pts) {
      if (x < minX) minX = x
      if (y < minY) minY = y
      if (x > maxX) maxX = x
      if (y > maxY) maxY = y
    }
  }
  if (!Number.isFinite(minX) || !(maxX > minX) || !(maxY > minY)) {
    throw new Error(`path has no positive span for bbox: ${d}`)
  }
  return [Number(fmt(minX)), Number(fmt(minY)), Number(fmt(maxX)), Number(fmt(maxY))]
}

function normalizeTerritoryPaths(paths, transform) {
  const { offsetX, offsetY, scale } = transform
  return paths.map((p) => ({
    id: p.id,
    d: normalizePathD(p.d, offsetX, offsetY, scale),
  }))
}

function territoryCatalog(paths, labels, hitzonesById = new Map()) {
  const ids = new Set()
  for (const p of paths) ids.add(p.id)
  for (let i = 0; i < labels.length; i++) {
    if (labels[i] != null) ids.add(i)
  }
  const pathById = new Map(paths.map((p) => [p.id, p.d]))
  const territories = {}
  for (const id of [...ids].sort((a, b) => a - b)) {
    const entry = {}
    const label = labels[id]
    if (Array.isArray(label)) entry.label = label
    const path = pathById.get(id)
    if (typeof path === 'string') {
      entry.path = path
      entry.bbox = pathBBox(path)
    }
    const hitzone = hitzonesById.get(id)
    if (typeof hitzone === 'string' && hitzone.length > 0) entry.hitzone = hitzone
    if (entry.label || entry.path) territories[String(id)] = entry
  }
  return territories
}

function parseSymbolSvg(svg, file) {
  const viewBoxMatch = /viewBox="([^"]+)"/.exec(svg)
  const pathMatch = /\sd="([^"]+)"/.exec(svg)
  if (!viewBoxMatch || !pathMatch) {
    throw new Error(`${file} is missing viewBox or path data`)
  }
  return { view_box: viewBoxMatch[1], path: pathMatch[1] }
}

function sortIdKeys(record) {
  const out = {}
  for (const id of Object.keys(record).sort((a, b) => Number(a) - Number(b))) {
    out[id] = record[id]
  }
  return out
}

function symbolsFor(collection, nameById, specsByName, iconsDir, label) {
  const out = {}
  for (const id of Object.keys(collection ?? {})) {
    const name = nameById[id]?.name
    const spec = name ? specsByName[name] : undefined
    if (!spec) {
      throw new Error(
        `bake refused: no ${label} presentation for catalog id ${id}` +
          (name ? ` (name "${name}")` : ' (missing strings name)'),
      )
    }
    const file = join(iconsDir, spec.file)
    const parsed = parseSymbolSvg(readFileSync(file, 'utf8'), spec.file)
    out[id] = { aspect: spec.aspect, view_box: parsed.view_box, path: parsed.path }
  }
  return sortIdKeys(out)
}

function powerColors(powers) {
  const out = {}
  for (const id of Object.keys(powers ?? {})) {
    const colors = POWER_COLORS[Number(id)] ?? POWER_COLORS[id]
    if (!colors) {
      throw new Error(`bake refused: no color for power catalog id ${id}`)
    }
    out[id] = {
      base: colors.base,
      chip_fill: colors.chip_fill,
      territory_popover_stripe: colors.territory_popover_stripe,
    }
  }
  return sortIdKeys(out)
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

function normalizeHitzones(raw, transform) {
  const { offsetX, offsetY, scale } = transform
  const byId = new Map()
  if (raw === null || typeof raw !== 'object') return byId
  for (const [key, value] of Object.entries(raw)) {
    const id = Number(key)
    if (!Number.isFinite(id) || typeof value !== 'string' || value.length === 0) continue
    let d = value.trim()
    if (!/\s*Z\s*$/i.test(d)) d = `${d} Z`
    byId.set(id, normalizePathD(d, offsetX, offsetY, scale))
  }
  return byId
}

function bakeEdition(edition) {
  const payload = JSON.parse(readFileSync(edition.unbakedPath, 'utf8'))
  const bounds = dotsBounds(payload.dots)
  const transform = normalizeTransform(bounds)
  const overlays = buildTerritoryOutlines(payload)
  const merged = territoryPathsWithStubs(overlays, payload.labels ?? [])
  const paths = normalizeTerritoryPaths(merged, transform)
  const labels = normalizeLabels(payload.labels, transform)
  const hitzonesById = normalizeHitzones(payload.hitzones, transform)
  const placedLabels = labels.filter((pos) => pos != null).length
  // Tokens / structures / name labels all key off this array by territory id.
  // An empty bake used to succeed silently and hide every unit on the board.
  if (placedLabels === 0) {
    throw new Error(
      `bake refused (${edition.id}): unbaked geometry has no label positions (got ${labels.length} slots). ` +
        'Unit chips render at label centroids — restore labels before baking.',
    )
  }
  if (labels.length < paths.length) {
    throw new Error(
      `bake refused (${edition.id}): labels length ${labels.length} < paths length ${paths.length}`,
    )
  }

  const overlayIds = new Set(overlays.map((p) => p.id))
  const authored = paths.filter((p) => overlayIds.has(p.id)).length
  const stubs = paths.length - authored

  const base = JSON.parse(readFileSync(edition.baseComponentPath, 'utf8'))
  const rules = base.rules ?? {}
  const catalogs = base.strings?.en?.catalogs ?? {}
  const geometry = {
    width: transform.width,
    height: transform.height,
    powers: powerColors(rules.powers),
    units: symbolsFor(rules.units, catalogs.units ?? {}, UNIT_SYMBOL_BY_NAME, dataDir, 'unit'),
    territories: territoryCatalog(paths, labels, hitzonesById),
    structures: symbolsFor(
      rules.structures,
      catalogs.structures ?? {},
      STRUCTURE_SYMBOL_BY_NAME,
      dataDir,
      'structure',
    ),
  }
  const output = { geometry }
  mkdirSync(dirname(edition.geometryComponentPath), { recursive: true })
  writeFileSync(edition.geometryComponentPath, `${JSON.stringify(output, null, 2)}\n`)

  console.log(
    `[${edition.id}] baked ${paths.length} territory paths (${authored} from geometry rings, ${stubs} hex stubs), ` +
      `${Object.keys(geometry.units).length} units, ${Object.keys(geometry.structures).length} structures, ` +
      `${Object.keys(geometry.powers).length} powers → ${edition.geometryComponentPath} [${transform.width}×${transform.height}]` +
      ` (dots offset ${fmt(transform.offsetX)},${fmt(transform.offsetY)}; scale ${fmt(transform.scale)}; ${placedLabels} labels)`,
  )
}

function bake() {
  const editions = discoverEditions()
  if (editions.length === 0) {
    throw new Error(`no unbaked_aa_*.json files under ${dataDir}`)
  }
  for (const edition of editions) {
    bakeEdition(edition)
  }
}

export {
  fmt,
  normalizePathD,
  parsePathCommands,
  pathBBox,
  splitSubpaths,
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  bake()
}
