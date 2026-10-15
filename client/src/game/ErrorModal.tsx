import { useEffect } from 'react'
import './ErrorModal.css'

export type ErrorModalProps = {
  message: string | null
  onClose: () => void
}

/** Centered error dialog for failed play actions (replaces the top error strip). */
export function ErrorModal({ message, onClose }: ErrorModalProps) {
  useEffect(() => {
    if (!message) return
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      onClose()
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [message, onClose])

  if (!message) return null

  return (
    <div className="game-error-scrim" role="presentation" onClick={onClose}>
      <div
        className="game-error-modal"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="game-error-title"
        aria-describedby="game-error-message"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="game-error-head">
          <span className="game-error-title" id="game-error-title">
            ERROR
          </span>
          <button
            type="button"
            className="game-error-close"
            aria-label="Dismiss error"
            onClick={onClose}
          >
            Close
          </button>
        </div>
        <p className="game-error-message" id="game-error-message">
          {message}
        </p>
        <button type="button" className="game-error-dismiss" onClick={onClose}>
          OK
        </button>
      </div>
    </div>
  )
}
