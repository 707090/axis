import { useCallback, useEffect, useState } from 'react'
import { ApiError, createRoom, listMyGames, listRooms, listRulesets } from './api/lobby'
import type { Player, PlayerGame, Room, RulesetSummary } from './api/types'
import { gameSeatUrl, navigate } from './routes'

type Props = {
  player: Player
  onSignOut: () => void
}

export function Home({ player, onSignOut }: Props) {
  const [rooms, setRooms] = useState<Room[]>([])
  const [games, setGames] = useState<PlayerGame[]>([])
  const [rulesets, setRulesets] = useState<RulesetSummary[]>([])
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const refresh = useCallback(async () => {
    const [nextRooms, nextGames, nextRulesets] = await Promise.all([
      listRooms(player.name),
      listMyGames(player.name),
      listRulesets(player.name),
    ])
    setRooms(nextRooms)
    setGames(nextGames)
    setRulesets(nextRulesets)
  }, [player.name])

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

  async function onCreate() {
    const rulesetId = rulesets[0]?.id
    if (!rulesetId) {
      setError('No rulesets available on this server.')
      return
    }
    setBusy(true)
    setError(null)
    try {
      const room = await createRoom(player.name, rulesetId)
      navigate(`/rooms/${room.id}`)
    } catch (err) {
      setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="lobby">
      <header className="lobby-header">
        <h1>Axis lobby</h1>
        <p>
          Signed in as <strong>{player.name}</strong>
          <span className="muted"> · rating {player.rating}</span>
          {' · '}
          <button type="button" className="linkish" onClick={onSignOut}>
            Change name
          </button>
        </p>
      </header>

      {error ? (
        <div className="error" role="alert">
          {error}
        </div>
      ) : null}

      <section className="panel">
        <div className="panel-header">
          <h2>Open rooms</h2>
          <button type="button" disabled={busy || rulesets.length === 0} onClick={() => void onCreate()}>
            Create room
          </button>
        </div>
        {rooms.length === 0 ? (
          <p className="muted">No open rooms.</p>
        ) : (
          <ul className="item-list">
            {rooms.map((room) => {
              const filled = room.seats.filter((seat) => seat.player_name).length
              return (
                <li key={room.id}>
                  <button type="button" className="linkish" onClick={() => navigate(`/rooms/${room.id}`)}>
                    {room.settings.ruleset_id} · {filled}/{room.seats.length} seats · host {room.host_name}
                  </button>
                </li>
              )
            })}
          </ul>
        )}
      </section>

      <section className="panel">
        <div className="panel-header">
          <h2>Your games</h2>
        </div>
        {games.length === 0 ? (
          <p className="muted">No started games for this name yet.</p>
        ) : (
          <ul className="item-list">
            {games.map((game) => (
              <li key={`${game.game_id}-${game.power_id}`}>
                <a className="linkish" href={gameSeatUrl(game.game_id, game.power_id, game.private_key)}>
                  {game.power_name} · {game.ruleset_id}
                </a>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  )
}
