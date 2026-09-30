import type { ReactNode } from 'react'
import type { GameState, MobilizationAction, PhaseAction, Purchases, TerritoryId } from '../api/types'
import { CombatBombardSubview } from '../combat/CombatBombardSubview'
import { CombatCasualtiesSubview } from '../combat/CombatCasualtiesSubview'
import { CombatSelectBattleSubview } from '../combat/CombatSelectBattleSubview'
import { CombatSubmergeSubview } from '../combat/CombatSubmergeSubview'
import { CommitInterceptorsSubview } from '../combat/CommitInterceptorsSubview'
import { MobilizationSubview, type MobilizationBoardChrome } from '../mobilization/MobilizationSubview'
import {
  MovementSubview,
  type DockMovementProps,
} from '../movement/MovementSubview'
import { PurchaseSubview } from '../purchase/PurchaseSubview'
import { useCompactLayout } from '../ui/useMediaQuery'
import { useDockExpand } from '../ui/useDockExpand'
import { subviewForPhase } from './subviewForPhase'
import './Dock.css'

export type DockProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  busy: boolean
  canAct: boolean
  onAction: (action: PhaseAction) => void | Promise<void>
  onPurchaseDraftChange?: (orders: Purchases | null) => void
  /** Opponent purchase draft while observing (read-only dock). */
  observerPurchaseDraft?: Purchases | null
  /** Multi-client purchase hydrate when this seat can act. */
  syncedPurchaseDraft?: { seq: number; orders: Purchases | null } | null
  onMobilizationDraftChange?: (action: MobilizationAction | null) => void
  /** Multi-client mobilization hydrate when this seat can act. */
  syncedMobilizationDraft?: { seq: number; action: MobilizationAction | null } | null
  /** Live casualty / press-retreat draft for WebSocket publish. */
  onCombatDraftChange?: (action: PhaseAction | null) => void
  /** Multi-client combat hydrate when this seat can act. */
  syncedCombatDraft?: { seq: number; action: PhaseAction | null } | null
  onExpandedChange?: (expanded: boolean) => void
  /** Select-battle default focus / board selection updates. */
  onSelectTerritory: (id: TerritoryId) => void
  /** Remounts the mobilize subview's internal draft state on entering a new mobilization instance. */
  mobilizeInstanceKey?: string
  /** Mobilization board highlights / selection (draft overlay uses the draft action). */
  onBoardChromeChange?: (chrome: MobilizationBoardChrome) => void
  /** Parent-driven territory click, forwarded to mobilize / combat-decision subviews. */
  boardClickTerritoryId?: TerritoryId | null
  onBoardClickHandled?: () => void
  /** Move-phase draft + selection; required when `subviewForPhase` is `move`. */
  movement?: DockMovementProps
}

/**
 * Single bottom action dock: owns the one shared expand/collapse state and the
 * collapsed-pill / expanded chrome, and renders exactly one subview for the active
 * turn phase (purchase, mobilize, move, or a combat-family subview) inside it.
 */
export function Dock({
  state,
  selectedTerritoryId,
  busy,
  canAct,
  onAction,
  onPurchaseDraftChange,
  observerPurchaseDraft = null,
  syncedPurchaseDraft = null,
  onMobilizationDraftChange,
  syncedMobilizationDraft = null,
  onCombatDraftChange,
  syncedCombatDraft = null,
  onExpandedChange,
  onSelectTerritory,
  mobilizeInstanceKey,
  onBoardChromeChange,
  boardClickTerritoryId,
  onBoardClickHandled,
  movement,
}: DockProps) {
  const compact = useCompactLayout()
  const { expanded, setExpanded } = useDockExpand({ compact, onExpandedChange })
  const subview = subviewForPhase(state.phase)
  const collapsed = compact && !expanded

  function onPurchase(orders: Purchases) {
    void onAction({ kind: 'Purchase', orders })
  }

  function onMobilize(action: MobilizationAction) {
    void onAction({ kind: 'Mobilization', ...action })
  }

  let content: ReactNode = null
  switch (subview) {
    case 'purchase':
      content = (
        <PurchaseSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onPurchase={onPurchase}
          onDraftChange={onPurchaseDraftChange}
          observerOrders={observerPurchaseDraft}
          syncedDraft={syncedPurchaseDraft}
        />
      )
      break
    case 'mobilize':
      content = (
        <MobilizationSubview
          key={mobilizeInstanceKey}
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onMobilize={onMobilize}
          onDraftChange={onMobilizationDraftChange}
          syncedDraft={syncedMobilizationDraft}
          onBoardChromeChange={onBoardChromeChange}
          boardClickTerritoryId={boardClickTerritoryId}
          onBoardClickHandled={onBoardClickHandled}
        />
      )
      break
    case 'move':
      content = movement ? (
        <MovementSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onMove={onAction}
          {...movement}
        />
      ) : null
      break
    case 'combat-select-battle':
      content = (
        <CombatSelectBattleSubview
          state={state}
          selectedTerritoryId={selectedTerritoryId}
          busy={busy}
          canAct={canAct}
          compact={compact}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onSelectTerritory={onSelectTerritory}
          onResolveCombat={onAction}
        />
      )
      break
    case 'combat-bombard':
      content = (
        <CombatBombardSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onAction={onAction}
          onDraftChange={onCombatDraftChange}
          syncedDraft={syncedCombatDraft}
        />
      )
      break
    case 'combat-casualties':
      content = (
        <CombatCasualtiesSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onAction={onAction}
          onDraftChange={onCombatDraftChange}
          syncedDraft={syncedCombatDraft}
          boardClickTerritoryId={boardClickTerritoryId}
          onBoardClickHandled={onBoardClickHandled}
        />
      )
      break
    case 'combat-submerge':
      content = (
        <CombatSubmergeSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onAction={onAction}
        />
      )
      break
    case 'commit-interceptors':
      content = (
        <CommitInterceptorsSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onAction={onAction}
        />
      )
      break
    case null:
      break
  }

  // A subview returns null (no `content`) when there's nothing to show (e.g. purchase
  // phase only for observers when the remote draft channel is active — PurchaseSubview
  // always renders during Purchase). `canAct` only changes in lockstep with `subview`.
  if (content === null) return null

  return (
    <div
      className={collapsed ? 'dock dock-collapsed' : 'dock'}
      data-dock-subview={subview}
      role={collapsed ? 'button' : undefined}
      tabIndex={collapsed ? 0 : undefined}
      onClick={collapsed ? () => setExpanded(true) : undefined}
      onKeyDown={
        collapsed
          ? (e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault()
                setExpanded(true)
              }
            }
          : undefined
      }
    >
      {content}
    </div>
  )
}
