import { useEffect, useMemo, useRef, useState } from 'react'
import type {
  GameResponse,
  MobilizationAction,
  PhaseAction,
  PowerId,
  Purchases,
  TerritoryId,
} from './api/types'
import { Board } from './board/Board'
import { GameConfig } from './board/gameConfig'
import { Geometry } from './board/geometry'
import {
  MOVE_HIGHLIGHT,
  SBR_MOVE_HIGHLIGHT,
  paintsForIds,
  useBoardHighlights,
  type CombatBoardChrome,
} from './board/boardHighlights'
import {
  combatHighlights,
  isCombatFamilyPhase,
  relatedSeaIdsForLand,
} from './combat/combatHighlights'
import { isGameOverPhase } from './turnPhase'
import { Dock } from './dock/Dock'
import {
  legalRetreatDestinations,
  pendingBattles,
  resolvableBattles,
} from './engine'
import { BoardGameHeader } from './header/BoardGameHeader'
import {
  draftEntriesFromMoves,
  draftedByStackFromMoves,
  isMoveDraftAction,
  movesFromPhaseAction,
  trailMovesFromPhaseAction,
} from './movement/draftOverlay'
import { listFilterActive, NO_LIST_FILTER, type ListFilter } from './movement/listFilter'
import { isMovePhase, moveTargetIds, useMoveDraft } from './movement/moveQueue'
import type { DockMovementProps } from './movement/MovementSubview'
import type { MobilizationBoardChrome } from './mobilization/MobilizationSubview'
import { actingSeatPower } from './auth/seatKeys'
import './PlayerGameView.css'

export type PlayerGameViewProps = {
  /** Absolute or app-relative URL of the RulesetFile JSON for this table. */
  configUrl: string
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
   * `null` means none since the last snapshot; otherwise `seq` bumps on each WS Draft.
   */
  ownDraftSync?: { seq: number; action: PhaseAction | null } | null
  onDraftChange?: (action: PhaseAction | null) => void
  onAction: (action: PhaseAction) => void | Promise<void>
}

/**
 * Full player-facing game chrome: perspective header, board, and action panels.
 * Auth signing stays in the parent; this only gates UI on owned seats vs the acting seat.
 *
 * Loads `GameConfig` + `Geometry` first, then mounts the ready view so hooks that need a
 * required config (e.g. `useMoveDraft`) never run against a null bootstrap.
 */
export function PlayerGameView({
  configUrl,
  game,
  perspectivePower,
  ownedPowers,
  busy,
  remoteDraft = null,
  ownDraftSync = null,
  onDraftChange,
  onAction,
}: PlayerGameViewProps) {
  const [gameConfig, setGameConfig] = useState<GameConfig | null>(null)
  const [geometry, setGeometry] = useState<Geometry | null>(null)
  const [configError, setConfigError] = useState<string | null>(null)
  const bootKey = useRef(0)
  const bootPrev = useRef<{ gameConfig: GameConfig | null; geometry: Geometry | null }>({
    gameConfig: null,
    geometry: null,
  })
  if (gameConfig !== bootPrev.current.gameConfig || geometry !== bootPrev.current.geometry) {
    bootPrev.current = { gameConfig, geometry }
    bootKey.current += 1
  }

  useEffect(() => {
    let cancelled = false
    setGameConfig(null)
    setGeometry(null)
    setConfigError(null)
    void GameConfig.load(configUrl)
      .then((loadedConfig) => Geometry.load(loadedConfig).then((loadedGeometry) => ({
        config: loadedConfig,
        geometry: loadedGeometry,
      })))
      .then(({ config, geometry: loadedGeometry }) => {
        if (!cancelled) {
          setGameConfig(config)
          setGeometry(loadedGeometry)
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) setConfigError(err instanceof Error ? err.message : String(err))
      })
    return () => {
      cancelled = true
    }
  }, [configUrl])

  if (configError) {
    return <p className="boot-status boot-error">{configError}</p>
  }
  if (!gameConfig || !geometry) {
    return <p className="boot-status">Loading…</p>
  }

  return (
    <PlayerGameViewReady
      key={bootKey.current}
      gameConfig={gameConfig}
      geometry={geometry}
      game={game}
      perspectivePower={perspectivePower}
      ownedPowers={ownedPowers}
      busy={busy}
      remoteDraft={remoteDraft}
      ownDraftSync={ownDraftSync}
      onDraftChange={onDraftChange}
      onAction={onAction}
    />
  )
}

type PlayerGameViewReadyProps = {
  gameConfig: GameConfig
  geometry: Geometry
  game: GameResponse
  perspectivePower: PowerId
  ownedPowers: PowerId[]
  busy: boolean
  remoteDraft?: PhaseAction | null
  ownDraftSync?: { seq: number; action: PhaseAction | null } | null
  onDraftChange?: (action: PhaseAction | null) => void
  onAction: (action: PhaseAction) => void | Promise<void>
}

function PlayerGameViewReady({
  gameConfig,
  geometry,
  game,
  perspectivePower,
  ownedPowers,
  busy,
  remoteDraft = null,
  ownDraftSync = null,
  onDraftChange,
  onAction,
}: PlayerGameViewReadyProps) {
  const [selectedTerritoryId, setSelectedTerritoryId] = useState<TerritoryId | null>(null)
  /** Mobile dock expanded — board taps dismiss it. */
  const [dockExpanded, setDockExpanded] = useState(false)
  /** Purchase-phase draft published over the game WebSocket (move drafts use `moveDraft`). */
  const [purchaseDraft, setPurchaseDraft] = useState<Purchases | null>(null)
  const [mobilizationDraft, setMobilizationDraft] = useState<MobilizationAction | null>(null)
  /** Casualty / decision draft (already a full PhaseAction). */
  const [combatDraft, setCombatDraft] = useState<PhaseAction | null>(null)
  const [mobilizationChrome, setMobilizationChrome] = useState<MobilizationBoardChrome | null>(
    null,
  )
  const [boardClickTerritoryId, setBoardClickTerritoryId] = useState<TerritoryId | null>(null)
  /** Queued-move list filter (board-driven; cleared on empty-board click). */
  const [listFilter, setListFilter] = useState<ListFilter>(NO_LIST_FILTER)
  const moveDraft = useMoveDraft(gameConfig, game.state)

  const acting = actingSeatPower(game.state)
  const phase = game.state.phase
  const concluded = isGameOverPhase(phase)
  const canAct = !concluded && ownedPowers.includes(acting)
  const inMobilization = phase === 'Mobilization'
  const inAttackerDecision = phase === 'CombatAttackerDecision'

  useEffect(() => {
    setListFilter(NO_LIST_FILTER)
  }, [phase])

  useEffect(() => {
    if (!canAct || !onDraftChange) return
    onDraftChange(moveDraft.draft)
  }, [canAct, moveDraft.draft, onDraftChange])

  useEffect(() => {
    if (!canAct || !onDraftChange) return
    onDraftChange(
      purchaseDraft === null ? null : { kind: 'Purchase', orders: purchaseDraft },
    )
  }, [canAct, purchaseDraft, onDraftChange])

  useEffect(() => {
    if (!canAct || !onDraftChange) return
    onDraftChange(
      mobilizationDraft === null
        ? null
        : { kind: 'Mobilization', ...mobilizationDraft },
    )
  }, [canAct, mobilizationDraft, onDraftChange])

  useEffect(() => {
    if (!canAct || !onDraftChange) return
    onDraftChange(combatDraft)
  }, [canAct, combatDraft, onDraftChange])

  const remoteMoves = useMemo(
    () => (canAct ? [] : movesFromPhaseAction(remoteDraft)),
    [canAct, remoteDraft],
  )
  const remoteTrailMoves = useMemo(
    () => (canAct ? [] : trailMovesFromPhaseAction(remoteDraft)),
    [canAct, remoteDraft],
  )
  const remoteDraftedByStack = useMemo(
    () => (canAct ? new Map() : draftedByStackFromMoves(game.state, remoteMoves)),
    [canAct, game.state, remoteMoves],
  )
  const remoteDraftEntries = useMemo(
    () => (canAct ? [] : draftEntriesFromMoves(remoteTrailMoves)),
    [canAct, remoteTrailMoves],
  )
  const observerMoveDraft = !canAct && isMoveDraftAction(remoteDraft) ? remoteDraft : null
  const observerPurchaseDraft =
    !canAct && remoteDraft?.kind === 'Purchase' ? remoteDraft.orders : null
  const syncedPurchaseDraft = useMemo(() => {
    if (!canAct || !ownDraftSync) return null
    if (ownDraftSync.action === null) {
      return { seq: ownDraftSync.seq, orders: null as Purchases | null }
    }
    if (ownDraftSync.action.kind === 'Purchase') {
      return { seq: ownDraftSync.seq, orders: ownDraftSync.action.orders }
    }
    return null
  }, [canAct, ownDraftSync])

  const combatMoveHighlights = useMemo(
    () =>
      paintsForIds(
        canAct
          ? moveTargetIds(
              gameConfig,
              game.state,
              moveDraft.selectedStack,
              moveDraft.selectedDraftMove,
              moveDraft.combatOrderKind,
            )
          : [],
        moveDraft.combatOrderKind === 'sbr' ? SBR_MOVE_HIGHLIGHT : MOVE_HIGHLIGHT,
      ),
    [
      canAct,
      gameConfig,
      game.state,
      moveDraft.selectedStack,
      moveDraft.selectedDraftMove,
      moveDraft.combatOrderKind,
    ],
  )
  // Observers keep combat chrome (informational); do not gate on canAct.
  const combatChrome = useMemo((): CombatBoardChrome | null => {
    if (!isCombatFamilyPhase(phase)) return null
    const inSelect = phase === 'CombatSelectBattle'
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
        pending: inSelect ? pendingBattles(game.state) : [],
        resolvable: inSelect ? resolvableBattles(game.state) : [],
        selectedTerritoryId,
        activeTerritoryId,
        retreatDestinationIds:
          phase === 'CombatAttackerDecision'
            ? legalRetreatDestinations(game.state).filter(
                (id): id is TerritoryId => typeof id === 'number',
              )
            : [],
        relatedSeaIds:
          landForSeas === null
            ? []
            : relatedSeaIdsForLand(game.state.turn_history.combat_unloads, landForSeas),
      }),
    }
  }, [phase, game.state, selectedTerritoryId])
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
    cargoPick: canAct ? moveDraft.cargoPick : null,
    draft: canAct ? moveDraft.draft : observerMoveDraft,
    draftEntries: canAct ? moveDraft.draftEntries : remoteDraftEntries,
    remainingCount: moveDraft.remainingCount,
    combatOrderKind: canAct ? moveDraft.combatOrderKind : 'assault',
    onSelectStack: (stack) => {
      if (!canAct) return
      moveDraft.setSelectedStack(stack)
      if (stack) setSelectedTerritoryId(stack.territoryId)
    },
    onAdjustSelectedCount: (territoryId, layer, stackIndex, delta) => {
      if (!canAct) return
      moveDraft.adjustSelectedCount(territoryId, layer, stackIndex, delta)
    },
    onSetCombatOrderKind: (kind) => {
      if (!canAct) return
      moveDraft.setCombatOrderKind(kind)
    },
    onRemoveDraftMove: moveDraft.removeDraftMove,
    onTruncateDraftMoveAt: moveDraft.truncateDraftMoveAt,
    onConfirmCargoLoad: moveDraft.confirmCargoLoad,
    onCancelCargoPick: moveDraft.cancelCargoPick,
    onClearDraft: moveDraft.clearDraft,
    listFilter,
    onClearListFilter: () => setListFilter(NO_LIST_FILTER),
  }

  return (
    <div className="player-game-view">
      <div className="player-game-main">
        <BoardGameHeader
          gameConfig={gameConfig}
          geometry={geometry}
          gameId={game.id}
          state={game.state}
          perspectivePower={perspectivePower}
          ownedPowers={ownedPowers}
          busy={busy}
        />
        <div className="perspective-board">
          <div className="perspective-board-stage">
            {dockExpanded ? (
              <div
                className="dock-board-dismiss"
                role="presentation"
                title="Tap board to dismiss panel"
                onClick={() => setDockExpanded(false)}
              />
            ) : null}
            <Board
              gameConfig={gameConfig}
              geometry={geometry}
              state={game.state}
              selectedId={boardSelectedId}
              selectedStack={canAct ? moveDraft.selectedStack : null}
              draftedByStack={canAct ? moveDraft.draftedByStack : remoteDraftedByStack}
              draftMoves={canAct ? moveDraft.draftMoves : remoteTrailMoves}
              territoryHighlights={territoryHighlights}
              mobilizationDraft={
                inMobilization && canAct ? mobilizationDraft : null
              }
              onSelectTerritory={(id) => {
                if (dockExpanded) setDockExpanded(false)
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
                if (dockExpanded) setDockExpanded(false)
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
                if (!canAct) return
                moveDraft.queueToDestination(destination)
              }}
              onSelectMoveEdge={(from, to) => {
                if (!isMovePhase(phase)) return
                if (dockExpanded) setDockExpanded(false)
                setListFilter((prev) =>
                  prev.kind === 'edge' && prev.from === from && prev.to === to
                    ? NO_LIST_FILTER
                    : { kind: 'edge', from, to },
                )
              }}
            />
          </div>
          <Dock
            gameConfig={gameConfig}
            geometry={geometry}
            state={game.state}
            selectedTerritoryId={selectedTerritoryId}
            busy={busy}
            canAct={canAct}
            onAction={onAction}
            onPurchaseDraftChange={setPurchaseDraft}
            observerPurchaseDraft={observerPurchaseDraft}
            syncedPurchaseDraft={syncedPurchaseDraft}
            onMobilizationDraftChange={setMobilizationDraft}
            onCombatDraftChange={setCombatDraft}
            onExpandedChange={setDockExpanded}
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
