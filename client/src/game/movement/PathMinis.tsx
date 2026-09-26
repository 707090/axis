import type { GameState, MoveAction, TerritoryId, UnitMove, UnitStack } from '../api/types'
import {
  describeTerritory,
  stackCount,
  stackUnit,
  unitName,
} from '../board/catalog'
import type { Geometry } from '../board/geometry'
import type { CombatOrderKind } from './types'
import { TerritoryMini } from './TerritoryMini'
import './PathMinis.css'

function CargoArrow({ kind }: { kind: 'Load' | 'Unload' }) {
  const label = kind === 'Load' ? 'Load' : 'Unload'
  return (
    <svg
      className="path-cargo-arrow"
      width={14}
      height={14}
      viewBox="0 0 16 16"
      aria-label={label}
      role="img"
    >
      {kind === 'Load' ? (
        <path
          d="M8 2 v9 M4.5 8.5 L8 12 L11.5 8.5"
          fill="none"
          stroke="currentColor"
          strokeWidth={1.75}
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      ) : (
        <path
          d="M8 14 v-9 M4.5 7.5 L8 4 L11.5 7.5"
          fill="none"
          stroke="currentColor"
          strokeWidth={1.75}
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      )}
    </svg>
  )
}

function BombIcon() {
  return (
    <svg
      className="path-bomb-icon"
      width={14}
      height={14}
      viewBox="0 0 16 16"
      aria-label="Strategic bombing"
      role="img"
    >
      <path
        d="M8 1.5 L8.8 3 M6.8 2.2 L8.6 3.2"
        fill="none"
        stroke="currentColor"
        strokeWidth={1.4}
        strokeLinecap="round"
      />
      <ellipse cx="8" cy="9" rx="4.2" ry="5" fill="none" stroke="currentColor" strokeWidth={1.5} />
      <path
        d="M5.2 13.2 L3.8 15 M8 13.8 L8 15.4 M10.8 13.2 L12.2 15"
        fill="none"
        stroke="currentColor"
        strokeWidth={1.4}
        strokeLinecap="round"
      />
    </svg>
  )
}

function UnitGlyph({
  geometry,
  unitId,
  size = 14,
}: {
  geometry: Geometry
  unitId: number
  size?: number
}) {
  const silhouette = geometry.unitSilhouette(unitId)
  if (!silhouette) {
    return (
      <span className="path-unit-glyph" style={{ fontSize: size * 0.7 }}>
        {unitName(unitId).slice(0, 3)}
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

function stepTitle(kind: ChipKind, territoryId: TerritoryId, cargo?: UnitStack): string {
  const name = describeTerritory(territoryId).name
  if (kind === 'origin') return name
  if (kind === 'Load' && cargo) {
    return `Load ${unitName(stackUnit(cargo))} ×${stackCount(cargo)} @ ${name}`
  }
  if (kind === 'Unload') return `Unload @ ${name}`
  return name
}

function PathStepChip({
  geometry,
  kind,
  territoryId,
  state,
  cargo,
  bomb,
  onContextMenu,
}: {
  geometry: Geometry
  kind: ChipKind
  territoryId: TerritoryId
  state: GameState
  cargo?: UnitStack
  bomb?: boolean
  onContextMenu?: () => void
}) {
  const isCargo = kind === 'Load' || kind === 'Unload'
  const titleBase = stepTitle(kind, territoryId, cargo)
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
      <TerritoryMini geometry={geometry} territoryId={territoryId} state={state} height={22} />
      <span className="path-step-name">{describeTerritory(territoryId).name}</span>
      {kind === 'Load' && cargo ? (
        <span
          className="path-step-cargo"
          aria-label={`${unitName(stackUnit(cargo))} ×${stackCount(cargo)}`}
        >
          <UnitGlyph geometry={geometry} unitId={stackUnit(cargo)} size={14} />
          <span className="path-step-cargo-count">{stackCount(cargo)}</span>
        </span>
      ) : null}
    </span>
  )
}

export type PathMinisProps = {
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
export function PathMinis({ geometry, state, move, channel, onTruncateAt }: PathMinisProps) {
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
