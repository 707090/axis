import type { GameState, MoveAction, TerritoryId, UnitMove, UnitStack } from '../api/types'
import { stackCount, stackUnit, type GameConfig } from '../board/gameConfig'
import type { Geometry } from '../board/geometry'
import type { CombatOrderKind } from './types'
import bombSvg from './icons/bomb.svg?raw'
import loadSvg from './icons/load.svg?raw'
import unloadSvg from './icons/unload.svg?raw'
import { TerritoryMini } from './TerritoryMini'
import './PathMinis.css'

function CargoArrow({ kind }: { kind: 'Load' | 'Unload' }) {
  const label = kind === 'Load' ? 'Load' : 'Unload'
  return (
    <span
      className="path-cargo-arrow"
      role="img"
      aria-label={label}
      dangerouslySetInnerHTML={{ __html: kind === 'Load' ? loadSvg : unloadSvg }}
    />
  )
}

function BombIcon() {
  return (
    <span
      className="path-bomb-icon"
      role="img"
      aria-label="Strategic bombing"
      dangerouslySetInnerHTML={{ __html: bombSvg }}
    />
  )
}

function UnitGlyph({
  gameConfig,
  geometry,
  unitId,
  size = 14,
}: {
  gameConfig: GameConfig
  geometry: Geometry
  unitId: number
  size?: number
}) {
  const silhouette = geometry.unitSilhouette(unitId)
  if (!silhouette) {
    return (
      <span className="path-unit-glyph" style={{ fontSize: size * 0.7 }}>
        {gameConfig.unitName(unitId).slice(0, 3)}
      </span>
    )
  }
  return (
    <span
      className={
        silhouette.aspect === 2 ? 'path-unit-icon path-unit-icon-wide' : 'path-unit-icon'
      }
      style={{ width: size * silhouette.aspect, height: size }}
      aria-hidden="true"
      dangerouslySetInnerHTML={{ __html: silhouette.svg }}
    />
  )
}

type ChipKind = 'origin' | 'Travel' | 'Load' | 'Unload'

function stepTitle(
  gameConfig: GameConfig,
  kind: ChipKind,
  territoryId: TerritoryId,
  cargo?: UnitStack,
): string {
  const name = gameConfig.describeTerritory(territoryId).name
  if (kind === 'origin') return name
  if (kind === 'Load' && cargo) {
    return `Load ${gameConfig.unitName(stackUnit(cargo))} ×${stackCount(cargo)} @ ${name}`
  }
  if (kind === 'Unload') return `Unload @ ${name}`
  return name
}

function PathStepChip({
  gameConfig,
  geometry,
  kind,
  territoryId,
  state,
  cargo,
  bomb,
  onContextMenu,
}: {
  gameConfig: GameConfig
  geometry: Geometry
  kind: ChipKind
  territoryId: TerritoryId
  state: GameState
  cargo?: UnitStack
  bomb?: boolean
  onContextMenu?: () => void
}) {
  const isCargo = kind === 'Load' || kind === 'Unload'
  const titleBase = stepTitle(gameConfig, kind, territoryId, cargo)
  const title = bomb ? `Strategic bombing · ${titleBase}` : titleBase
  const hint = onContextMenu ? `${title} · right-click to truncate path here` : title
  const className = [
    'path-step-chip',
    isCargo || bomb ? 'is-accent' : '',
    onContextMenu ? 'is-truncatable' : '',
  ]
    .filter(Boolean)
    .join(' ')

  return (
    <span
      className={className}
      title={hint}
      onContextMenu={
        onContextMenu
          ? (e) => {
              e.preventDefault()
              onContextMenu()
            }
          : undefined
      }
    >
      {isCargo ? <CargoArrow kind={kind} /> : null}
      {bomb && !isCargo ? <BombIcon /> : null}
      <TerritoryMini
        gameConfig={gameConfig}
        geometry={geometry}
        territoryId={territoryId}
        state={state}
        height={22}
      />
      <span className="path-step-name">{gameConfig.describeTerritory(territoryId).name}</span>
      {kind === 'Load' && cargo ? (
        <span
          className="path-step-cargo"
          aria-label={`${gameConfig.unitName(stackUnit(cargo))} ×${stackCount(cargo)}`}
        >
          <UnitGlyph gameConfig={gameConfig} geometry={geometry} unitId={stackUnit(cargo)} size={14} />
          <span className="path-step-cargo-count">{stackCount(cargo)}</span>
        </span>
      ) : null}
    </span>
  )
}

export type PathMinisProps = {
  gameConfig: GameConfig
  geometry: Geometry
  state: GameState
  move: UnitMove
  channel: CombatOrderKind
  /**
   * Truncate inclusive of this index into `move.path` (keeps `path.slice(0, pathIndex)`).
   * Origin chip and the first path step both use `0` (clears the move).
   */
  onTruncateAt?: (pathIndex: number) => void
}

/**
 * Origin + path steps as chips (travel / load / unload).
 * SBR marks the final chip with a bomb icon.
 */
export function PathMinis({
  gameConfig,
  geometry,
  state,
  move,
  channel,
  onTruncateAt,
}: PathMinisProps) {
  const sbr = channel === 'sbr'
  const chips: {
    key: string
    kind: ChipKind
    territoryId: TerritoryId
    cargo?: UnitStack
    /** Argument for `onTruncateAt` / `truncateMovePathAt`. */
    truncateAt: number
    bomb: boolean
  }[] = [
    {
      key: `origin-${move.origin}`,
      kind: 'origin',
      territoryId: move.origin,
      truncateAt: 0,
      bomb: sbr && move.path.length === 0,
    },
  ]
  move.path.forEach((step: MoveAction, i) => {
    chips.push({
      key: `${step.kind}-${step.territory}-${i}`,
      kind: step.kind,
      territoryId: step.territory,
      cargo: step.kind === 'Load' ? step.cargo : undefined,
      truncateAt: i,
      bomb: sbr && i === move.path.length - 1,
    })
  })

  return (
    <span className="path-minis">
      {chips.map((chip, displayIndex) => (
        <span key={chip.key} className="path-minis-hop">
          {displayIndex > 0 ? (
            <span className="path-minis-arrow" aria-hidden="true">
              →
            </span>
          ) : null}
          <PathStepChip
            gameConfig={gameConfig}
            geometry={geometry}
            kind={chip.kind}
            territoryId={chip.territoryId}
            state={state}
            cargo={chip.cargo}
            bomb={chip.bomb}
            onContextMenu={
              onTruncateAt
                ? () => {
                    onTruncateAt(chip.truncateAt)
                  }
                : undefined
            }
          />
        </span>
      ))}
    </span>
  )
}
