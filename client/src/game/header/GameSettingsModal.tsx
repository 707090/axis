import { useEffect, useState } from 'react'
import { UiScaleControl } from '../../UiScaleControl'
import { ApiError, dumpGameState } from '../api/games'
import type { GameState } from '../api/types'
import './GameSettingsModal.css'

export type GameSettingsModalProps = {
  open: boolean
  onClose: () => void
  state: GameState
  busy: boolean
}

/** Centered settings dialog: UI scale + debug dump. */
export function GameSettingsModal({ open, onClose, state, busy }: GameSettingsModalProps) {
  const [dumping, setDumping] = useState(false)
  const [dumpNotice, setDumpNotice] = useState<string | null>(null)
  const [dumpError, setDumpError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      onClose()
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [open, onClose])

  useEffect(() => {
    if (!open) {
      setDumpNotice(null)
      setDumpError(null)
    }
  }, [open])

  if (!open) return null

  async function onDumpState() {
    setDumping(true)
    setDumpNotice(null)
    setDumpError(null)
    try {
      const result = await dumpGameState(state)
      setDumpNotice(`Saved to ${result.path}`)
    } catch (err) {
      setDumpError(
        err instanceof ApiError
          ? err.message
          : err instanceof Error
            ? err.message
            : String(err),
      )
    } finally {
      setDumping(false)
    }
  }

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
        <div className="board-game-settings-debug">
          <button
            type="button"
            className="board-game-settings-save-state"
            disabled={busy || dumping}
            onClick={() => void onDumpState()}
          >
            Save debug state
          </button>
          {dumpNotice ? <p className="notice">{dumpNotice}</p> : null}
          {dumpError ? (
            <p className="error" role="alert">
              {dumpError}
            </p>
          ) : null}
        </div>
      </div>
    </div>
  )
}
