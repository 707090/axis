# Lobby UI design

Canonical interactive prototype for the lobby redesign.

- **Prototype:** [`lobby-ui-prototypes.canvas.tsx`](./lobby-ui-prototypes.canvas.tsx) (open in Cursor as a canvas when possible; otherwise read as the UX source of truth)
- **Layout:** Persistent left navigation. **Your games** is the default home surface.
- **Surfaces:** Your games, Ranked, Custom rooms, Friends, Profile, Room staging (from Custom).
- **Room invites:** Multi-seat invite bundles (friend or link). Opening the invite panel shows checkboxes on open seats so the host can grow the bundle before sending. Accept/cancel is atomic for the whole bundle.

Agents implementing Lobby backlog cards that cite this directory should match the named surface in the prototype.
