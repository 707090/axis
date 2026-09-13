/**
 * Touch long-press state shared by the Pixi board layers and the Board viewport.
 *
 * Long-press is the touch equivalent of right-click: territories queue a move to
 * the pressed destination, chips queue a move onto their own territory. Pixi
 * layers arm the press on `pointerdown`; the viewport feeds pointer movement and
 * release, since it already tracks the pan/pinch gesture.
 */
const LONG_PRESS_MS = 450
const LONG_PRESS_MOVE_TOLERANCE_PX = 12

let timer: number | undefined
let origin: { x: number; y: number } | null = null
let fired = false

export function beginLongPress(x: number, y: number, onFire: () => void): void {
  cancelLongPress()
  fired = false
  origin = { x, y }
  timer = window.setTimeout(() => {
    timer = undefined
    origin = null
    fired = true
    onFire()
  }, LONG_PRESS_MS)
}

/** Cancels the pending press once the finger travels far enough to be a pan. */
export function trackLongPressMove(x: number, y: number): void {
  if (!origin) return
  if (Math.hypot(x - origin.x, y - origin.y) < LONG_PRESS_MOVE_TOLERANCE_PX) return
  cancelLongPress()
}

export function cancelLongPress(): void {
  if (timer !== undefined) {
    window.clearTimeout(timer)
    timer = undefined
  }
  origin = null
}

/** True between a long-press firing and the tap it would otherwise produce. */
export function longPressJustFired(): boolean {
  return fired
}

export function clearLongPressFired(): void {
  fired = false
}
