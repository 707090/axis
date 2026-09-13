import { appPath, lobbyUrl } from '../routes'
import './LobbyApp.css'

/** Game-client home: hotseat create/share is gone; this page points at the lobby SPA. */
export function LobbyApp() {
  return (
    <div className="lobby">
      <header className="lobby-header">
        <h1>Axis</h1>
        <p className="muted">
          This is the game client. Create and join games from the lobby.
        </p>
        <p>
          <a href={lobbyUrl()}>Open lobby</a>
          {' · '}
          <a href={appPath('/editor')}>Board editor</a>
        </p>
      </header>
    </div>
  )
}
