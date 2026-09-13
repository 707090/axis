import { BoardEditor } from './editor/BoardEditor'
import { SeatApp } from './game/SeatApp'
import { LobbyApp } from './lobby/LobbyApp'
import { useRoute } from './routes'

export default function App() {
  const route = useRoute()

  if (route.kind === 'seat') {
    return <SeatApp gameId={route.gameId} power={route.power} privateKey={route.key} />
  }
  if (route.kind === 'lobby') {
    return <LobbyApp />
  }
  if (route.kind === 'editor') {
    return <BoardEditor />
  }

  return (
    <p className="muted" style={{ padding: '2rem' }}>
      No page at <code>{route.path}</code>. <a href="/">Go to lobby</a>
      {' · '}
      <a href="/editor">Board editor</a>
    </p>
  )
}
