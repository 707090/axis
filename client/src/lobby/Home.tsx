import { useCallback, useEffect, useState } from 'react'
import { ApiError, createRoom, listMyGames, listProfiles, listRooms } from './api/lobby'
import type { Player, PlayerGame, ProfileSummary, Room } from './api/types'
import { navigate, seatUrl } from '../routes'

type Props = {
  player: Player
  onSignOut: () => void
}

function gamesByTable(games: PlayerGame[]): PlayerGame[][] {
  const groups = new Map<string, PlayerGame[]>()
  const order: PlayerGame[][] = []
  for (const game of games) {
    let group = groups.get(game.game_id)
    if (!group) {
      group = []
      groups.set(game.game_id, group)
      order.push(group)
    }
    group.push(game)
  }
  for (const group of order) {
    group.sort((a, b) => a.power_id - b.power_id)
  }
  return order
}

/** Prefer the 1942 edition when present; otherwise the first listed profile. */
function defaultProfileId(profiles: ProfileSummary[]): string | undefined {
  return profiles.find((profile) => profile.id === '1942')?.id ?? profiles[0]?.id
}

export function Home({ player, onSignOut }: Props) {
  const [rooms, setRooms] = useState<Room[]>([])
  const [games, setGames] = useState<PlayerGame[]>([])
  const [profiles, setProfiles] = useState<ProfileSummary[]>([])
  const [selectedProfileId, setSelectedProfileId] = useState<string>('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const refresh = useCallback(async () => {
    const [nextRooms, nextGames, nextProfiles] = await Promise.all([listRooms(), listMyGames(), listProfiles()])
    setRooms(nextRooms)
    setGames(nextGames)
    setProfiles(nextProfiles)
    setSelectedProfileId((current) => {
      if (current && nextProfiles.some((profile) => profile.id === current)) return current
      return defaultProfileId(nextProfiles) ?? ''
    })
  }, [])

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
    if (!selectedProfileId) {
      setError('No profiles available on this server.')
      return
    }
    setBusy(true)
    setError(null)
    try {
      const room = await createRoom(selectedProfileId)
      navigate(`/rooms/${room.id}`)
    } catch (err) {
      setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  const profileName = (profileId: string) => profiles.find((profile) => profile.id === profileId)?.name ?? profileId

  return (
    <div className="lobby">
      <header className="lobby-header">
        <h1>Axis lobby</h1>
        <p>
          Signed in as <strong>{player.name}</strong>
          <span className="muted"> · rating {player.rating}</span>
          {' · '}
          <button type="button" className="linkish" onClick={onSignOut}>
            Sign out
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
          <div className="panel-actions">
            <label className="profile-picker">
              <span className="muted">Profile</span>
              <select
                value={selectedProfileId}
                disabled={busy || profiles.length === 0}
                onChange={(event) => setSelectedProfileId(event.target.value)}
              >
                {profiles.map((profile) => (
                  <option key={profile.id} value={profile.id}>
                    {profile.name}
                  </option>
                ))}
              </select>
            </label>
            <button type="button" disabled={busy || !selectedProfileId} onClick={() => void onCreate()}>
              Create room
            </button>
          </div>
        </div>
        {rooms.length === 0 ? (
          <p className="muted">No open rooms.</p>
        ) : (
          <ul className="item-list">
            {rooms.map((room) => {
              const filled = room.seats.filter((seat) => seat.player_id).length
              return (
                <li key={room.id}>
                  <button type="button" className="linkish" onClick={() => navigate(`/rooms/${room.id}`)}>
                    {profileName(room.settings.profile_id)} · {filled}/{room.seats.length} seats · host {room.host_name}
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
          <p className="muted">No started games for this account yet.</p>
        ) : (
          <ul className="item-list">
            {gamesByTable(games).map((seats) => {
              const gameId = seats[0].game_id
              return (
                <li key={gameId}>
                  <a className="linkish" href={seatUrl(gameId)}>
                    {seats.map((seat) => seat.power_name).join(', ')} · {seats[0].ruleset_id}
                  </a>
                </li>
              )
            })}
          </ul>
        )}
      </section>
    </div>
  )
}
