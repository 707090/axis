---
name: cloud-public-link
description: >-
  Expose the Cloud Agent Vite + axis-server stack on a public HTTPS URL
  (Cloudflare quick tunnel) so the user can open it in any browser. Use when
  they ask for a non-localhost or public-facing link.
---

# Cloud Agent public-facing link

Cursor Cloud port forwarding (`environment.json` `ports`, Agents Window plug menu) maps VM ports to **desktop `localhost` only**. Do not give the user `http://localhost:5173` or the VM’s public IP.

**Prefer the scripts** — do not hand-roll the stack ritual:

```bash
./scripts/cloud-playtest/up       # idempotent: fs-pinned server + Vite + tunnel
./scripts/cloud-playtest/status   # one-shot ports / store / tunnel truth
./scripts/cloud-playtest/url      # print https://….trycloudflare.com/
./scripts/cloud-playtest/url <game-uuid>   # …/game/{id}
./scripts/cloud-playtest/down     # stop only PIDs we started; restore vite.config.ts
```

`up` pins `AXIS_STORE=fs`, sets `AXIS_GAME_STORE_DIR` (default `./.game-store`) and `AXIS_DEV_AUTH=1`, runs Vite with a **gitignored overlay** (`client/vite.config.cloud-playtest.mts` merges `allowedHosts: ['.trycloudflare.com']` — tracked `client/vite.config.ts` is never modified), and reuses a healthy tunnel when possible. Runtime state lives under `.dev/cloud-playtest/` (gitignored).

Pattern under the hood: Vite + `axis-server` on the VM, then a **Cloudflare quick tunnel to Vite** so the SPA and `/games` `/lobby` `/debug` `/configs` proxy stay same-origin. The sections below are failure-mode reference if the scripts misbehave — agents should still start with `up` / `status`.

## 1. Stack (reuse if already listening)

Cloud VM — not `./scripts/dev-server`. Prefer `./scripts/cloud-playtest/up`. Manual equivalent:

```bash
# :3000 — persist games, enable lobby name login
AXIS_STORE=fs AXIS_GAME_STORE_DIR=./.game-store AXIS_DEV_AUTH=1 cargo run -p axis-server
```

```bash
# :5173 — overlay config (do not patch tracked vite.config.ts)
./scripts/cloud-playtest/up   # writes client/vite.config.cloud-playtest.mts and starts vite --config …
```

Tunnel to **Vite** (`127.0.0.1:5173`), not `:3000`. Lobby cookies need the browser origin to be the Vite URL; Vite proxies API routes to the server.

cloudflared runs on the same VM and dials localhost. Do not bind `0.0.0.0` hoping the VM public IP is reachable; inbound 5173/3000 is typically firewalled.

**tmux:** try `/exec-daemon/tmux -f /exec-daemon/tmux.portal.conf`. If that binary fails (`GLIBC_2.38` not found on this image), background the processes (`block_until_ms: 0` / `nohup`). Do not block the whole task on tmux. Stop leftover servers by **PID**, never `pkill -f`.

## 2. Vite Host header

Vite 8 rejects unknown `Host` values with **403** (`….trycloudflare.com` not allowed). The scripts fix this via the overlay config above — **do not** edit or commit `client/vite.config.ts`. If you still see 403, Vite is not using the overlay: `./scripts/cloud-playtest/down` then `up`.

## 3. Quick tunnel

```bash
arch=$(uname -m)
case "$arch" in
  x86_64) asset=cloudflared-linux-amd64 ;;
  aarch64|arm64) asset=cloudflared-linux-arm64 ;;
  *) echo "unknown arch $arch"; exit 1 ;;
esac
curl -fsSL -o /tmp/cloudflared \
  "https://github.com/cloudflare/cloudflared/releases/latest/download/$asset"
chmod +x /tmp/cloudflared
/tmp/cloudflared tunnel --url http://127.0.0.1:5173 --no-autoupdate
```

Do not commit `/tmp/cloudflared`. Wait for a log line like:

```
https://<subdomain>.trycloudflare.com
```

Anonymous quick tunnels have no uptime SLA; they die when the Cloud Agent VM stops.

## 4. Verify before sending the link

```bash
curl -sI "https://<subdomain>.trycloudflare.com/"          # 200, text/html
curl -fsS "https://<subdomain>.trycloudflare.com/configs"  # JSON, 1942 profile
```

If you still see the Vite 403 Host message, Vite was not restarted after the local `allowedHosts` patch. If `/configs` fails but `/` works, `axis-server` is down.

Give the user the **https://….trycloudflare.com/** URL (path `/` unless they already have a `/game/{id}`). First load can take a few seconds; tell them to refresh once if the page is blank.

## 5. What to tell the user

- Use lobby **name login**. `AXIS_DEV_AUTH=1` is required. Passkeys / WebAuthn are origin-bound (`localhost` or the Fly host) and **will fail** on `trycloudflare.com`. Do not retarget `AXIS_WEBAUTHN_RP_ORIGIN` unless they explicitly want passkeys on this hostname.
- The URL is public while the VM is up; do not spread it. It goes away when the agent stops.
- HMR / Vite websocket often fails through the tunnel. A full page load is enough for playtesting.

## Do not

- Send `localhost`, `127.0.0.1`, or `http://<vm-public-ip>:5173`
- Tunnel `:3000` instead of Vite (breaks same-origin cookies and the SPA)
- Use `npx trycloudflare` (not a reliable package); use the `cloudflared` binary above
- Edit or commit `client/vite.config.ts` for tunnel Host allowlisting — use the cloud-playtest overlay instead
- Leave a second Vite on 5173; reuse the existing listener after a config restart
