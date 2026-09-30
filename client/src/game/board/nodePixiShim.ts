/**
 * Pixi.js reads `navigator` at import time. Node unit tests that load GameConfig
 * (which now owns presentation Geometry) need a minimal shim first.
 */
if (typeof (globalThis as { navigator?: unknown }).navigator === 'undefined') {
  Object.defineProperty(globalThis, 'navigator', {
    value: { userAgent: 'node-test', product: 'Gecko' },
    configurable: true,
  })
}
