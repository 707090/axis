import { catalogEntryIds, type GameConfig } from '../game/board/gameConfig'

export type TerritoryOption = {
  id: number
  label: string
  name: string
  kind: 'Land' | 'Sea'
}

export function territoryOptions(gameConfig: GameConfig): TerritoryOption[] {
  return catalogEntryIds(gameConfig.rules.board.territories ?? {}).map((id) => {
    const info = gameConfig.describeTerritory(id)
    return {
      id,
      name: info.name,
      label: `${id}: ${info.name}`,
      kind: info.kind,
    }
  })
}

export function sortOptionsByName(
  options: TerritoryOption[],
): TerritoryOption[] {
  return [...options].sort((a, b) =>
    a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }),
  )
}

/** Split options into in-progress (id order) and closed-ring (A–Z) groups. */
export function partitionTerritoryOptions(
  options: readonly TerritoryOption[],
  closedRingIds: ReadonlySet<number>,
): {
  inProgress: TerritoryOption[]
  completeRings: TerritoryOption[]
} {
  const inProgress: TerritoryOption[] = []
  const completeRings: TerritoryOption[] = []
  for (const opt of options) {
    if (closedRingIds.has(opt.id)) completeRings.push(opt)
    else inProgress.push(opt)
  }
  return {
    inProgress,
    completeRings: sortOptionsByName(completeRings),
  }
}
