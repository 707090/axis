import { useEffect, useState } from 'react'
import './RotateGate.css'

/** Touch devices held upright: the board needs the wide axis. */
const PORTRAIT_TOUCH = '(orientation: portrait) and (pointer: coarse)'

type LockableOrientation = ScreenOrientation & {
  lock?: (orientation: 'landscape') => Promise<void>
}

function orientationLock(): LockableOrientation | null {
  const orientation = window.screen?.orientation as LockableOrientation | undefined
  return orientation && typeof orientation.lock === 'function' ? orientation : null
}

/**
 * Portrait interstitial for phones. Orientation can only be locked from
 * fullscreen, and only where the Screen Orientation API allows it (Android
 * Chrome; iOS Safari never does), so the button is best-effort and the prompt
 * to rotate manually is always shown.
 */
export function RotateGate() {
  const [portrait, setPortrait] = useState(
    () => window.matchMedia(PORTRAIT_TOUCH).matches,
  )

  useEffect(() => {
    const query = window.matchMedia(PORTRAIT_TOUCH)
    const onChange = (event: MediaQueryListEvent) => setPortrait(event.matches)
    query.addEventListener('change', onChange)
    return () => query.removeEventListener('change', onChange)
  }, [])

  if (!portrait) return null

  async function enterLandscape() {
    if (!document.fullscreenElement) {
      await document.documentElement.requestFullscreen().catch(() => {})
    }
    await orientationLock()?.lock('landscape').catch(() => {})
  }

  return (
    <div className="rotate-gate" role="dialog" aria-modal="true">
      <div className="rotate-gate-card">
        <div className="rotate-gate-icon" aria-hidden="true">
          ⟳
        </div>
        <h2>Rotate your device</h2>
        <p>The board is built for landscape. Turn your phone sideways to play.</p>
        {orientationLock() ? (
          <button type="button" onClick={() => void enterLandscape()}>
            Go fullscreen landscape
          </button>
        ) : null}
      </div>
    </div>
  )
}
