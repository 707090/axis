import { useSyncExternalStore } from 'react'
import { readUiScale, subscribeUiScale, UI_SCALE_MAX, UI_SCALE_MIN, writeUiScale } from './uiScale'

export function UiScaleControl() {
  const scale = useSyncExternalStore(subscribeUiScale, readUiScale, () => 1)
  const percent = Math.round(scale * 100)
  return (
    <label className="ui-scale">
      UI
      <input
        type="range"
        min={UI_SCALE_MIN}
        max={UI_SCALE_MAX}
        step={0.05}
        value={scale}
        aria-valuetext={`${percent}%`}
        onChange={(event) => writeUiScale(Number(event.target.value))}
      />
      <span className="ui-scale-value">{percent}%</span>
    </label>
  )
}
