import { useEffect, useMemo, useRef, useState } from 'react'
import type { DraftAction } from './api/games'
import type {
  GameResponse,
  MobilizationAction,
  PhaseAction,
  PowerId,
  Purchases,
  TerritoryId,
} from './api/types'
import { Board } from './board/Board'
import {
  MOVE_HIGHLIGHT,
  SBR_MOVE_HIGHLIGHT,
  paintsForGradedDestinations,
  useBoardHighlights,
  type CombatBoardChrome,
} from './board/boardHighlights'
import {
  combatHighlights,
  isCombatFamilyPhase,
  relatedSeaIdsForLand,
} from './combat/combatHighlights'
import { isCombatAttackerDecisionPhase, isGameOverPhase } from './turnPhase'
import { Dock } from './dock/Dock'
import {
  eligibleRocketTargets,
  legalRetreatDestinations,
  pendingBattles,
  resolvableBattles,
  territoryFromGradedPath,
} from './engine'
import { useGame } from './GameContext'
import { BoardGameHeader } from './header/BoardGameHeader'
import {
  draftEntriesFromMoves,
  draftedByStackFromMoves,
  isMoveDraftAction,
  movesFromPhaseAction,
} from './movement/draftOverlay'
import { listFilterActive, NO_LIST_FILTER, type ListFilter } from './movement/listFilter'
import { isMovePhase, moveTargetGraded, useMoveDraft, type StackDraftKey } from './movement/moveQueue'
import type { DockMovementProps } from './movement/MovementSubview'
import type { MobilizationBoardChrome } from './mobilization/MobilizationSubview'
import { isCombatDraftAction } from './combat/casualties'
import { actingSeatPower } from './auth/seatKeys'
import './PlayerGameView.css'

const EMPTY_MOVABLE_STACK_KEYS: ReadonlySet<StackDraftKey> = new Set()

export type PlayerGameViewProps = {
  game: GameResponse
  /** Whose board/IPC this chrome is showing (follows the acting owned seat). */
  perspectivePower: PowerId
  /** Powers this viewer can play; action UI turns on when the acting seat is in this list. */
  ownedPowers: PowerId[]
  busy: boolean
  /** Opponent in-progress action from the game WebSocket; ignored while this seat can act. */
  remoteDraft?: PhaseAction | null
  /**
   * Inbound draft when this client owns the acting seat (multi-client sync).
   * `null` means none since the last snapshot. Hydrate via setDraft only — never publish.
   */
  ownDraftSync?: DraftAction | null
  /** Local editor emit → SeatApp mint+send. */
  onDraftChange?: (action: PhaseAction | null) => void
  /** Resolves true when the action was accepted; callers clear local drafts only then. */
  onAction: (action: PhaseAction) => Promise<boolean>
}

/**
 * Full player-facing game chrome: perspective header, board, and action panels.
 * Auth signing stays in the parent; this only gates UI on owned seats vs the acting seat.
 *
 * Reads `{ config, queries }` from {@link useGame} (mounted by SeatApp).
 */
export function PlayerGameView({
  game,
  perspectivePower,
  ownedPowers,
  busy,
  remoteDraft = null,
  ownDraftSync = null,
  onDraftChange,
  onAction,
}: PlayerGameViewProps) {
  const { config: gameConfig, queries } = useGame()
  const [selectedTerritoryId, setSelectedTerritoryId] = useState<TerritoryId | null>(null)
  /** Mobilization board overlay (updated by local updateDraft and inbound setDraft). */
  const [mobilizationDraft, setMobilizationDraft] = useState<MobilizationAction | null>(null)
  const [mobilizationChrome, setMobilizationChrome] = useState<MobilizationBoardChrome | null>(
    null,
  )
  const [boardClickTerritoryId, setBoardClickTerritoryId] = useState<TerritoryId | null>(null)
  /** Queued-move list filter (board-driven; cleared on empty-board click). */
  const [listFilter, setListFilter] = useState<ListFilter>(NO_LIST_FILTER)

  const onDraftChangeRef = useRef(onDraftChange)
  onDraftChangeRef.current = onDraftChange
  const canActRef = useRef(false)

  const acting = actingSeatPower(queries, game.state)
  const phase = game.state.phase
  const concluded = isGameOverPhase(phase)
  const canAct = !concluded && ownedPowers.includes(acting)
  canActRef.current = canAct
  const inMobilization = phase.kind === 'Mobilization'
  const inAttackerDecision = isCombatAttackerDecisionPhase(phase)

  const moveDraft = useMoveDraft(queries, gameConfig, game.state, (action) => {
    if (!canActRef.current) return
    onDraftChangeRef.current?.(action)
  })

  useEffect(() => {
    setListFilter(NO_LIST_FILTER)
  }, [phase])

  // Escape clears board selection the same way an empty-board click does.
  // Overlay Escape handlers (capture + preventDefault) win when open.
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== 'Escape' || event.defaultPrevented) return
      const target = event.target
      if (
        target instanceof HTMLElement &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      ) {
        return
      }
      setSelectedTerritoryId(null)
      moveDraft.selectStack(null)
      setListFilter(NO_LIST_FILTER)
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [moveDraft.selectStack])

  const remoteMoves = useMemo(
    () => (canAct ? [] : movesFromPhaseAction(remoteDraft)),
    [canAct, remoteDraft],
  )
  const remoteDraftedByStack = useMemo(
    () => (canAct ? new Map() : draftedByStackFromMoves(game.state, remoteMoves)),
    [canAct, game.state, remoteMoves],
  )
  const remoteDraftEntries = useMemo(
    () => (canAct ? [] : draftEntriesFromMoves(remoteMoves)),
    [canAct, remoteMoves],
  )
  const observerMoveDraft = !canAct && isMoveDraftAction(remoteDraft) ? remoteDraft : null
  const observerPurchaseDraft =
    !canAct && remoteDraft?.kind === 'Purchase' ? remoteDraft.orders : null

  // Inbound own-seat hydrate: setDraft only (no WS emit).
  const syncedPurchaseDraft = useMemo(() => {
    if (!canAct || !ownDraftSync) return null
    if (ownDraftSync.action === null) return { orders: null as Purchases | null }
    if (ownDraftSync.action.kind === 'Purchase') {
      return { orders: ownDraftSync.action.orders }
    }
    return null
  }, [canAct, ownDraftSync])
  const syncedMobilizationDraft = useMemo(() => {
    if (!canAct || !ownDraftSync) return null
    if (ownDraftSync.action === null) {
      return { action: null as MobilizationAction | null }
    }
    if (ownDraftSync.action.kind === 'Mobilization') {
      return {
        action: {
          placements: ownDraftSync.action.placements,
          structure_placements: ownDraftSync.action.structure_placements,
        },
      }
    }
    return null
  }, [canAct, ownDraftSync])
  const syncedCombatDraft = useMemo(() => {
    if (!canAct || !ownDraftSync) return null
    if (ownDraftSync.action === null) return { action: null as PhaseAction | null }
    if (isCombatDraftAction(ownDraftSync.action)) {
      return { action: ownDraftSync.action }
    }
    return null
  }, [canAct, ownDraftSync])

  useEffect(() => {
    if (!canAct || !ownDraftSync) return
    if (ownDraftSync.action === null) {
      moveDraft.replaceDraft(null)
      setMobilizationDraft(null)
      return
    }
    if (isMoveDraftAction(ownDraftSync.action)) {
      moveDraft.replaceDraft(ownDraftSync.action)
      return
    }
    if (ownDraftSync.action.kind === 'Mobilization') {
      setMobilizationDraft({
        placements: ownDraftSync.action.placements,
        structure_placements: ownDraftSync.action.structure_placements,
      })
    }
  }, [canAct, ownDraftSync, moveDraft.replaceDraft])

  function updatePurchaseDraft(orders: Purchases | null) {
    onDraftChange?.(orders === null ? null : { kind: 'Purchase', orders })
  }

  function updateMobilizationDraft(action: MobilizationAction | null) {
    setMobilizationDraft(action)
    onDraftChange?.(action === null ? null : { kind: 'Mobilization', ...action })
  }

  function updateCombatDraft(action: PhaseAction | null) {
    onDraftChange?.(action)
  }

  const combatMoveHighlights = useMemo(() => {
    if (!canAct) return new Map()
    const graded = moveTargetGraded(
      queries,
      gameConfig,
      game.state,
      moveDraft.selectedStack,
      moveDraft.gradedBatchForSelected.moves,
      moveDraft.gradedBatchForSelected.selectedIndex,
      moveDraft.destinationLayer,
      moveDraft.draftDisengaged,
    )
    const legalPaint =
      moveDraft.destinationLayer === 'structure_airspace' ? SBR_MOVE_HIGHLIGHT : MOVE_HIGHLIGHT
    const legal: TerritoryId[] = []
    const continuation: TerritoryId[] = []
    const companion: TerritoryId[] = []
    for (const entry of graded) {
      const id = territoryFromGradedPath(entry.path, entry.error ?? undefined)
      if (id === null) continue
      if (entry.error === null) legal.push(id)
      else if (entry.error.kind === 'NeedsCompanion') companion.push(id)
      else continuation.push(id)
    }
    return paintsForGradedDestinations(legal, continuation, companion, legalPaint)
  }, [
    canAct,
    queries,
    gameConfig,
    game.state,
    moveDraft.selectedStack,
    moveDraft.gradedBatchForSelected,
    moveDraft.destinationLayer,
    moveDraft.draftDisengaged,
  ])
  // Observers keep combat chrome (informational); do not gate on canAct.
  const combatChrome = useMemo((): CombatBoardChrome | null => {
    if (!isCombatFamilyPhase(phase)) return null
    const inSelect = phase.kind === 'CombatSelectBattle'
    const active = game.state.active_battle
    const activeTerritoryId = active?.territory ?? null
    const landForSeas =
      inSelect
        ? selectedTerritoryId
        : active?.kind === 'Amphibious'
          ? active.territory
          : null
    return {
      highlights: combatHighlights({
        phase,
        pending: inSelect ? pendingBattles(queries, game.state) : [],
        resolvable: inSelect ? resolvableBattles(queries, game.state) : [],
        selectedTerritoryId,
        activeTerritoryId,
        retreatDestinationIds: isCombatAttackerDecisionPhase(phase)
            ? legalRetreatDestinations(queries, game.state).filter(
                (id): id is TerritoryId => typeof id === 'number',
              )
            : [],
        relatedSeaIds:
          landForSeas === null
            ? []
            : relatedSeaIdsForLand(game.state.turn_history.combat_unloads, landForSeas),
        rocketTargetIds:
          phase.kind === 'SelectRocketTarget' ? eligibleRocketTargets(queries, game.state) : [],
      }),
    }
  }, [phase, queries, game.state, selectedTerritoryId])
  const territoryHighlights = useBoardHighlights(game.state, {
    canAct,
    mobilizationChrome: canAct ? mobilizationChrome : null,
    combatChrome,
    combatMoveHighlights,
  })

  const boardSelectedId =
    inMobilization && canAct && mobilizationChrome?.selectedDestId != null
      ? mobilizationChrome.selectedDestId
      : selectedTerritoryId

  const movementProps: DockMovementProps = {
    selectedTerritoryId,
    selectedStack: canAct ? moveDraft.selectedStack : null,
    selectedDraftMove: canAct ? moveDraft.selectedDraftMove : undefined,
    gradedBatchForSelected: canAct ? moveDraft.gradedBatchForSelected : undefined,
    cargoPick: canAct ? moveDraft.cargoPick : null,
    draft: canAct ? moveDraft.draft : observerMoveDraft,
    draftEntries: canAct ? moveDraft.draftEntries : remoteDraftEntries,
    remainingCount: moveDraft.remainingCount,
    destinationLayer: canAct ? moveDraft.destinationLayer : 'default',
    onSelectStack: (stack) => {
      if (!canAct) return
      moveDraft.setSelectedStack(stack)
      if (stack) setSelectedTerritoryId(stack.territoryId)
    },
    onAdjustSelectedCount: (territoryId, layer, stackIndex, delta) => {
      if (!canAct) return
      moveDraft.adjustSelectedCount(territoryId, layer, stackIndex, delta)
    },
    onAdjustDraftMoveCount: (key, delta) => {
      if (!canAct) return
      moveDraft.adjustDraftMoveCount(key, delta)
    },
    onSetDestinationLayer: (layer) => {
      if (!canAct) return
      moveDraft.setDestinationLayer(layer)
    },
    onRemoveDraftMove: moveDraft.removeDraftMoves,
    onTruncateDraftMoveAt: moveDraft.truncateDraftMovesAt,
    onConfirmCargoLoad: moveDraft.confirmCargoLoad,
    onCancelCargoPick: moveDraft.cancelCargoPick,
    onBeginLoadAt: moveDraft.beginLoadAt,
    onUnloadAt: moveDraft.unloadAt,
    onClearDraft: moveDraft.clearDraft,
    listFilter,
    onClearListFilter: () => setListFilter(NO_LIST_FILTER),
    draftMoveGrades: canAct ? moveDraft.draftMoveGrades : [],
    allDraftMovesOk: canAct ? moveDraft.allDraftMovesOk : true,
  }

  return (
    <div className="player-game-view">
      <div className="player-game-main">
        <BoardGameHeader
          gameId={game.id}
          state={game.state}
          historyLength={game.history.length}
          perspectivePower={perspectivePower}
          ownedPowers={ownedPowers}
          busy={busy}
        />
        <div className="perspective-board">
          <div className="perspective-board-stage">
            <Board
              state={game.state}
              selectedId={boardSelectedId}
              selectedStack={canAct ? moveDraft.selectedStack : null}
              draftedByStack={canAct ? moveDraft.draftedByStack : remoteDraftedByStack}
              movableStackKeys={canAct ? moveDraft.movableStackKeys : EMPTY_MOVABLE_STACK_KEYS}
              draftMoves={canAct ? moveDraft.draftMoves : remoteMoves}
              territoryHighlights={territoryHighlights}
              mobilizationDraft={
                inMobilization && canAct ? mobilizationDraft : null
              }
              onSelectTerritory={(id) => {
                if (id === null) {
                  setSelectedTerritoryId(null)
                  if (listFilterActive(listFilter)) setListFilter(NO_LIST_FILTER)
                  return
                }
                setSelectedTerritoryId(id)
                if (isMovePhase(phase)) {
                  setListFilter((prev) =>
                    prev.kind === 'territory' && prev.territoryId === id
                      ? NO_LIST_FILTER
                      : { kind: 'territory', territoryId: id },
                  )
                }
                if (canAct && (inMobilization || inAttackerDecision)) {
                  setBoardClickTerritoryId(id)
                }
              }}
              onSelectStack={(stack) => {
                if (!canAct) return
                if (stack === null) {
                  moveDraft.selectStack(null)
                  return
                }
                const same =
                  moveDraft.selectedStack !== null &&
                  moveDraft.selectedStack.territoryId === stack.territoryId &&
                  moveDraft.selectedStack.layer === stack.layer &&
                  moveDraft.selectedStack.stackIndex === stack.stackIndex
                moveDraft.selectStack(stack)
                if (!isMovePhase(phase)) return
                if (same) {
                  setListFilter((prev) =>
                    prev.kind === 'stack' &&
                    prev.origin === stack.territoryId &&
                    prev.stackIndex === stack.stackIndex
                      ? NO_LIST_FILTER
                      : prev,
                  )
                } else {
                  setListFilter({
                    kind: 'stack',
                    origin: stack.territoryId,
                    stackIndex: stack.stackIndex,
                  })
                }
              }}
              onAdjustSelectedCount={(territoryId, layer, stackIndex, delta) => {
                if (!canAct) return
                moveDraft.adjustSelectedCount(territoryId, layer, stackIndex, delta)
              }}
              onQueueMoveTo={(destination) => {
                if (!canAct) return false
                return moveDraft.queueToDestination(destination)
              }}
              onSelectMoveEdge={(from, to) => {
                if (!isMovePhase(phase)) return
                setListFilter((prev) =>
                  prev.kind === 'edge' && prev.from === from && prev.to === to
                    ? NO_LIST_FILTER
                    : { kind: 'edge', from, to },
                )
              }}
            />
          </div>
          <Dock
            state={game.state}
            selectedTerritoryId={selectedTerritoryId}
            busy={busy}
            canAct={canAct}
            onAction={onAction}
            onPurchaseDraftChange={updatePurchaseDraft}
            observerPurchaseDraft={observerPurchaseDraft}
            syncedPurchaseDraft={syncedPurchaseDraft}
            onMobilizationDraftChange={updateMobilizationDraft}
            syncedMobilizationDraft={syncedMobilizationDraft}
            onCombatDraftChange={updateCombatDraft}
            syncedCombatDraft={syncedCombatDraft}
            onSelectTerritory={setSelectedTerritoryId}
            mobilizeInstanceKey={`${game.id}:${game.history.length}:mobilize`}
            onBoardChromeChange={setMobilizationChrome}
            boardClickTerritoryId={boardClickTerritoryId}
            onBoardClickHandled={() => setBoardClickTerritoryId(null)}
            movement={movementProps}
          />
        </div>
      </div>
    </div>
  )
}
