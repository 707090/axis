/**
 * Long-press arm/move must share DOM client space. Run:
 *   npx --yes tsx src/game/board/touchGestures.test.ts
 */
import {
  beginLongPress,
  cancelLongPress,
  clearLongPressFired,
  longPressJustFired,
  touchTapQueuesMove,
  trackLongPressMove,
} from './touchGestures'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

const FIRE_WAIT_MS = 600

async function main() {
  assert(touchTapQueuesMove('touch', true), 'touch + selection queues like RMB')
  assert(touchTapQueuesMove('pen', true), 'pen + selection queues like RMB')
  assert(!touchTapQueuesMove('mouse', true), 'mouse LMB never remaps to queue')
  assert(!touchTapQueuesMove('touch', false), 'touch without a selected stack stays LMB')

  let queued = 0
  beginLongPress(400, 300, () => {
    queued += 1
  })
  trackLongPressMove(404, 305)
  await delay(FIRE_WAIT_MS)
  assert(queued === 1, 'still finger in client space fires after the hold')
  assert(longPressJustFired(), 'fired flag is set so the following tap can be swallowed')
  cancelLongPress()
  clearLongPressFired()

  queued = 0
  beginLongPress(150, 80, () => {
    queued += 1
  })
  // Pixi `event.global` is canvas-local; a typical header offset is tens of px.
  trackLongPressMove(150, 80 + 64)
  await delay(FIRE_WAIT_MS)
  assert(queued === 0, 'client vs canvas-local mismatch must cancel before the timer')
  assert(!longPressJustFired(), 'cancelled press must not look like a completed long-press')
  cancelLongPress()
  clearLongPressFired()

  console.log('touchGestures.test.ts: ok')
}

void main().catch((err) => {
  console.error(err)
  process.exitCode = 1
})
