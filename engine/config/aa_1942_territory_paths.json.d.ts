declare const baked: {
  version: number
  generatedBy: string
  /** Normalized board width (height is always 100; aspect from dots bbox). */
  width: number
  height: number
  /** Source-space → board-space: `(x - offsetX) * scale`, `(y - offsetY) * scale`. */
  normalize: {
    offsetX: number
    offsetY: number
    scale: number
  }
  paths: { id: number; d: string }[]
}

export default baked
