import { useCallback, useEffect, useState } from 'react'
import { ApiError, currentPlayer } from './api/lobby'
import type { Player } from './api/types'
import { Home } from './Home'
import { NameScreen } from './NameScreen'
import { RoomPage } from './RoomPage'
import { navigate, useRoute } from './routes'
import { clearPlayerName, loadPlayerName, storePlayerName } from './session'
import './App.css'

export default function App() {
  const route = useRoute()
  const [player, setPlayer] = useState<Player | null>(null)
  const [booting, setBooting] = useState(() => loadPlayerName() !== null)

  const acceptPlayer = useCallback((next: Player) => {
    storePlayerName(next.name)
    setPlayer(next)
  }, [])

  const onSignOut = useCallback(() => {
    clearPlayerName()
    setPlayer(null)
    navigate('/')
  }, [])

  useEffect(() => {
    const stored = loadPlayerName()
    if (!stored) {
      setBooting(false)
      return
    }
    void (async () => {
      try {
        setPlayer(await currentPlayer(stored))
      } catch (err) {
        if (err instanceof ApiError && (err.status === 401 || err.status === 404)) {
          clearPlayerName()
          setPlayer(null)
        }
      } finally {
        setBooting(false)
      }
    })()
  }, [])

  if (booting) {
    return (
      <p className="muted" style={{ padding: '2rem' }}>
        Loading…
      </p>
    )
  }

  if (!player) {
    return <NameScreen onLoggedIn={acceptPlayer} />
  }

  if (route.kind === 'room') {
    return <RoomPage player={player} roomId={route.id} />
  }
  if (route.kind === 'notFound') {
    return (
      <p className="muted" style={{ padding: '2rem' }}>
        No page at <code>{route.path}</code>.{' '}
        <button type="button" className="linkish" onClick={() => navigate('/')}>
          Home
        </button>
      </p>
    )
  }

  return <Home player={player} onSignOut={onSignOut} />
}
