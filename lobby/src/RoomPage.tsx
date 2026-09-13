import { useCallback, useEffect, useState } from 'react'
import { ApiError, claimSeat, getRoom, leaveSeat, listMyGames, startRoom } from './api/lobby'
import type { Player, PlayerGame, Room } from './api/types'
import { gameSeatUrl, navigate } from './routes'

type Props = {
  player: Player
  roomId: string
}

export function RoomPage({ player, roomId }: Props) {
  const [room, setRoom] = useState<Room | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [myGame, setMyGame] = useState<PlayerGame | null>(null)

  const refresh = useCallback(async () => {
    const next = await getRoom(player.name, roomId)
    setRoom(next)
    if (next.game_id) {
      const games = await listMyGames(player.name)
      setMyGame(games.find((game) => game.game_id === next.game_id) ?? null)
    }
  }, [player.name, roomId])

  useEffect(() => {
    let cancelled = false
    async function load() {
      try {
        await refresh()
        if (!cancelled) setError(null)
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
        }
      }
    }
    void load()
    const timer = window.setInterval(() => void load(), 3000)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [refresh])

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
                          onClick={() => void withBusy(async () => setRoom(await claimSeat(player.name, room.id, seat.power_id)))}
                        >
                          Claim
                        </button>
                      ) : mine ? (
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() =>
                            void withBusy(async () => {
                              await leaveSeat(player.name, room.id, seat.power_id)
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
                    await startRoom(player.name, room.id)
                    await refresh()
                  })
                }
              >
                Start game
              </button>
              {!seatsFilled ? <p className="muted">Every power must be claimed before start.</p> : null}
            </section>
          ) : null}

          {myGame ? (
            <p>
              <a className="linkish" href={gameSeatUrl(myGame.game_id, myGame.power_id, myGame.private_key)}>
                Open {myGame.power_name} table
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
