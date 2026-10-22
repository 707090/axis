import { useCallback, useEffect, useState } from 'react'
import { getGame } from '../game/api/games'
import {
  ApiError,
  claimSeat,
  getRoom,
  leaveSeat,
  listProfiles,
  roomWebSocketUrl,
  startRoom,
  updateRoomSettings,
} from './api/lobby'
import { parseRoomWsMessage } from './api/roomWs'
import type { Player, ProfileSummary, Room } from './api/types'
import { navigate, seatUrl } from '../routes'

const WS_RECONNECT_MIN_MS = 500
const WS_RECONNECT_MAX_MS = 8000

type Props = {
  player: Player
  roomId: string
}

function labelize(id: string): string {
  return id.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase())
}

function effectiveSelections(room: Room, profile: ProfileSummary | undefined): Record<string, string> {
  const selections: Record<string, string> = { ...(room.settings.selections ?? {}) }
  for (const option of profile?.options ?? []) {
    if (!(option.id in selections)) {
      selections[option.id] = option.default
    }
  }
  return selections
}

/** Room id equals game id after start; bounce stale lobby links to the table. */
async function redirectIfGameExists(roomId: string): Promise<boolean> {
  try {
    await getGame(roomId)
    window.location.replace(seatUrl(roomId))
    return true
  } catch {
    return false
  }
}

export function RoomPage({ player, roomId }: Props) {
  const [room, setRoom] = useState<Room | null>(null)
  const [profiles, setProfiles] = useState<ProfileSummary[]>([])
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const refresh = useCallback(async (): Promise<'ok' | 'redirected'> => {
    try {
      setRoom(await getRoom(roomId))
      return 'ok'
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) {
        if (await redirectIfGameExists(roomId)) return 'redirected'
      }
      throw err
    }
  }, [roomId])

  useEffect(() => {
    let cancelled = false
    void listProfiles()
      .then((next) => {
        if (!cancelled) setProfiles(next)
      })
      .catch(() => {
        // Settings selects stay empty if profiles fail; room WS still works.
      })
    return () => {
      cancelled = true
    }
  }, [])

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
        const result = await refresh()
        if (result === 'redirected' || cancelled) return
        setError(null)
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
        }
        // Missing room (and no game) — do not spin the websocket reconnect loop.
        if (err instanceof ApiError && err.status === 404) {
          return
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
        setRoom(message.room)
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
  }, [refresh, roomId])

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

  async function patchSettings(profileId: string, selections: Record<string, string>) {
    if (!room) return
    await withBusy(async () => {
      setRoom(await updateRoomSettings(room.id, { profile_id: profileId, selections }))
    })
  }

  const seatsFilled = room?.seats.every((seat) => seat.player_id) ?? false
  const isHost = room?.host_id === player.id
  const canEditSettings = Boolean(room && isHost)
  const profile = room ? profiles.find((entry) => entry.id === room.settings.profile_id) : undefined
  const selections = room ? effectiveSelections(room, profile) : null
  const myAllianceId = room?.seats.find((seat) => seat.player_id === player.id)?.alliance_id
  const profileLabel = profile?.name ?? room?.settings.profile_id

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
            {profileLabel} · host {room.host_name}
          </p>
        ) : null}
      </header>

      {error ? (
        <div className="error" role="alert">
          {error}
        </div>
      ) : null}

      {room && selections ? (
        <>
          <section className="panel">
            <div className="panel-header">
              <h2>Settings</h2>
            </div>
            <fieldset className="room-settings" disabled={!canEditSettings || busy}>
              <legend>{canEditSettings ? 'Game options' : 'Game options (locked)'}</legend>
              <label>
                Profile
                <select
                  value={room.settings.profile_id}
                  onChange={(event) => {
                    const nextProfileId = event.target.value
                    if (nextProfileId === room.settings.profile_id) return
                    // New profile's option defaults apply; do not carry over foreign keys.
                    void patchSettings(nextProfileId, {})
                  }}
                >
                  {(profiles.length > 0 ? profiles : [{ id: room.settings.profile_id, name: profileLabel ?? room.settings.profile_id, options: [] }]).map(
                    (entry) => (
                      <option key={entry.id} value={entry.id}>
                        {entry.name}
                      </option>
                    ),
                  )}
                </select>
              </label>
              {(profile?.options ?? []).map((option) => {
                const value = selections[option.id] ?? option.default
                return (
                  <label key={option.id}>
                    {labelize(option.id)}
                    <select
                      value={value}
                      onChange={(event) =>
                        void patchSettings(room.settings.profile_id, {
                          ...selections,
                          [option.id]: event.target.value,
                        })
                      }
                    >
                      {option.choices.map((choiceId) => (
                        <option key={choiceId} value={choiceId}>
                          {labelize(choiceId)}
                        </option>
                      ))}
                    </select>
                  </label>
                )
              })}
            </fieldset>
          </section>

          <section className="panel">
            <div className="panel-header">
              <h2>Seats</h2>
            </div>
            <ul className="seat-list">
              {room.seats.map((seat) => {
                const mine = seat.player_id === player.id
                const empty = !seat.player_id
                const sameAlliance = myAllianceId === undefined || seat.alliance_id === myAllianceId
                return (
                  <li key={seat.power_id}>
                    <span>
                      <strong>{seat.power_name}</strong>
                      <span className="muted"> · {seat.player_name ?? 'open'}</span>
                    </span>
                    {empty && sameAlliance ? (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void withBusy(async () => setRoom(await claimSeat(room.id, seat.power_id)))}
                      >
                        Claim
                      </button>
                    ) : empty ? (
                      <span className="muted">other side</span>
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
                    ) : null}
                  </li>
                )
              })}
            </ul>
          </section>

          {isHost ? (
            <section className="panel">
              <button
                type="button"
                disabled={busy || !seatsFilled}
                onClick={() =>
                  void withBusy(async () => {
                    const { game_id } = await startRoom(room.id)
                    navigate(`/game/${encodeURIComponent(game_id)}`)
                  })
                }
              >
                Start game
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() =>
                  void withBusy(async () => {
                    const { game_id } = await startRoom(room.id, { hotseat: true })
                    navigate(`/game/${encodeURIComponent(game_id)}`)
                  })
                }
              >
                Start hotseat
              </button>
              {!seatsFilled ? <p className="muted">Every power must be claimed before start.</p> : null}
              <p className="muted">Hotseat assigns every power to you and starts immediately.</p>
            </section>
          ) : null}
        </>
      ) : (
        <p className="muted">Loading room…</p>
      )}
    </div>
  )
}
