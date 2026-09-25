import { useEffect, useMemo, useState } from 'react'
import { ApiError, dumpGameState } from './api/games'
import type {
  GameResponse,
  MobilizationAction,
  PhaseAction,
  PowerId,
  Purchases,
  TerritoryId,
} from './api/types'
import { Board, BoardTerritoryDetail } from './board/Board'
import {
  MOVE_HIGHLIGHT,
  paintsForIds,
  useBoardHighlights,
  type CombatBoardChrome,
} from './board/boardHighlights'
import { allianceName, catalogEntryIds, powerName, ruleset } from './board/catalog'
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
import { MovementPanel } from './movement/MovementPanel'
import {
  draftEntriesFromMoves,
  draftedByStackFromMoves,
  isMoveDraftAction,
  movesFromPhaseAction,
  trailMovesFromPhaseAction,
} from './movement/draftOverlay'
import { combatMoveTargetIds, useMoveDraft } from './movement/moveQueue'
import type { MobilizationBoardChrome } from './mobilization/MobilizationSubview'
import { actingSeatPower } from './auth/seatKeys'
import { UiScaleControl } from '../UiScaleControl'
import './PlayerGameView.css'

export type PlayerGameViewProps = {
  game: GameResponse
  /** Whose board/IPC this chrome is showing (follows the acting owned seat). */
  perspectivePower: PowerId
  /** Powers this viewer can play; action UI turns on when the acting seat is in this list. */
  ownedPowers: PowerId[]
  /**
   * When set (hotseat), show a perspective dropdown.
   * Omit for a fixed seat UI.
   */
  onPerspectiveChange?: (power: PowerId) => void
  busy: boolean
  /** Opponent in-progress action from the game WebSocket; ignored while this seat can act. */
  remoteDraft?: PhaseAction | null
  onDraftChange?: (action: PhaseAction | null) => void
  onAction: (action: PhaseAction) => void | Promise<void>
}

/**
 * Full player-facing game chrome: perspective header, board, and action panels.
 * Auth signing stays in the parent; this only gates UI on owned seats vs the acting seat.
 */
export function PlayerGameView({
  game,
  perspectivePower,
  ownedPowers,
  onPerspectiveChange,
  busy,
  remoteDraft = null,
  onDraftChange,
  onAction,
}: PlayerGameViewProps) {
  const [selectedTerritoryId, setSelectedTerritoryId] = useState<TerritoryId | null>(null)
  // Compact layout only: the sidebar is a drawer over the board.
  const [panelsOpen, setPanelsOpen] = useState(false)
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
  const [dumping, setDumping] = useState(false)
  const [dumpNotice, setDumpNotice] = useState<string | null>(null)
  const [dumpError, setDumpError] = useState<string | null>(null)
  const moveDraft = useMoveDraft(game.state)

  const acting = actingSeatPower(game.state)
  const phase = game.state.phase
  const concluded = isGameOverPhase(phase)
  const canAct = !concluded && ownedPowers.includes(acting)
  const winnerName = concluded ? allianceName(phase.victor) : null
  const perspectiveIpc = game.state.ipc[perspectivePower] ?? 0
  const ownedLabel = ownedPowers.map((power) => powerName(power)).join(', ')
  const inMobilization = phase === 'Mobilization'
  const inAttackerDecision = phase === 'CombatAttackerDecision'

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

  const combatMoveHighlights = useMemo(
    () =>
      paintsForIds(
        canAct
          ? combatMoveTargetIds(
              game.state,
              moveDraft.selectedStack,
              moveDraft.selectedDraftMove,
              moveDraft.combatOrderKind,
            )
          : [],
        MOVE_HIGHLIGHT,
      ),
    [
      canAct,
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

  async function onDumpState() {
    setDumping(true)
    setDumpNotice(null)
    setDumpError(null)
    try {
      const result = await dumpGameState(game.state)
      setDumpNotice(`Saved to ${result.path}`)
    } catch (err) {
      setDumpError(
        err instanceof ApiError
          ? err.message
          : err instanceof Error
            ? err.message
            : String(err),
      )
    } finally {
      setDumping(false)
    }
  }

  return (
    <div className={panelsOpen ? 'player-game-view is-drawer-open' : 'player-game-view'}>
      <div className="player-game-main">
        <div className="perspective-bar">
          {onPerspectiveChange ? (
            <label className="perspective-label">
              Perspective
              <select
                value={perspectivePower}
                disabled={busy}
                onChange={(e) => onPerspectiveChange(Number(e.target.value) as PowerId)}
              >
                {catalogEntryIds(ruleset.catalogs.powers).map((id) => {
                  const power = ruleset.catalogs.powers[id]
                  if (!power) return null
                  return (
                  <option key={id} value={id}>
                    {power.name}
                  </option>
                  )
                })}
              </select>
            </label>
          ) : (
            <span className="perspective-label">{powerName(perspectivePower)}</span>
          )}
          <button
            type="button"
            className="panels-toggle"
            aria-expanded={panelsOpen}
            onClick={() => setPanelsOpen((open) => !open)}
          >
            {panelsOpen ? 'Hide panels' : 'Panels'}
          </button>
          <span className="perspective-bar-end">
            <span className="perspective-ipc">
              Bank: {perspectiveIpc} IPC
              {concluded ? (
                <span className="perspective-waiting"> · Game over · {winnerName} won</span>
              ) : !canAct ? (
                <span className="perspective-waiting">
                  {' '}
                  · waiting on {powerName(acting)}
                </span>
              ) : null}
            </span>
            <UiScaleControl />
          </span>
        </div>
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
                setSelectedTerritoryId(id)
                if (canAct && (inMobilization || inAttackerDecision)) {
                  setBoardClickTerritoryId(id)
                }
              }}
              onSelectStack={(stack) => {
                if (!canAct) return
                if (dockExpanded) setDockExpanded(false)
                moveDraft.selectStack(stack)
              }}
              onAdjustSelectedCount={(territoryId, layer, stackIndex, delta) => {
                if (!canAct) return
                moveDraft.adjustSelectedCount(territoryId, layer, stackIndex, delta)
              }}
              onQueueMoveTo={(destination) => {
                if (!canAct) return
                moveDraft.queueToDestination(destination)
              }}
            />
          </div>
          <Dock
            state={game.state}
            selectedTerritoryId={selectedTerritoryId}
            busy={busy}
            canAct={canAct}
            onAction={onAction}
            onPurchaseDraftChange={setPurchaseDraft}
            onMobilizationDraftChange={setMobilizationDraft}
            onCombatDraftChange={setCombatDraft}
            onExpandedChange={setDockExpanded}
            onSelectTerritory={setSelectedTerritoryId}
            mobilizeInstanceKey={`${game.id}:${game.history.length}:mobilize`}
            onBoardChromeChange={setMobilizationChrome}
            boardClickTerritoryId={boardClickTerritoryId}
            onBoardClickHandled={() => setBoardClickTerritoryId(null)}
          />
        </div>
      </div>

      <div
        className="player-game-scrim"
        role="presentation"
        onClick={() => setPanelsOpen(false)}
      />

      <aside className="player-game-sidebar">
        <section className="panel">
          <div className="panel-header">
            <h2>{concluded ? 'Game over' : 'Your turn'}</h2>
          </div>
          <dl className="detail">
            <div>
              <dt>Phase</dt>
              <dd>{concluded ? 'Game over' : phase}</dd>
            </div>
            {concluded ? (
              <div>
                <dt>Winner</dt>
                <dd>{winnerName}</dd>
              </div>
            ) : (
              <div>
                <dt>Acting seat</dt>
                <dd>{powerName(acting)}</dd>
              </div>
            )}
            <div>
              <dt>You are</dt>
              <dd>{ownedLabel}</dd>
            </div>
          </dl>
          {concluded ? (
            <p className="game-over-result">{winnerName} won</p>
          ) : !canAct ? (
            <p className="muted">It&apos;s not your turn.</p>
          ) : null}
          <button
            type="button"
            className="save-state"
            disabled={busy || dumping}
            onClick={() => void onDumpState()}
          >
            Save debug state
          </button>
          {dumpNotice ? <p className="notice">{dumpNotice}</p> : null}
          {dumpError ? (
            <p className="error" role="alert">
              {dumpError}
            </p>
          ) : null}
        </section>

        {!concluded ? (
          <>
            <MovementPanel
              state={game.state}
              selectedTerritoryId={selectedTerritoryId}
              selectedStack={canAct ? moveDraft.selectedStack : null}
              selectedDraftMove={canAct ? moveDraft.selectedDraftMove : undefined}
              cargoPick={canAct ? moveDraft.cargoPick : null}
              draft={canAct ? moveDraft.draft : observerMoveDraft}
              draftEntries={canAct ? moveDraft.draftEntries : remoteDraftEntries}
              remainingCount={moveDraft.remainingCount}
              destinationsForStack={moveDraft.destinationsForStack}
              combatOrderKind={canAct ? moveDraft.combatOrderKind : 'assault'}
              busy={busy}
              canAct={canAct}
              onSelectStack={(stack) => {
                if (!canAct) return
                moveDraft.setSelectedStack(stack)
                if (stack) setSelectedTerritoryId(stack.territoryId)
              }}
              onSetCombatOrderKind={(kind) => {
                if (!canAct) return
                moveDraft.setCombatOrderKind(kind)
              }}
              onSetDestination={moveDraft.setDestination}
              onRemoveDraftMove={moveDraft.removeDraftMove}
              onRemoveLastStep={moveDraft.removeLastStep}
              onConfirmCargoLoad={moveDraft.confirmCargoLoad}
              onCancelCargoPick={moveDraft.cancelCargoPick}
              onBeginLoadAt={moveDraft.beginLoadAt}
              onUnloadAt={moveDraft.unloadAt}
              onClearDraft={moveDraft.clearDraft}
              onMove={onAction}
            />
          </>
        ) : null}

        <BoardTerritoryDetail state={game.state} selectedId={selectedTerritoryId} />
      </aside>
    </div>
  )
}
