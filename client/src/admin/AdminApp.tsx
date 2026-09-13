import { BoardEditor } from '../editor/BoardEditor'
import './AdminApp.css'

/** Admin surface: board editor only. Game create/share lives in the lobby. */
export function AdminApp() {
  return (
    <div className="admin-shell">
      <header className="admin-shell-header">
        <h1>Board editor</h1>
        <a href="/">Back to lobby</a>
      </header>
      <div className="admin-shell-stage">
        <BoardEditor />
      </div>
    </div>
  )
}
