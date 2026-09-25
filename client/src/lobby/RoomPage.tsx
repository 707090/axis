import { useCallback, useEffect, useState } from 'react'
import {
  ApiError,
  claimSeat,
  getRoom,
  leaveSeat,
  listMyGames,
  listRulesets,
  roomWebSocketUrl,
  startRoom,
  updateRoomSettings,
} from './api/lobby'
import { parseRoomWsMessage } from './api/roomWs'
import type { DiceMode, GameOptions, Player, PlayerGame, Room, RulesetSummary } from './api/types'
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

function defaultChoice(choices: Record<string, string>): string {
  if ('standard' in choices) return 'standard'
  if ('off' in choices) return 'off'
  const keys = Object.keys(choices)
  return keys[0] ?? ''
}

function effectiveOptions(room: Room, ruleset: RulesetSummary | undefined): GameOptions {
  const existing = room.settings.options
  const choices: Record<string, string> = { ...(existing?.optional_rule_choices ?? {}) }
  for (const [category, cat] of Object.entries(ruleset?.optional_rules ?? {})) {
    if (!(category in choices)) {
      choices[category] = defaultChoice(cat)
    }
  }
  return {
    dice_mode: existing?.dice_mode ?? 'Normal',
    sbr_escorts_interceptors: existing?.sbr_escorts_interceptors ?? false,
    optional_rule_choices: Object.keys(choices).length > 0 ? choices : undefined,
  }
}

export function RoomPage({ player, roomId }: Props) {
  const [room, setRoom] = useState<Room | null>(null)
  const [ruleset, setRuleset] = useState<RulesetSummary | undefined>(undefined)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [myGames, setMyGames] = useState<PlayerGame[]>([])

  const applyRoom = useCallback(async (next: Room) => {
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
  }, [])

  const refresh = useCallback(async () => {
    const next = await getRoom(roomId)
    await applyRoom(next)
  }, [applyRoom, roomId])

  useEffect(() => {
    let cancelled = false
    void listRulesets()
      .then((rulesets) => {
        if (!cancelled) setRuleset(rulesets[0])
      })
      .catch(() => {
        // Settings selects stay empty if rulesets fail; room WS still works.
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

  async function patchOptions(next: GameOptions) {
    if (!room) return
    await withBusy(async () => {
      const updated = await updateRoomSettings(room.id, next)
      await applyRoom(updated)
    })
  }

  const seatsFilled = room?.seats.every((seat) => seat.player_name) ?? false
  const isHost = room?.host_name === player.name
  const canEditSettings = Boolean(room && room.status === 'open' && isHost)
  const options = room ? effectiveOptions(room, ruleset) : null
  const optionalCategories = Object.entries(ruleset?.optional_rules ?? {})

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

      {room && options ? (
        <>
          <section className="panel">
            <div className="panel-header">
              <h2>Settings</h2>
            </div>
            <p>
              Map / edition: <strong>{room.settings.ruleset_id}</strong>
            </p>
            <fieldset className="room-settings" disabled={!canEditSettings || busy}>
              <legend>{canEditSettings ? 'Game options' : 'Game options (locked)'}</legend>
              <label>
                Dice mode
                <select
                  value={options.dice_mode ?? 'Normal'}
                  onChange={(event) =>
                    void patchOptions({
                      ...options,
                      dice_mode: event.target.value as DiceMode,
                    })
                  }
                >
                  <option value="Normal">Normal</option>
                  <option value="LowLuck">Low luck</option>
                </select>
              </label>
              <label className="room-settings-check">
                <input
                  type="checkbox"
                  checked={options.sbr_escorts_interceptors ?? false}
                  onChange={(event) =>
                    void patchOptions({
                      ...options,
                      sbr_escorts_interceptors: event.target.checked,
                    })
                  }
                />
                SBR escorts / interceptors
              </label>
              {optionalCategories.map(([category, choices]) => {
                const choiceIds = Object.keys(choices)
                const value = options.optional_rule_choices?.[category] ?? defaultChoice(choices)
                return (
                  <label key={category}>
                    {labelize(category)}
                    <select
                      value={value}
                      onChange={(event) =>
                        void patchOptions({
                          ...options,
                          optional_rule_choices: {
                            ...(options.optional_rule_choices ?? {}),
                            [category]: event.target.value,
                          },
                        })
                      }
                    >
                      {choiceIds.map((choiceId) => (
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
