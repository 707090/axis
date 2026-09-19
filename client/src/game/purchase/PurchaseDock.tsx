import type { GameState, PhaseAction } from '../api/types'
import './PurchaseDock.css'

export type PurchaseDockProps = {
  state: GameState
  busy: boolean
  canAct: boolean
  onPurchase: (action: PhaseAction) => void
  /** When true (mobile expanded), board taps should collapse the dock. */
  onExpandedChange?: (expanded: boolean) => void
}

/**
 * Bottom production dock for the Purchase phase.
 * Layout shell only — chrome and order state land in follow-up commits.
 */
export function PurchaseDock({
  state,
  canAct,
  onExpandedChange: _onExpandedChange,
}: PurchaseDockProps) {
  const inPurchase = state.phase === 'Purchase'
  if (!canAct || !inPurchase) return null

  return (
    <div className="purchase-dock" data-purchase-dock="">
      <div className="purchase-dock-placeholder muted">Production</div>
    </div>
  )
}
