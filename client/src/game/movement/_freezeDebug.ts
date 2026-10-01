/** Temporary freeze-debug ingest (browser → NDJSON via local collector). Remove after fix. */

type FreezeDebugPayload = {
  hypothesisId: string
  location: string
  message: string
  data?: Record<string, unknown>
  runId?: string
}

/** Flipped to `post-fix` after the hang/load-lands fix for verification runs. */
export const FREEZE_DEBUG_RUN_ID = 'post-fix'

export function freezeDebug(payload: FreezeDebugPayload): void {
  const body = {
    ...payload,
    runId: payload.runId ?? FREEZE_DEBUG_RUN_ID,
    data: payload.data ?? {},
    timestamp: Date.now(),
    sessionId: 'transport-freeze',
  }
  // #region agent log
  fetch('http://127.0.0.1:7242/ingest/4f2e8c1b', {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      'X-Debug-Session-Id': 'transport-freeze',
    },
    body: JSON.stringify(body),
  }).catch(() => {})
  console.log(
    '[FREEZE-DEBUG]',
    payload.hypothesisId,
    payload.location,
    payload.message,
    payload.data ?? {},
  )
  // #endregion
}

/** Aggregate isMovableStack cost inside one syncTokenLayer pass (hypothesis B). */
let tokenSyncMovableCalls = 0
let tokenSyncMovableMs = 0
let tokenSyncActive = false
let tokenSyncLookupHits = 0

export function beginTokenSyncMovableBatch(): void {
  tokenSyncActive = true
  tokenSyncMovableCalls = 0
  tokenSyncMovableMs = 0
  tokenSyncLookupHits = 0
}

export function endTokenSyncMovableBatch(syncMs: number, territoryCount: number): void {
  if (!tokenSyncActive) return
  tokenSyncActive = false
  // #region agent log
  freezeDebug({
    hypothesisId: 'B',
    location: 'pixiTokens.ts:syncTokenLayer',
    message: 'token sync complete',
    data: {
      syncMs: Math.round(syncMs * 100) / 100,
      territoryCount,
      movableCalls: tokenSyncMovableCalls,
      movableMs: Math.round(tokenSyncMovableMs * 100) / 100,
      movableLookups: tokenSyncLookupHits,
    },
  })
  // #endregion
}

export function noteMovableDuringTokenSync(ms: number, isCarrier: boolean): void {
  if (!tokenSyncActive) return
  tokenSyncMovableCalls += 1
  tokenSyncMovableMs += ms
  if (ms >= 8) {
    // #region agent log
    freezeDebug({
      hypothesisId: 'B',
      location: 'moveQueue.ts:isMovableStack',
      message: 'slow movable during token sync',
      data: { ms: Math.round(ms * 100) / 100, isCarrier },
    })
    // #endregion
  }
}

export function noteMovableLookup(_movable: boolean): void {
  if (!tokenSyncActive) return
  tokenSyncLookupHits += 1
}

export function isTokenSyncActive(): boolean {
  return tokenSyncActive
}
