import { useEffect, useState, type ReactNode } from 'react'
import { ensureEngine } from './game/engine'
import { ensureGeometry } from './game/board/catalog'

/** Load WASM + map geometry before game/editor UI mounts. Import only from those lazy routes. */
export function FeatureBoot({ children }: { children: ReactNode }) {
  const [ready, setReady] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let cancelled = false
    void Promise.all([ensureEngine(), ensureGeometry()])
      .then(() => {
        if (!cancelled) setReady(true)
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err))
        }
      })
    return () => {
      cancelled = true
    }
  }, [])

  if (error) {
    return <p className="boot-status boot-error">{error}</p>
  }
  if (!ready) {
    return <p className="boot-status">Loading…</p>
  }
  return children
}
