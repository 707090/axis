import { AdminApp } from './admin/AdminApp'
import { SeatApp } from './game/SeatApp'
import { useRoute } from './routes'

export default function App() {
  const route = useRoute()

  if (route.kind === 'seat') {
    return <SeatApp gameId={route.gameId} power={route.power} privateKey={route.key} />
  }
  if (route.kind === 'admin') {
    return <AdminApp />
  }

  return (
    <p className="muted" style={{ padding: '2rem' }}>
      No page at <code>{route.path}</code>. <a href="/admin">Go to /admin</a>
    </p>
  )
}
