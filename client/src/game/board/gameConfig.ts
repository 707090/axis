import type {
  AllianceId,
  Catalogs,
  PowerId,
  Ruleset,
  RulesetFile,
  StructureId,
  Territory,
  TerritoryId,
  TerritoryTrait,
  UnitDomain,
  UnitId,
  UnitStackIds,
} from '../api/types'
import { territoryIpc, territoryKind, territoryTraits } from './types'

/** Ascending numeric catalog ids from a map-keyed collection (`"0"`, `"1"`, …). */
export function catalogEntryIds(collection: Record<string, unknown> | readonly unknown[]): number[] {
  if (Array.isArray(collection)) {
    return collection.map((_, id) => id)
  }
  return Object.keys(collection)
    .map((key) => Number(key))
    .filter((id) => Number.isInteger(id) && id >= 0)
    .sort((a, b) => a - b)
}

export const NEUTRAL_SEA = '#66acdb'
/** Uncontrolled land (true neutrals / unowned) — light gray, not a warning red. */
export const UNOWNED_LAND = '#d4d4d4'

/** Readable text fill for a power (or other) hex background. */
export function contrastInk(hex: string): number {
  const raw = hex.startsWith('#') ? hex.slice(1) : hex
  if (raw.length !== 6) return 0x111111
  const r = Number.parseInt(raw.slice(0, 2), 16)
  const g = Number.parseInt(raw.slice(2, 4), 16)
  const b = Number.parseInt(raw.slice(4, 6), 16)
  // Relative luminance (sRGB approx.)
  const luminance = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255
  return luminance > 0.55 ? 0x111111 : 0xffffff
}

/** Slightly darken a `#rrggbb` power color for stack / structure chips. */
export function darkenHex(hex: string, factor = 0.82): string {
  const raw = hex.startsWith('#') ? hex.slice(1) : hex
  if (raw.length !== 6) return hex
  const channel = (start: number) =>
    Math.max(0, Math.min(255, Math.round(Number.parseInt(raw.slice(start, start + 2), 16) * factor)))
      .toString(16)
      .padStart(2, '0')
  return `#${channel(0)}${channel(2)}${channel(4)}`
}

/** Short map labels for stack tokens (Inf, DD, …). */
const UNIT_ABBREV: Record<number, string> = {
  0: 'Inf',
  1: 'Art',
  2: 'Tnk',
  3: 'AAA',
  4: 'Ftr',
  5: 'Bmb',
  6: 'Sub',
  7: 'DD',
  8: 'CA',
  9: 'CV',
  10: 'BB',
  11: 'Trn',
}

/** Short map labels for structure tokens (IC, …). */
const STRUCTURE_ABBREV: Record<number, string> = {
  0: 'IC',
}

/** Named catalog entry in a strings pack (display names only). */
export type CatalogNamedEntry = {
  name: string
}

/** Locale display strings for catalog entities — same shape as `engine/config/strings/*.en.json`. */
export type CatalogStringsFile = {
  catalogs: {
    alliances: Record<string, CatalogNamedEntry>
    powers: Record<string, CatalogNamedEntry>
    units: Record<string, CatalogNamedEntry>
    territories: Record<string, CatalogNamedEntry>
    structures: Record<string, CatalogNamedEntry>
  }
}

/**
 * Immutable playtime ruleset: catalogs + board/rules + display strings. The player
 * view loads one instance from a config URL and passes that same reference down.
 * Effects close over it. Replacing the instance would be the player view's responsibility.
 */
export class GameConfig {
  private readonly file: RulesetFile
  private readonly stringsDoc: CatalogStringsFile
  private readonly adjacency: ReadonlyMap<number, readonly number[]>

  private constructor(file: RulesetFile, strings: CatalogStringsFile) {
    freezeValue(file)
    freezeValue(strings)
    this.file = file
    this.stringsDoc = strings
    this.adjacency = buildAdjacency(file.ruleset.board.edges ?? [])
    Object.freeze(this)
  }

  /** Build from already-parsed RulesetFile + strings document (tests / offline). */
  static fromJson(data: RulesetFile, strings: CatalogStringsFile): GameConfig {
    if (!data.catalogs || !data.ruleset) {
      throw new Error('RulesetFile is missing catalogs or ruleset')
    }
    if (!strings?.catalogs) {
      throw new Error('Catalog strings document is missing catalogs')
    }
    return new GameConfig(data, strings)
  }

  /**
   * Fetch RulesetFile JSON from `url`, then sibling strings by convention
   * (`/rulesets/aa_1942.json` → `/strings/aa_1942.en.json`).
   */
  static async load(url: string): Promise<GameConfig> {
    const base = import.meta.env?.BASE_URL ?? '/'
    const href = resolveAgainstBase(base, url)

    const res = await fetch(href)
    if (!res.ok) {
      throw new Error(`Failed to load game config from ${href}: ${res.status} ${res.statusText}`)
    }
    const data = (await res.json()) as Partial<RulesetFile>
    if (!data.catalogs || typeof data.catalogs !== 'object') {
      throw new Error(`Game config at ${href} is missing catalogs`)
    }
    if (!data.ruleset || typeof data.ruleset !== 'object') {
      throw new Error(`Game config at ${href} is missing ruleset`)
    }

    const stringsHref = stringsUrlForRuleset(href)
    const stringsRes = await fetch(stringsHref)
    if (!stringsRes.ok) {
      throw new Error(
        `Failed to load catalog strings from ${stringsHref}: ${stringsRes.status} ${stringsRes.statusText}`,
      )
    }
    const strings = (await stringsRes.json()) as Partial<CatalogStringsFile>
    if (!strings.catalogs || typeof strings.catalogs !== 'object') {
      throw new Error(`Catalog strings at ${stringsHref} is missing catalogs`)
    }
    return new GameConfig(data as RulesetFile, strings as CatalogStringsFile)
  }

  get catalogs(): Catalogs {
    return this.file.catalogs
  }

  get ruleset(): Ruleset {
    return this.file.ruleset
  }

  /** Frozen catalog display-strings document. */
  get strings(): CatalogStringsFile {
    return this.stringsDoc
  }

  /** Presentation asset URL from the ruleset, when set. */
  get geometryUrl(): string | undefined {
    return this.file.ruleset.geometry_url
  }

  powerName(id: PowerId | null | undefined): string {
    if (id === null || id === undefined) return '—'
    return this.stringsDoc.catalogs.powers[String(id)]?.name ?? `Power ${id}`
  }

  allianceName(id: AllianceId | null | undefined): string {
    if (id === null || id === undefined) return '—'
    return this.stringsDoc.catalogs.alliances[String(id)]?.name ?? `Alliance ${id}`
  }

  unitName(id: UnitId): string {
    return this.stringsDoc.catalogs.units[String(id)]?.name ?? `Unit ${id}`
  }

  /** True when the catalog unit declares the given marker ability tag (e.g. StrategicBomber). */
  unitHasAbility(id: UnitId, tag: string): boolean {
    const unit = this.file.catalogs.units[id]
    if (!unit) return false
    return unit.abilities.some((entry) => {
      const base = entry.ability as { ability?: unknown } | undefined
      return base !== undefined && base !== null && typeof base === 'object' && base.ability === tag
    })
  }

  unitIsStrategicBomber(id: UnitId): boolean {
    return this.unitHasAbility(id, 'StrategicBomber')
  }

  /** Catalog unit that provides AntiAircraft (ground AAA and facility-AA silhouette). */
  antiAircraftUnitId(): UnitId | null {
    for (const id of catalogEntryIds(this.file.catalogs.units)) {
      if (this.unitHasAbility(id, 'AntiAircraft')) return id
    }
    return null
  }

  unitAbbrev(id: UnitId): string {
    return UNIT_ABBREV[id] ?? `U${id}`
  }

  unitCost(id: UnitId): number {
    return this.file.catalogs.units[id]?.stats.cost ?? 0
  }

  unitDomain(id: UnitId): UnitDomain | undefined {
    return this.file.catalogs.units[id]?.domain
  }

  unitMovement(id: UnitId): number {
    return this.file.catalogs.units[id]?.stats.movement ?? 0
  }

  structureName(id: StructureId): string {
    return this.stringsDoc.catalogs.structures[String(id)]?.name ?? `Structure ${id}`
  }

  structureAbbrev(id: StructureId): string {
    return STRUCTURE_ABBREV[id] ?? `S${id}`
  }

  structureCost(id: StructureId): number {
    return this.file.catalogs.structures[id]?.cost ?? 0
  }

  adjacentTerritories(id: TerritoryId): TerritoryId[] {
    return [...(this.adjacency.get(id) ?? [])]
  }

  territory(id: TerritoryId): Territory | undefined {
    return this.file.catalogs.territories[id]
  }

  describeTerritory(id: TerritoryId): {
    name: string
    kind: 'Land' | 'Sea'
    ipc: number
    traits: TerritoryTrait[]
  } {
    const territory = this.territory(id)
    if (!territory) {
      return { name: `Territory ${id}`, kind: 'Land', ipc: 0, traits: [] }
    }
    return {
      name: this.stringsDoc.catalogs.territories[String(id)]?.name ?? `Territory ${id}`,
      kind: territoryKind(territory),
      ipc: territoryIpc(territory),
      traits: [...territoryTraits(territory)],
    }
  }

  hasTrait(id: TerritoryId, trait: TerritoryTrait): boolean {
    const territory = this.territory(id)
    return territory !== undefined && territoryTraits(territory).includes(trait)
  }

  formatStack(stack: UnitStackIds): string {
    const power = this.powerName(stack.power)
    const unit = this.unitName(stack.unit)
    const count = stack.count
    const cargo = stack.abilities.cargo
    if (cargo !== undefined) {
      const cargoText = cargo.map((entry) => this.formatStack(entry)).join('; ')
      return cargoText
        ? `${power} ${unit}×${count} (cargo: ${cargoText})`
        : `${power} ${unit}×${count}`
    }
    const fuel = stack.abilities.fuel
    if (fuel !== undefined) {
      return `${power} ${unit}×${count} (fuel ${fuel})`
    }
    return `${power} ${unit}×${count}`
  }
}

function resolveAgainstBase(base: string, url: string): string {
  if (/^(https?:)?\/\//i.test(url)) return url
  return `${base.endsWith('/') ? base : `${base}/`}${url.replace(/^\//, '')}`
}

/** `/rulesets/aa_1942.json` → `/strings/aa_1942.en.json` (path convention). */
function stringsUrlForRuleset(rulesetHref: string): string {
  const replaced = rulesetHref.replace(/\/rulesets\/([^/?#]+)\.json(\?[^#]*)?(#.*)?$/i, '/strings/$1.en.json$2$3')
  if (replaced !== rulesetHref) return replaced
  const qIndex = rulesetHref.indexOf('?')
  const hIndex = rulesetHref.indexOf('#')
  let path = rulesetHref
  let suffix = ''
  if (qIndex >= 0) {
    path = rulesetHref.slice(0, qIndex)
    suffix = rulesetHref.slice(qIndex)
  } else if (hIndex >= 0) {
    path = rulesetHref.slice(0, hIndex)
    suffix = rulesetHref.slice(hIndex)
  }
  const slash = path.lastIndexOf('/')
  const file = slash >= 0 ? path.slice(slash + 1) : path
  const stem = file.replace(/\.json$/i, '') || 'ruleset'
  const dir = slash >= 0 ? path.slice(0, slash) : ''
  return `${dir}/../strings/${stem}.en.json${suffix}`
}

function freezeValue(value: unknown): void {
  if (value === null || typeof value !== 'object' || Object.isFrozen(value)) return
  Object.freeze(value)
  for (const child of Object.values(value as Record<string, unknown>)) freezeValue(child)
}

function buildAdjacency(edges: ReadonlyArray<readonly [number, number]>): ReadonlyMap<number, readonly number[]> {
  const neighbors = new Map<number, Set<number>>()
  for (const [left, right] of edges) {
    if (!neighbors.has(left)) neighbors.set(left, new Set())
    if (!neighbors.has(right)) neighbors.set(right, new Set())
    neighbors.get(left)!.add(right)
    neighbors.get(right)!.add(left)
  }
  return new Map(
    [...neighbors.entries()].map(([id, adjacent]) => [id, Object.freeze([...adjacent].sort((a, b) => a - b))]),
  )
}
