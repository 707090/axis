import { AdminApp } from './admin/AdminApp'
import { BoardEditor } from './editor/BoardEditor'
import { SeatApp } from './game/SeatApp'
import { useRoute } from './routes'

export default function App() {
  const route = useRoute()

  if (route.kind === 'seat') {
    return <SeatApp gameId={route.gameId} power={route.power} privateKey={route.key} />
  }
  if (route.kind === 'editor') {
    return <BoardEditor />
  }
  if (route.kind === 'home') {
    return <AdminApp />
  }

  return (
    <p className="muted" style={{ padding: '2rem' }}>
      No page at <code>{route.path}</code>. <a href="/">Go home</a>
      {' · '}
      <a href="/editor">Board editor</a>
    </p>
  )
}
