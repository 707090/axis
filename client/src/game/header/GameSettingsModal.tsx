import { useEffect } from 'react'
import { UiScaleControl } from '../../UiScaleControl'
import './GameSettingsModal.css'

export type GameSettingsModalProps = {
  open: boolean
  onClose: () => void
}

/** Centered settings dialog (UI scale for now). */
export function GameSettingsModal({ open, onClose }: GameSettingsModalProps) {
  useEffect(() => {
    if (!open) return
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [open, onClose])

  if (!open) return null

  return (
    <div
      className="board-game-settings-scrim"
      role="presentation"
      onClick={onClose}
    >
      <div
        className="board-game-settings"
        role="dialog"
        aria-modal="true"
        aria-label="Settings"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="board-game-settings-head">
          <span className="board-game-settings-title">SETTINGS</span>
          <button
            type="button"
            className="board-game-settings-close"
            aria-label="Close settings"
            onClick={onClose}
          >
            Close
          </button>
        </div>
        <UiScaleControl />
      </div>
    </div>
  )
}
