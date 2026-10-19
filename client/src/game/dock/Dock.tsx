import type { ReactNode } from 'react'
import clsx from 'clsx'
import type { GameState, MobilizationAction, PhaseAction, Purchases, TerritoryId } from '../api/types'
import { CombatBombardSubview } from '../combat/CombatBombardSubview'
import { CombatCasualtiesSubview } from '../combat/CombatCasualtiesSubview'
import { CombatSelectBattleSubview } from '../combat/CombatSelectBattleSubview'
import { CombatSubmergeSubview } from '../combat/CombatSubmergeSubview'
import { CommitInterceptorsSubview } from '../combat/CommitInterceptorsSubview'
import { SelectRocketTargetSubview } from '../combat/SelectRocketTargetSubview'
import { MobilizationSubview, type MobilizationBoardChrome } from '../mobilization/MobilizationSubview'
import {
  MovementSubview,
  type DockMovementProps,
} from '../movement/MovementSubview'
import { PurchaseSubview } from '../purchase/PurchaseSubview'
import { useMobileControls as useMobileView } from '../ui/useMediaQuery'
import { useDockExpand } from '../ui/useDockExpand'
import { subviewForPhase } from './subviewForPhase'
import './Dock.css'

export type DockProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  busy: boolean
  canAct: boolean
  onAction: (action: PhaseAction) => Promise<boolean>
  onPurchaseDraftChange?: (orders: Purchases | null) => void
  /** Opponent purchase draft while observing (read-only dock). */
  observerPurchaseDraft?: Purchases | null
  /** Multi-client purchase hydrate when this seat can act (setDraft; no emit). */
  syncedPurchaseDraft?: { orders: Purchases | null } | null
  onMobilizationDraftChange?: (action: MobilizationAction | null) => void
  /** Multi-client mobilization hydrate when this seat can act (setDraft; no emit). */
  syncedMobilizationDraft?: { action: MobilizationAction | null } | null
  /** Local combat draft emit (updateDraft). */
  onCombatDraftChange?: (action: PhaseAction | null) => void
  /** Multi-client combat hydrate when this seat can act (setDraft; no emit). */
  syncedCombatDraft?: { action: PhaseAction | null } | null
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
  onSelectTerritory,
  mobilizeInstanceKey,
  onBoardChromeChange,
  boardClickTerritoryId,
  onBoardClickHandled,
  movement,
}: DockProps) {
  const isMobile = useMobileView()
  const { expanded, setExpanded } = useDockExpand(isMobile)
  const subview = subviewForPhase(state.phase)
  const collapsed = isMobile && !expanded

  function onPurchase(orders: Purchases): Promise<boolean> {
    return onAction({ kind: 'Purchase', orders })
  }

  function onMobilize(action: MobilizationAction): Promise<boolean> {
    return onAction({ kind: 'Mobilization', ...action })
  }

  let content: ReactNode = null
  switch (subview) {
    case 'purchase':
      content = (
        <PurchaseSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={isMobile}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onPurchase={onPurchase}
          updateDraft={onPurchaseDraftChange}
          observerOrders={observerPurchaseDraft}
          setDraft={syncedPurchaseDraft}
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
          compact={isMobile}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onMobilize={onMobilize}
          updateDraft={onMobilizationDraftChange}
          setDraft={syncedMobilizationDraft}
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
          compact={isMobile}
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
          compact={isMobile}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onSelectTerritory={onSelectTerritory}
          onResolveCombat={onAction}
        />
      )
      break
    case 'select-rocket-target':
      content = (
        <SelectRocketTargetSubview
          state={state}
          selectedTerritoryId={selectedTerritoryId}
          busy={busy}
          canAct={canAct}
          compact={isMobile}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onSelectTerritory={onSelectTerritory}
          onAction={onAction}
        />
      )
      break
    case 'combat-bombard':
      content = (
        <CombatBombardSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={isMobile}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onAction={onAction}
          updateDraft={onCombatDraftChange}
          setDraft={syncedCombatDraft}
        />
      )
      break
    case 'combat-casualties':
      content = (
        <CombatCasualtiesSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={isMobile}
          collapsed={collapsed}
          onExpandedChange={setExpanded}
          onAction={onAction}
          updateDraft={onCombatDraftChange}
          setDraft={syncedCombatDraft}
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
          compact={isMobile}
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
          compact={isMobile}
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
      className={clsx('dock', { 'dock-collapsed': collapsed })}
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
