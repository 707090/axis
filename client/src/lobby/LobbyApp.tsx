import { useCallback, useEffect, useState } from 'react'
import { ApiError, currentPlayer, logout } from './api/lobby'
import type { Player } from './api/types'
import { AuthScreen } from './AuthScreen'
import { Home } from './Home'
import { RoomPage } from './RoomPage'
import { PresenceProvider } from './presence/PresenceContext'
import { navigate, useRoute } from '../routes'
import './lobby.css'

export function LobbyApp() {
  const route = useRoute()
  const [player, setPlayer] = useState<Player | null>(null)
  const [booting, setBooting] = useState(true)

  const acceptPlayer = useCallback((next: Player) => {
    setPlayer(next)
  }, [])

  const onSignOut = useCallback(() => {
    void logout().finally(() => {
      setPlayer(null)
      navigate('/')
    })
  }, [])

  useEffect(() => {
    void (async () => {
      try {
        setPlayer(await currentPlayer())
      } catch (err) {
        if (!(err instanceof ApiError && err.status === 401)) {
          console.error(err)
        }
        setPlayer(null)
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
    return <AuthScreen onLoggedIn={acceptPlayer} />
  }

  return (
    <PresenceProvider>
      {route.kind === 'room' ? (
        <RoomPage player={player} roomId={route.id} />
      ) : (
        <Home player={player} onSignOut={onSignOut} />
      )}
    </PresenceProvider>
  )
}
