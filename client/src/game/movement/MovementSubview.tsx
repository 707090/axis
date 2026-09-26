import type { GameState, TerritoryId, UnitMove, UnitStack } from '../api/types'
import { DockHeader } from '../ui/DockHeader'
import { MovementPanel, type MovementPanelProps } from './MovementPanel'
import {
  isMovePhase,
  type CargoPickState,
  type CombatOrderKind,
  type DraftSlotKey,
  type MoveDraftAction,
  type SelectedStack,
} from './moveQueue'
import './MovementSubview.css'

export type MovementSubviewProps = {
  state: GameState
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
} & Omit<MovementPanelProps, 'state'>

function phaseTitle(phase: GameState['phase']): string {
  switch (phase) {
    case 'CombatMove':
      return 'Combat Move'
    case 'NoncombatMove':
      return 'Noncombat Move'
    case 'StrandedAircraftLanding':
      return 'Land aircraft'
    default:
      return 'Move'
  }
}

function queuedCount(draft: MoveDraftAction | null): number {
  if (!draft) return 0
  const assault = draft.moves.length
  const sbr = draft.kind === 'CombatMove' ? draft.strategic_bombing_moves.length : 0
  return assault + sbr
}

/**
 * Bottom-dock shell for Combat Move / Noncombat / Stranded.
 * v1 wiring reuses {@link MovementPanel} body; later todos replace cream chrome / path chips.
 */
export function MovementSubview({
  state,
  compact,
  collapsed,
  onExpandedChange,
  selectedTerritoryId,
  selectedStack,
  selectedDraftMove,
  cargoPick,
  draft,
  draftEntries,
  remainingCount,
  destinationsForStack,
  combatOrderKind,
  busy,
  canAct,
  onSelectStack,
  onSetCombatOrderKind,
  onSetDestination,
  onRemoveDraftMove,
  onRemoveLastStep,
  onConfirmCargoLoad,
  onCancelCargoPick,
  onBeginLoadAt,
  onUnloadAt,
  onClearDraft,
  onMove,
}: MovementSubviewProps) {
  if (!isMovePhase(state.phase)) return null

  const title = phaseTitle(state.phase)
  const count = queuedCount(draft)

  if (collapsed) {
    return (
      <div className="movement-dock-collapsed">
        <strong>{title}</strong>
        <span className="movement-dock-collapsed-meta">
          {count === 0 ? 'No moves yet' : `${count} queued`}
        </span>
      </div>
    )
  }

  const panelProps: MovementPanelProps = {
    state,
    selectedTerritoryId,
    selectedStack,
    selectedDraftMove,
    cargoPick,
    draft,
    draftEntries,
    remainingCount,
    destinationsForStack,
    combatOrderKind,
    busy,
    canAct,
    onSelectStack,
    onSetCombatOrderKind,
    onSetDestination,
    onRemoveDraftMove,
    onRemoveLastStep,
    onConfirmCargoLoad,
    onCancelCargoPick,
    onBeginLoadAt,
    onUnloadAt,
    onClearDraft,
    onMove,
  }

  return (
    <div className="movement-dock">
      {compact ? (
        <DockHeader
          title={title}
          meta={count === 0 ? 'No moves yet' : `${count} queued`}
          onDone={() => onExpandedChange(false)}
        />
      ) : null}
      <MovementPanel {...panelProps} />
    </div>
  )
}

/** Props Dock needs for the move subview (everything except state/busy/canAct/chrome). */
export type DockMovementProps = {
  selectedTerritoryId: TerritoryId | null
  selectedStack: SelectedStack | null
  selectedDraftMove?: UnitMove
  cargoPick: CargoPickState | null
  draft: MoveDraftAction | null
  draftEntries: readonly { key: DraftSlotKey; move: UnitMove; channel: CombatOrderKind }[]
  remainingCount: (origin: TerritoryId, stackIndex: number) => number
  destinationsForStack: (
    origin: TerritoryId,
    stackIndex: number,
    channel?: CombatOrderKind,
  ) => TerritoryId[]
  combatOrderKind: CombatOrderKind
  onSelectStack: (stack: SelectedStack | null) => void
  onSetCombatOrderKind: (kind: CombatOrderKind) => void
  onSetDestination: (
    origin: TerritoryId,
    stackIndex: number,
    stack: UnitStack,
    destination: TerritoryId | '',
  ) => void
  onRemoveDraftMove: (key: DraftSlotKey) => void
  onRemoveLastStep: (key: DraftSlotKey) => void
  onConfirmCargoLoad: (counts: Record<string, number>) => boolean
  onCancelCargoPick: () => void
  onBeginLoadAt: (landId: TerritoryId) => boolean
  onUnloadAt: (landId: TerritoryId) => boolean
  onClearDraft: () => void
}
