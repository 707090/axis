import { lazy, Suspense } from 'react'
import { UiScaleControl } from './UiScaleControl'
import { LobbyApp } from './lobby/LobbyApp'
import { appPath, useRoute } from './routes'

const SeatApp = lazy(async () => {
  const { SeatApp: Loaded } = await import('./game/SeatApp')
  return { default: Loaded }
})

const BoardEditor = lazy(async () => {
  const { BoardEditor: Loaded } = await import('./editor/BoardEditor')
  return { default: Loaded }
})

const AdminApp = lazy(async () => {
  const { AdminApp: Loaded } = await import('./admin/AdminApp')
  return { default: Loaded }
})

function RouteFallback() {
  return <p className="boot-status">Loading…</p>
}

export default function App() {
  const route = useRoute()
  const scaleFloat = route.kind === 'seat' ? null : (
    <div className="ui-scale-float">
      <UiScaleControl />
    </div>
  )

  if (route.kind === 'seat') {
    return (
      <Suspense fallback={<RouteFallback />}>
        <SeatApp gameId={route.gameId} seatKeys={route.keys} />
      </Suspense>
    )
  }
  if (route.kind === 'home' || route.kind === 'room') {
    return (
      <>
        {scaleFloat}
        <LobbyApp />
      </>
    )
  }
  if (route.kind === 'admin') {
    return (
      <>
        {scaleFloat}
        <Suspense fallback={<RouteFallback />}>
          <AdminApp />
        </Suspense>
      </>
    )
  }
  if (route.kind === 'editor') {
    return (
      <>
        {scaleFloat}
        <Suspense fallback={<RouteFallback />}>
          <BoardEditor />
        </Suspense>
      </>
    )
  }

  return (
    <>
      {scaleFloat}
      <p className="muted" style={{ padding: '2rem' }}>
        No page at <code>{route.path}</code>. <a href={appPath('/')}>Home</a>
      </p>
    </>
  )
}
