import { useCallback, useEffect, useRef, useState } from 'react'
import {
  ApiError,
  gameWebSocketUrl,
  getGame,
  parseGameWsMessage,
  playAction,
} from '../api/games'
import type { GameResponse, PhaseAction, PowerId } from '../api/types'
import { powerName } from './board/catalog'
import { isSeatKeyValid, signPhaseAction } from './auth/seatKeys'
import { FeatureBoot } from '../boot'
import { PlayerGameView } from './PlayerGameView'
import { RotateGate } from './RotateGate'
import './SeatApp.css'

const WS_RECONNECT_MIN_MS = 500
const WS_RECONNECT_MAX_MS = 8000

export type SeatAppProps = {
  gameId: string
  power: PowerId
  /** Seat signing key from the URL; never persisted. */
  privateKey: string
}

/** Single-seat view for one player: fixed perspective, actions signed with the URL key. */
export function SeatApp(props: SeatAppProps) {
  return (
    <FeatureBoot>
      <SeatSession {...props} />
    </FeatureBoot>
  )
}

function SeatSession({ gameId, power, privateKey }: SeatAppProps) {
  const [game, setGame] = useState<GameResponse | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const gameRef = useRef<GameResponse | null>(null)

  const keyValid = isSeatKeyValid(privateKey)

  const applyGame = useCallback((next: GameResponse) => {
    const current = gameRef.current
    if (current && next.history.length <= current.history.length) {
      return
    }
    gameRef.current = next
    setGame(next)
  }, [])

  const refresh = useCallback(async () => {
    const next = await getGame(gameId)
    applyGame(next)
  }, [applyGame, gameId])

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

  // Live board sync: full GameResponse snapshots after opponent commits.
  useEffect(() => {
    if (!keyValid) return

    let cancelled = false
    let socket: WebSocket | null = null
    let reconnectTimer: number | undefined
    let backoffMs = WS_RECONNECT_MIN_MS

    const clearReconnect = () => {
      if (reconnectTimer !== undefined) {
        window.clearTimeout(reconnectTimer)
        reconnectTimer = undefined
      }
    }

    const scheduleReconnect = () => {
      clearReconnect()
      reconnectTimer = window.setTimeout(() => {
        void connect()
      }, backoffMs)
      backoffMs = Math.min(backoffMs * 2, WS_RECONNECT_MAX_MS)
    }

    const connect = async () => {
      if (cancelled) return
      // Heal gaps from broadcasts missed while disconnected.
      await refresh().catch(() => {})
      if (cancelled) return

      const ws = new WebSocket(gameWebSocketUrl(gameId))
      socket = ws

      ws.onopen = () => {
        backoffMs = WS_RECONNECT_MIN_MS
      }

      ws.onmessage = (event) => {
        if (typeof event.data !== 'string') return
        const next = parseGameWsMessage(event.data)
        if (next) applyGame(next)
      }

      ws.onclose = () => {
        if (socket === ws) socket = null
        if (!cancelled) scheduleReconnect()
      }

      ws.onerror = () => {
        ws.close()
      }
    }

    void connect()

    return () => {
      cancelled = true
      clearReconnect()
      socket?.close()
      socket = null
    }
  }, [applyGame, gameId, keyValid, refresh])

  async function onAction(action: PhaseAction) {
    if (!game) return
    setBusy(true)
    setError(null)
    try {
      const historyLen = game.history.length
      const signature = await signPhaseAction(gameId, historyLen, action, privateKey)
      const next = await playAction(gameId, {
        action,
        history_len: historyLen,
        signature,
      })
      applyGame(next)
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
      <RotateGate />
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
