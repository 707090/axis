import { useEffect, useMemo, useState } from 'react'
import type { GameState, PowerId } from '../api/types'
import { actingSeatPower } from '../auth/seatKeys'
import {
  POWER_COLORS,
  allianceName,
  catalogEntryIds,
  powerName,
  ruleset,
} from '../board/catalog'
import { isGameOverPhase } from '../turnPhase'
import { UiScaleControl } from '../../UiScaleControl'
import { formatTurnPhase } from './formatTurnPhase'
import {
  pendingPurchaseChips,
  pendingPurchaseIpc,
  pendingPurchaseQty,
  type PendingPurchaseChip,
} from './pendingPurchaseChips'
import { seatOnlinePowers } from './seatPresence'
import './BoardGameHeader.css'

const INK = '#243447'
const WHITE = '#ffffff'

function powerInk(power: PowerId): string {
  // UK yellow / Japan gold need dark ink on the fill.
  if (power === 2 || power === 3) return INK
  return WHITE
}

function OnlineDot({
  online,
  onAccent,
  lightAccent,
}: {
  online: boolean
  onAccent?: boolean
  lightAccent?: boolean
}) {
  const className = [
    'board-game-header-online',
    online ? 'is-online' : '',
    onAccent ? 'on-accent' : '',
    lightAccent ? 'is-light' : '',
  ]
    .filter(Boolean)
    .join(' ')
  return (
    <span
      className={className}
      title={online ? 'Online' : 'Offline'}
      aria-label={online ? 'Online' : 'Offline'}
    />
  )
}

function YouBadge({ lightAccent }: { lightAccent?: boolean }) {
  return (
    <span
      className={
        lightAccent
          ? 'board-game-header-you on-accent is-light'
          : 'board-game-header-you on-accent'
      }
    >
      YOU
    </span>
  )
}

function PendingChip({
  chip,
  accent,
}: {
  chip: PendingPurchaseChip
  accent: string
}) {
  return (
    <div
      className="board-game-header-pending-chip"
      title={`${chip.name} · ${chip.unitCost * chip.qty} IPC`}
    >
      <div
        className={
          chip.wide
            ? 'board-game-header-pending-chip-body is-wide'
            : 'board-game-header-pending-chip-body'
        }
        style={{ borderLeftColor: accent }}
      >
        <span className="board-game-header-pending-chip-abbrev">{chip.abbrev}</span>
        <span className="board-game-header-pending-chip-qty">{chip.qty}</span>
      </div>
      <span className="board-game-header-pending-chip-cost">
        {chip.unitCost * chip.qty} IPC
      </span>
    </div>
  )
}

export type BoardGameHeaderProps = {
  gameId: string
  state: GameState
  perspectivePower: PowerId
  ownedPowers: readonly PowerId[]
}

/**
 * Full-width split-identity game header: acting power roster, turn/phase status,
 * bank + pending purchases, and settings (UI scale).
 */
export function BoardGameHeader({
  gameId,
  state,
  perspectivePower,
  ownedPowers,
}: BoardGameHeaderProps) {
  const [rosterOpen, setRosterOpen] = useState(false)
  const [pendingOpen, setPendingOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)

  const acting = actingSeatPower(state)
  const phase = state.phase
  const concluded = isGameOverPhase(phase)
  const canAct = !concluded && ownedPowers.includes(acting)
  const winnerName = concluded ? allianceName(phase.victor) : null
  const bank = state.ipc[perspectivePower] ?? 0
  const accent = POWER_COLORS[acting] ?? '#888888'
  const ink = powerInk(acting)
  const online = seatOnlinePowers(gameId)
  const actingOnline = online.has(acting)
  const chips = useMemo(
    () => pendingPurchaseChips(state.pending_purchases),
    [state.pending_purchases],
  )
  const pendingQty = pendingPurchaseQty(state.pending_purchases)
  const pendingIpc = pendingPurchaseIpc(state.pending_purchases)
  const powerIds = catalogEntryIds(ruleset.catalogs.powers) as PowerId[]

  const status = concluded ? 'Game over' : canAct ? 'Your turn' : 'Waiting'
  const statusClass =
    concluded
      ? 'board-game-header-status is-over'
      : canAct
        ? 'board-game-header-status'
        : 'board-game-header-status is-waiting'
  const phaseText = concluded
    ? `${winnerName} won`
    : formatTurnPhase(phase)

  useEffect(() => {
    if (!settingsOpen) return
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setSettingsOpen(false)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [settingsOpen])

  function openRoster() {
    setPendingOpen(false)
    setRosterOpen((open) => !open)
  }

  function openPending() {
    setRosterOpen(false)
    setPendingOpen((open) => !open)
  }

  const popoverOpen = rosterOpen || pendingOpen

  return (
    <>
      <header
        className={
          popoverOpen ? 'board-game-header is-popover-open' : 'board-game-header'
        }
      >
        <div className="board-game-header-acting-wrap">
          <button
            type="button"
            className="board-game-header-acting"
            style={{ background: accent, color: ink }}
            aria-haspopup="dialog"
            aria-expanded={rosterOpen}
            aria-label={`Acting: ${powerName(acting)}. Show all powers.`}
            onClick={openRoster}
          >
            <span className="board-game-header-acting-label">ACTING</span>
            <span className="board-game-header-acting-row">
              <span className="board-game-header-acting-name">{powerName(acting)}</span>
              <OnlineDot
                online={actingOnline}
                onAccent
                lightAccent={ink === INK}
              />
              <span className="board-game-header-caret" aria-hidden="true">
                {rosterOpen ? '▴' : '▾'}
              </span>
            </span>
          </button>

          {rosterOpen ? (
            <>
              <button
                type="button"
                className="board-game-header-dismiss"
                aria-label="Close power roster"
                onClick={() => setRosterOpen(false)}
              />
              <div className="board-game-header-roster" role="dialog" aria-label="Powers">
                {powerIds.map((id) => {
                  const rowInk = powerInk(id)
                  const light = rowInk === INK
                  const mine = ownedPowers.includes(id)
                  const isActing = id === acting
                  return (
                    <div
                      key={id}
                      className={[
                        'board-game-header-roster-row',
                        isActing ? 'is-acting' : '',
                        mine ? 'is-mine' : '',
                      ]
                        .filter(Boolean)
                        .join(' ')}
                      style={{
                        background: POWER_COLORS[id] ?? '#888888',
                        color: rowInk,
                      }}
                    >
                      <span className="board-game-header-roster-name">{powerName(id)}</span>
                      {mine ? <YouBadge lightAccent={light} /> : null}
                      <OnlineDot online={online.has(id)} onAccent lightAccent={light} />
                    </div>
                  )
                })}
              </div>
            </>
          ) : null}
        </div>

        <div className="board-game-header-main">
          <div className={statusClass}>
            {status}
            <span className="board-game-header-phase"> · {phaseText}</span>
          </div>

          <div className="board-game-header-end">
            <div className="board-game-header-bank-group">
              <div className="board-game-header-bank">
                {bank}
                <span className="board-game-header-bank-unit">IPC</span>
              </div>

              <div className="board-game-header-pending-wrap">
                <button
                  type="button"
                  className={
                    pendingQty > 0
                      ? 'board-game-header-icon-btn has-pending'
                      : 'board-game-header-icon-btn'
                  }
                  aria-haspopup="dialog"
                  aria-expanded={pendingOpen}
                  aria-label={
                    pendingQty > 0
                      ? `Pending purchases: ${pendingQty} units, ${pendingIpc} IPC`
                      : 'No pending purchases'
                  }
                  onClick={openPending}
                >
                  <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
                    <path
                      fill="currentColor"
                      d="M4.5 2.5h7l.8 2H14v1.2h-1.1l-.9 8.3H4l-.9-8.3H2V4.5h1.7l.8-2zm1.1 1.2L5.2 4.5h5.6l-.4-.8H5.6zM4.2 5.7l.7 6.8h6.2l.7-6.8H4.2z"
                    />
                  </svg>
                  {pendingQty > 0 ? (
                    <span className="board-game-header-badge">{pendingQty}</span>
                  ) : null}
                </button>

                {pendingOpen ? (
                  <>
                    <button
                      type="button"
                      className="board-game-header-dismiss"
                      aria-label="Close pending purchases"
                      onClick={() => setPendingOpen(false)}
                    />
                    <div
                      className="board-game-header-pending"
                      role="dialog"
                      aria-label="Pending purchases"
                    >
                      <div className="board-game-header-pending-head">
                        <span className="board-game-header-pending-title">
                          PENDING PURCHASES
                        </span>
                        {pendingQty > 0 ? (
                          <span className="board-game-header-pending-total">
                            {pendingIpc} IPC
                          </span>
                        ) : null}
                      </div>
                      {chips.length > 0 ? (
                        <div className="board-game-header-pending-chips">
                          {chips.map((chip) => (
                            <PendingChip key={chip.id} chip={chip} accent={accent} />
                          ))}
                        </div>
                      ) : (
                        <div className="board-game-header-pending-empty">
                          No units on order.
                        </div>
                      )}
                    </div>
                  </>
                ) : null}
              </div>
            </div>

            <button
              type="button"
              className="board-game-header-icon-btn"
              aria-label="Settings"
              onClick={() => {
                setRosterOpen(false)
                setPendingOpen(false)
                setSettingsOpen(true)
              }}
            >
              <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
                <path
                  fill="currentColor"
                  d="M6.6 1.2h2.8l.3 1.5a5.2 5.2 0 0 1 1.3.75l1.45-.55 1.4 2.4-1.15 1a5.3 5.3 0 0 1 0 1.5l1.15 1-1.4 2.4-1.45-.55a5.2 5.2 0 0 1-1.3.75l-.3 1.5H6.6l-.3-1.5a5.2 5.2 0 0 1-1.3-.75l-1.45.55-1.4-2.4 1.15-1a5.3 5.3 0 0 1 0-1.5l-1.15-1 1.4-2.4 1.45.55a5.2 5.2 0 0 1 1.3-.75l.3-1.5zM8 5.4A2.6 2.6 0 1 0 8 10.6 2.6 2.6 0 0 0 8 5.4z"
                />
              </svg>
            </button>
          </div>
        </div>
      </header>

      {settingsOpen ? (
        <div
          className="board-game-settings-scrim"
          role="presentation"
          onClick={() => setSettingsOpen(false)}
        >
          <div
            className="board-game-settings"
            role="dialog"
            aria-modal="true"
            aria-label="Settings"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="board-game-settings-head">
              <span className="board-game-settings-title">SETTINGS</span>
              <button
                type="button"
                className="board-game-settings-close"
                aria-label="Close settings"
                onClick={() => setSettingsOpen(false)}
              >
                Close
              </button>
            </div>
            <UiScaleControl />
          </div>
        </div>
      ) : null}
    </>
  )
}
