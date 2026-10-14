import type {
  AllianceId,
  CatalogStrings,
  GameConfig as GameConfigDocument,
  GameConfigStrings,
  Options,
  PowerId,
  Rules,
  Setup,
  StructureId,
  Territory,
  TerritoryId,
  TerritoryTrait,
  UnitDomain,
  UnitId,
  UnitStackIds,
} from '../api/types'
import { catalogEntryIds } from './catalogUtil'
import { Geometry } from './geometry'
import { territoryIpc, territoryKind, territoryTraits } from './types'

export { catalogEntryIds, NEUTRAL_SEA, UNOWNED_LAND } from './catalogUtil'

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

/**
 * Immutable playtime config: composed GameConfig document + display strings +
 * presentation geometry. The player view loads one instance and passes that
 * same reference down (or exposes it via GameContext). Effects close over it.
 */
export class GameConfig {
  private readonly file: GameConfigDocument
  readonly strings: CatalogStrings
  /** Presentation geometry built from the document's embedded wire geometry. */
  readonly geometry: Geometry
  private readonly adjacency: ReadonlyMap<number, readonly number[]>

  private constructor(file: GameConfigDocument, strings: CatalogStrings) {
    freezeValue(file)
    freezeValue(strings)
    this.file = file
    this.strings = strings
    this.geometry = Geometry.fromBoardGeometry(file.geometry)
    this.adjacency = buildAdjacency(file.rules.board.edges ?? [])
    Object.freeze(this)
  }

  /** Pick one locale pack from a locale-keyed map (no fallback). */
  static stringsFor(packs: GameConfigStrings | undefined, locale: string): CatalogStrings {
    const pack = packs?.[locale]
    if (!pack?.catalogs) {
      throw new Error(`GameConfig is missing strings locale \`${locale}\``)
    }
    return pack
  }

  /**
   * Build from a composed GameConfig document. Uses `strings[locale]` from the
   * document (serve-one responses contain a single locale key).
   */
  static fromDocument(data: GameConfigDocument, locale: string): GameConfig {
    assertGameConfigDocument(data)
    return new GameConfig(data, GameConfig.stringsFor(data.strings, locale))
  }

  /** Build from an already-parsed GameConfig document + one locale's strings (tests). */
  static fromJson(data: GameConfigDocument, strings: CatalogStrings): GameConfig {
    assertGameConfigDocument(data)
    if (!strings?.catalogs) {
      throw new Error('Catalog strings document is missing catalogs')
    }
    return new GameConfig(data, strings)
  }

  get name(): string {
    return this.file.name ?? ''
  }

  get rules(): Rules {
    return this.file.rules
  }

  get setup(): Setup {
    return this.file.setup
  }

  /** Behavioral flags under `rules.options` (defaults apply when omitted). */
  get options(): Options | undefined {
    return this.file.rules.options
  }

  /** When true, fighter escorts and interceptors participate in SBR. */
  get sbrEscortsInterceptors(): boolean {
    return this.file.rules.options?.sbr_escorts_interceptors ?? false
  }

  /** Wire GameConfig document (for per-game WASM construction). */
  get document(): GameConfigDocument {
    return this.file
  }

  powerName(id: PowerId | null | undefined): string {
    if (id === null || id === undefined) return '—'
    return this.strings.catalogs.powers[String(id)]?.name ?? `Power ${id}`
  }

  allianceName(id: AllianceId | null | undefined): string {
    if (id === null || id === undefined) return '—'
    return this.strings.catalogs.alliances[String(id)]?.name ?? `Alliance ${id}`
  }

  unitName(id: UnitId): string {
    return this.strings.catalogs.units[String(id)]?.name ?? `Unit ${id}`
  }

  /** True when the catalog unit declares the given marker ability tag (e.g. StrategicBomber). */
  unitHasAbility(id: UnitId, tag: string): boolean {
    const unit = this.file.rules.units?.[id]
    if (!unit) return false
    return unit.abilities.some((entry) => {
      const base = entry.ability as { ability?: unknown } | undefined
      return base !== undefined && base !== null && typeof base === 'object' && base.ability === tag
    })
  }

  unitIsStrategicBomber(id: UnitId): boolean {
    return this.unitHasAbility(id, 'StrategicBomber')
  }

  unitIsBomberEscort(id: UnitId): boolean {
    return this.unitHasAbility(id, 'BomberEscort')
  }

  unitIsBomberInterceptor(id: UnitId): boolean {
    return this.unitHasAbility(id, 'BomberInterceptor')
  }

  /** Units that may enter the SBR combat-move channel (bombers, or escorts when the option is on). */
  unitCanStrategicBomb(id: UnitId, sbrEscortsInterceptors: boolean | undefined): boolean {
    return this.unitIsStrategicBomber(id) || (Boolean(sbrEscortsInterceptors) && this.unitIsBomberEscort(id))
  }

  /** Catalog unit that provides AntiAircraft (ground AAA and facility-AA silhouette). */
  antiAircraftUnitId(): UnitId | null {
    for (const id of catalogEntryIds(this.file.rules.units ?? {})) {
      if (this.unitHasAbility(id, 'AntiAircraft')) return id
    }
    return null
  }

  unitAbbrev(id: UnitId): string {
    return this.strings.catalogs.units[String(id)]?.abbrev ?? `U${id}`
  }

  unitCost(id: UnitId): number {
    return this.file.rules.units?.[id]?.stats.cost ?? 0
  }

  unitDomain(id: UnitId): UnitDomain | undefined {
    return this.file.rules.units?.[id]?.domain
  }

  unitMovement(id: UnitId): number {
    return this.file.rules.units?.[id]?.stats.movement ?? 0
  }

  structureName(id: StructureId): string {
    return this.strings.catalogs.structures[String(id)]?.name ?? `Structure ${id}`
  }

  structureAbbrev(id: StructureId): string {
    return this.strings.catalogs.structures[String(id)]?.abbrev ?? `S${id}`
  }

  structureCost(id: StructureId): number {
    return this.file.rules.structures?.[id]?.cost ?? 0
  }

  adjacentTerritories(id: TerritoryId): TerritoryId[] {
    return [...(this.adjacency.get(id) ?? [])]
  }

  territory(id: TerritoryId): Territory | undefined {
    return this.file.rules.board.territories?.[id]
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
      name: this.strings.catalogs.territories[String(id)]?.name ?? `Territory ${id}`,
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

function assertGameConfigDocument(data: GameConfigDocument): void {
  if (typeof data.name !== 'string' || data.name.length === 0) {
    throw new Error('GameConfig is missing name')
  }
  if (!data.rules || typeof data.rules !== 'object') {
    throw new Error('GameConfig is missing rules')
  }
  if (!data.setup || typeof data.setup !== 'object') {
    throw new Error('GameConfig is missing setup')
  }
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
