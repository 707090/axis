import { useCallback, useEffect, useState } from 'react'
import { ApiError, claimSeat, getRoom, leaveSeat, listMyGames, roomWebSocketUrl, startRoom } from './api/lobby'
import { parseRoomWsMessage } from './api/roomWs'
import type { Player, PlayerGame, Room } from './api/types'
import { navigate, seatUrl } from '../routes'

const WS_RECONNECT_MIN_MS = 500
const WS_RECONNECT_MAX_MS = 8000

type Props = {
  player: Player
  roomId: string
}

export function RoomPage({ player, roomId }: Props) {
  const [room, setRoom] = useState<Room | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [myGames, setMyGames] = useState<PlayerGame[]>([])

  const applyRoom = useCallback(
    async (next: Room) => {
      setRoom(next)
      if (next.game_id) {
        try {
          const games = await listMyGames()
          setMyGames(games.filter((game) => game.game_id === next.game_id))
        } catch {
          // Keep last known memberships if the follow-up GET fails.
        }
      } else {
        setMyGames([])
      }
    },
    [],
  )

  const refresh = useCallback(async () => {
    const next = await getRoom(roomId)
    await applyRoom(next)
  }, [applyRoom, roomId])

  useEffect(() => {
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
      try {
        await refresh()
        if (!cancelled) setError(null)
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
        }
      }
      if (cancelled) return

      const ws = new WebSocket(roomWebSocketUrl(roomId))
      socket = ws

      ws.onopen = () => {
        backoffMs = WS_RECONNECT_MIN_MS
      }

      ws.onmessage = (event) => {
        if (typeof event.data !== 'string') return
        const message = parseRoomWsMessage(event.data)
        if (!message) return
        void applyRoom(message.room)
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
  }, [applyRoom, refresh, roomId])

  async function withBusy(run: () => Promise<void>) {
    setBusy(true)
    setError(null)
    try {
      await run()
    } catch (err) {
      setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  const seatsFilled = room?.seats.every((seat) => seat.player_name) ?? false
  const isHost = room?.host_name === player.name
  return (
    <div className="lobby">
      <header className="lobby-header">
        <p>
          <button type="button" className="linkish" onClick={() => navigate('/')}>
            ← Rooms
          </button>
        </p>
        <h1>Room</h1>
        {room ? (
          <p className="muted">
            {room.settings.ruleset_id} · host {room.host_name} · {room.status}
          </p>
        ) : null}
      </header>

      {error ? (
        <div className="error" role="alert">
          {error}
        </div>
      ) : null}

      {room ? (
        <>
          <section className="panel">
            <div className="panel-header">
              <h2>Settings</h2>
            </div>
            <p>
              Map / edition: <strong>{room.settings.ruleset_id}</strong>
            </p>
            <fieldset className="future-settings" disabled>
              <legend>Coming later</legend>
              <label>
                Dice roll mode
                <select defaultValue="server">
                  <option value="server">Server rolls</option>
                </select>
              </label>
              <label>
                Initial setup
                <select defaultValue="standard">
                  <option value="standard">Standard</option>
                </select>
              </label>
              <label>
                <input type="checkbox" /> Enable bidding
              </label>
              <label>
                Victory conditions
                <select defaultValue="standard">
                  <option value="standard">Standard</option>
                </select>
              </label>
            </fieldset>
          </section>

          <section className="panel">
            <div className="panel-header">
              <h2>Seats</h2>
            </div>
            <ul className="seat-list">
              {room.seats.map((seat) => {
                const mine = seat.player_name === player.name
                const empty = !seat.player_name
                return (
                  <li key={seat.power_id}>
                    <span>
                      <strong>{seat.power_name}</strong>
                      <span className="muted"> · {seat.player_name ?? 'open'}</span>
                    </span>
                    {room.status === 'open' ? (
                      empty ? (
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => void withBusy(async () => setRoom(await claimSeat(room.id, seat.power_id)))}
                        >
                          Claim
                        </button>
                      ) : mine ? (
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() =>
                            void withBusy(async () => {
                              await leaveSeat(room.id, seat.power_id)
                              await refresh()
                            })
                          }
                        >
                          Leave
                        </button>
                      ) : null
                    ) : null}
                  </li>
                )
              })}
            </ul>
          </section>

          {room.status === 'open' && isHost ? (
            <section className="panel">
              <button
                type="button"
                disabled={busy || !seatsFilled}
                onClick={() =>
                  void withBusy(async () => {
                    await startRoom(room.id)
                    await refresh()
                  })
                }
              >
                Start game
              </button>
              {!seatsFilled ? <p className="muted">Every power must be claimed before start.</p> : null}
            </section>
          ) : null}

          {myGames.length > 0 ? (
            <p>
              <a className="linkish" href={seatUrl(myGames[0].game_id)}>
                Open table
              </a>
            </p>
          ) : null}
        </>
      ) : (
        <p className="muted">Loading room…</p>
      )}
    </div>
  )
}
