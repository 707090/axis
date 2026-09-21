import type { GameState, MobilizationAction, PhaseAction, Purchases, TerritoryId } from '../api/types'
import { CombatCasualtiesSubview } from '../combat/CombatCasualtiesSubview'
import { CombatSelectBattleSubview } from '../combat/CombatSelectBattleSubview'
import { CombatSubmergeSubview } from '../combat/CombatSubmergeSubview'
import { MobilizationSubview, type MobilizationBoardChrome } from '../mobilization/MobilizationSubview'
import { PurchaseSubview } from '../purchase/PurchaseSubview'
import { useCompactLayout } from '../ui/useMediaQuery'
import { useDockExpand } from '../ui/useDockExpand'
import { subviewForPhase } from './subviewForPhase'

export type DockProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  busy: boolean
  canAct: boolean
  onAction: (action: PhaseAction) => void | Promise<void>
  onPurchaseDraftChange?: (orders: Purchases | null) => void
  onMobilizationDraftChange?: (action: MobilizationAction | null) => void
  onExpandedChange?: (expanded: boolean) => void
  /** Remounts the mobilize subview's internal draft state on entering a new mobilization instance. */
  mobilizeInstanceKey?: string
  /** Mobilization board highlights / selection (draft overlay uses the draft action). */
  onBoardChromeChange?: (chrome: MobilizationBoardChrome) => void
  /** Parent-driven territory click, forwarded to the mobilize subview. */
  boardClickTerritoryId?: TerritoryId | null
  onBoardClickHandled?: () => void
}

/**
 * Single bottom action dock: renders exactly one subview for the active turn phase
 * (purchase, mobilize, or a combat-family subview), sharing one expand/collapse state.
 */
export function Dock({
  state,
  selectedTerritoryId,
  busy,
  canAct,
  onAction,
  onPurchaseDraftChange,
  onMobilizationDraftChange,
  onExpandedChange,
  mobilizeInstanceKey,
  onBoardChromeChange,
  boardClickTerritoryId,
  onBoardClickHandled,
}: DockProps) {
  const compact = useCompactLayout()
  const { expanded, setExpanded } = useDockExpand({ compact, onExpandedChange })
  const subview = subviewForPhase(state.phase)

  function onPurchase(orders: Purchases) {
    void onAction({ kind: 'Purchase', orders })
  }

  function onMobilize(action: MobilizationAction) {
    void onAction({ kind: 'Mobilization', ...action })
  }

  switch (subview) {
    case 'purchase':
      return (
        <PurchaseSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          expanded={expanded}
          onExpandedChange={setExpanded}
          onPurchase={onPurchase}
          onDraftChange={onPurchaseDraftChange}
        />
      )
    case 'mobilize':
      return (
        <MobilizationSubview
          key={mobilizeInstanceKey}
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          expanded={expanded}
          onExpandedChange={setExpanded}
          onMobilize={onMobilize}
          onDraftChange={onMobilizationDraftChange}
          onBoardChromeChange={onBoardChromeChange}
          boardClickTerritoryId={boardClickTerritoryId}
          onBoardClickHandled={onBoardClickHandled}
        />
      )
    case 'combat-select-battle':
      return (
        <CombatSelectBattleSubview
          state={state}
          selectedTerritoryId={selectedTerritoryId}
          busy={busy}
          canAct={canAct}
          compact={compact}
          expanded={expanded}
          onExpandedChange={setExpanded}
          onResolveCombat={onAction}
        />
      )
    case 'combat-casualties':
      return (
        <CombatCasualtiesSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          expanded={expanded}
          onExpandedChange={setExpanded}
          onAction={onAction}
        />
      )
    case 'combat-submerge':
      return (
        <CombatSubmergeSubview
          state={state}
          busy={busy}
          canAct={canAct}
          compact={compact}
          expanded={expanded}
          onExpandedChange={setExpanded}
          onAction={onAction}
        />
      )
    case null:
      return null
  }
}
