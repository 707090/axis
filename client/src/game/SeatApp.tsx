import { useCallback, useEffect, useState } from 'react'
import { ApiError, getGame, playAction } from '../api/games'
import type { GameResponse, PhaseAction, PowerId } from '../api/types'
import { powerName } from '../board/catalog'
import { isSeatKeyValid, signPhaseAction } from '../auth/seatKeys'
import { PlayerGameView } from './PlayerGameView'
import './SeatApp.css'

const POLL_MS = 3000

export type SeatAppProps = {
  gameId: string
  power: PowerId
  /** Seat signing key from the URL; never persisted. */
  privateKey: string
}

/** Single-seat view for one player: fixed perspective, actions signed with the URL key. */
export function SeatApp({ gameId, power, privateKey }: SeatAppProps) {
  const [game, setGame] = useState<GameResponse | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const keyValid = isSeatKeyValid(privateKey)

  const refresh = useCallback(async () => {
    setGame(await getGame(gameId))
  }, [gameId])

  useEffect(() => {
    if (!keyValid) return
    void refresh().catch((err: unknown) => {
      const detail = err instanceof Error ? err.message : String(err)
      setError(
        err instanceof ApiError && err.status !== 500
          ? `No game found for this link (${detail}). Ask the game host for a fresh link.`
          : detail,
      )
    })
  }, [refresh, keyValid])

  // Poll so a player sees opponents' moves without reloading.
  useEffect(() => {
    if (!keyValid) return
    const timer = window.setInterval(() => {
      if (busy) return
      void refresh().catch(() => {})
    }, POLL_MS)
    return () => window.clearInterval(timer)
  }, [refresh, busy, keyValid])

  async function onAction(action: PhaseAction) {
    if (!game) return
    setBusy(true)
    setError(null)
    try {
      const signature = await signPhaseAction(gameId, game.history_len, action, privateKey)
      setGame(
        await playAction(gameId, {
          action,
          history_len: game.history_len,
          signature,
        }),
      )
    } catch (err) {
      setError(
        err instanceof ApiError || err instanceof Error ? err.message : String(err),
      )
      await refresh().catch(() => {})
    } finally {
      setBusy(false)
    }
  }

  if (!keyValid) {
    return (
      <p className="error seat-app-status" role="alert">
        This seat link is invalid: its <code>key</code> is not a seat signing key. Ask the
        game host for a fresh link.
      </p>
    )
  }

  return (
    <div className="seat-app">
      <div className="seat-app-banner">
        <strong>{powerName(power)}</strong>
        <code>{gameId}</code>
      </div>
      {error ? (
        <div className="error" role="alert">
          {error}
        </div>
      ) : null}
      {game ? (
        <PlayerGameView
          game={game}
          perspectivePower={power}
          busy={busy}
          onAction={onAction}
        />
      ) : error ? null : (
        <p className="muted seat-app-status">Loading game…</p>
      )}
    </div>
  )
}
