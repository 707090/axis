import { useState, type FormEvent } from 'react'
import { ApiError, login } from './api/lobby'
import type { Player } from './api/types'

type Props = {
  onLoggedIn: (player: Player) => void
}

export function NameScreen({ onLoggedIn }: Props) {
  const [name, setName] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  async function onSubmit(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setError(null)
    try {
      const player = await login(name)
      onLoggedIn(player)
    } catch (err) {
      setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="lobby">
      <header className="lobby-header">
        <h1>Axis lobby</h1>
        <p className="muted">Type a name. There is no password — whoever types it is that player.</p>
      </header>
      {error ? (
        <div className="error" role="alert">
          {error}
        </div>
      ) : null}
      <form className="panel" onSubmit={(event) => void onSubmit(event)}>
        <label htmlFor="player-name">Name</label>
        <input
          id="player-name"
          name="name"
          autoComplete="username"
          maxLength={32}
          value={name}
          onChange={(event) => setName(event.target.value)}
          disabled={busy}
          autoFocus
        />
        <button type="submit" disabled={busy || name.trim().length === 0}>
          Continue
        </button>
      </form>
    </div>
  )
}
