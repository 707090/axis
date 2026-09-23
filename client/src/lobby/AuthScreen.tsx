import { useEffect, useState, type FormEvent } from 'react'
import {
  ApiError,
  createDevSession,
  getDevAuthStatus,
  loginOptions,
  loginWithPasskey,
  register,
  registerOptions,
} from './api/lobby'
import type { Player } from './api/types'
import { createPasskey, getPasskey } from './webauthn'

type Props = {
  onLoggedIn: (player: Player) => void
}

export function AuthScreen({ onLoggedIn }: Props) {
  const [name, setName] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [devAuth, setDevAuth] = useState(false)

  useEffect(() => {
    let cancelled = false
    void getDevAuthStatus()
      .then((status) => {
        if (!cancelled) setDevAuth(status.enabled)
      })
      .catch(() => {
        if (!cancelled) setDevAuth(false)
      })
    return () => {
      cancelled = true
    }
  }, [])

  async function onRegister(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setError(null)
    try {
      const options = await registerOptions(name)
      const credential = await createPasskey(options)
      onLoggedIn(await register(name, credential))
    } catch (err) {
      setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  async function onLogin() {
    setBusy(true)
    setError(null)
    try {
      const options = await loginOptions()
      const credential = await getPasskey(options)
      onLoggedIn(await loginWithPasskey(credential))
    } catch (err) {
      setError(err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err))
    } finally {
      setBusy(false)
    }
  }

  async function onDevContinue() {
    setBusy(true)
    setError(null)
    try {
      onLoggedIn(await createDevSession(name))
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
        <p className="muted">Create an account with a passkey, or sign in with a passkey you already registered.</p>
      </header>
      {error ? (
        <div className="error" role="alert">
          {error}
        </div>
      ) : null}
      <form className="panel" onSubmit={(event) => void onRegister(event)}>
        <label htmlFor="player-name">Display name</label>
        <input
          id="player-name"
          name="name"
          autoComplete="username webauthn"
          maxLength={32}
          value={name}
          onChange={(event) => setName(event.target.value)}
          disabled={busy}
          autoFocus
        />
        <button type="submit" disabled={busy || name.trim().length === 0}>
          Create passkey
        </button>
        {devAuth ? (
          <button type="button" disabled={busy || name.trim().length === 0} onClick={() => void onDevContinue()}>
            Continue with name (dev)
          </button>
        ) : null}
      </form>
      <section className="panel">
        <button type="button" disabled={busy} onClick={() => void onLogin()}>
          Sign in with passkey
        </button>
      </section>
    </div>
  )
}
