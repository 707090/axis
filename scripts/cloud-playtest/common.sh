# Shared helpers for scripts/cloud-playtest/{up,status,url,down}.
# Sourced only — not executable on its own.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

STATE_DIR="$ROOT/.dev/cloud-playtest"
SERVER_PID_FILE="$STATE_DIR/server.pid"
VITE_PID_FILE="$STATE_DIR/vite.pid"
TUNNEL_PID_FILE="$STATE_DIR/tunnel.pid"
TUNNEL_LOG="$STATE_DIR/tunnel.log"
URL_FILE="$STATE_DIR/url"
# Must live under client/ so Vite can resolve `vite` / `@vitejs/*` from node_modules.
VITE_CLOUD_CONFIG="$ROOT/client/vite.config.cloud-playtest.mts"
CLOUDFLARED_BIN="${CLOUDFLARED_BIN:-/tmp/cloudflared}"

SERVER_PORT="${AXIS_PORT:-${PORT:-3000}}"
VITE_PORT="${VITE_PORT:-5173}"

# Playtest defaults (callers may override before sourcing if needed).
export AXIS_STORE="${AXIS_STORE:-fs}"
export AXIS_GAME_STORE_DIR="${AXIS_GAME_STORE_DIR:-$ROOT/.game-store}"
export AXIS_DEV_AUTH="${AXIS_DEV_AUTH:-1}"

mkdir -p "$STATE_DIR"

pid_alive() {
  local pid="${1:-}"
  [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null
}

read_pid_file() {
  local file="$1"
  if [[ -f "$file" ]]; then
    tr -d '[:space:]' <"$file" || true
  fi
}

# LISTEN check via ss, lsof, or /proc/net/tcp{,6} (Cloud images often lack ss/lsof).
port_in_use() {
  local port="$1"
  if command -v ss >/dev/null 2>&1; then
    ss -ltn "sport = :$port" 2>/dev/null | grep -q ":$port"
    return $?
  fi
  if command -v lsof >/dev/null 2>&1; then
    lsof -iTCP:"$port" -sTCP:LISTEN >/dev/null 2>&1
    return $?
  fi
  python3 - "$port" <<'PY'
import pathlib, sys
port = int(sys.argv[1])
hex_port = f"{port:04X}"
for name in ("tcp", "tcp6"):
    path = pathlib.Path(f"/proc/net/{name}")
    if not path.exists():
        continue
    for line in path.read_text().splitlines()[1:]:
        parts = line.split()
        if len(parts) < 4:
            continue
        local, st = parts[1], parts[3]
        if st == "0A" and local.split(":")[-1].upper() == hex_port:
            sys.exit(0)
sys.exit(1)
PY
}

# Best-effort: first LISTEN pid on port (may be empty).
listen_pid_on_port() {
  local port="$1"
  if command -v ss >/dev/null 2>&1; then
    ss -ltnp "sport = :$port" 2>/dev/null | sed -n 's/.*pid=\([0-9]*\).*/\1/p' | head -n1
    return 0
  fi
  if command -v lsof >/dev/null 2>&1; then
    lsof -t -iTCP:"$port" -sTCP:LISTEN 2>/dev/null | head -n1
    return 0
  fi
  python3 - "$port" <<'PY'
import pathlib, os, sys
port = int(sys.argv[1])
hex_port = f"{port:04X}"
inodes = set()
for name in ("tcp", "tcp6"):
    path = pathlib.Path(f"/proc/net/{name}")
    if not path.exists():
        continue
    for line in path.read_text().splitlines()[1:]:
        parts = line.split()
        if len(parts) < 10:
            continue
        local, st, inode = parts[1], parts[3], parts[9]
        if st == "0A" and local.split(":")[-1].upper() == hex_port:
            inodes.add(inode)
if not inodes:
    sys.exit(0)
for pid_dir in pathlib.Path("/proc").iterdir():
    if not pid_dir.name.isdigit():
        continue
    fd_dir = pid_dir / "fd"
    try:
        for fd in fd_dir.iterdir():
            try:
                target = os.readlink(fd)
            except OSError:
                continue
            if target.startswith("socket:[") and target[8:-1] in inodes:
                print(pid_dir.name)
                sys.exit(0)
    except OSError:
        continue
PY
}

http_ok() {
  local url="$1"
  curl -fsS -o /dev/null -w '' --max-time 5 "$url" 2>/dev/null
}

server_healthy() {
  http_ok "http://127.0.0.1:${SERVER_PORT}/configs"
}

vite_healthy() {
  curl -sI --max-time 5 "http://127.0.0.1:${VITE_PORT}/" 2>/dev/null | head -n1 | grep -qE 'HTTP/[0-9.]+ (200|304)'
}

tunnel_url_from_file() {
  if [[ -f "$URL_FILE" ]]; then
    tr -d '[:space:]' <"$URL_FILE" || true
  fi
}

# Quick tunnels: hostname may be AAAA-only; curl -4 then fails. Use Python urllib
# (happy-eyeballs / whatever the stdlib resolves) and retry for DNS lag.
tunnel_verify() {
  local url="$1"
  [[ -n "$url" ]] || return 1
  python3 - "$url" <<'PY'
import sys, time, urllib.error, urllib.request

base = sys.argv[1].rstrip("/")
deadline = time.time() + 90
last_err = None
while time.time() < deadline:
    try:
        with urllib.request.urlopen(base + "/", timeout=15) as resp:
            if resp.status >= 400:
                last_err = f"GET / -> {resp.status}"
                time.sleep(1)
                continue
        with urllib.request.urlopen(base + "/configs", timeout=15) as resp:
            body = resp.read(64)
            if resp.status < 400 and body:
                sys.exit(0)
            last_err = f"GET /configs -> {resp.status} body={body[:40]!r}"
    except urllib.error.HTTPError as err:
        last_err = f"HTTP Error {err.code}: {err.reason}"
        # Vite Host allowlist miss — overlay config not in effect; don't burn 90s.
        if err.code == 403:
            print(last_err + " (Vite blocked Host — restart via cloud-playtest/up)", file=sys.stderr)
            sys.exit(1)
    except Exception as err:
        last_err = str(err)
    time.sleep(1)
print(last_err or "tunnel verify timed out", file=sys.stderr)
sys.exit(1)
PY
}

stop_pid_file() {
  local file="$1"
  local label="$2"
  local pid
  pid="$(read_pid_file "$file")"
  if ! pid_alive "$pid"; then
    rm -f "$file"
    return 0
  fi
  echo "[cloud-playtest] stopping $label (pid $pid)"
  # Kill the process group when the child was started in its own session.
  kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
  local i
  for i in $(seq 1 30); do
    pid_alive "$pid" || break
    sleep 0.1
  done
  if pid_alive "$pid"; then
    kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -f "$file"
}

proc_env_has() {
  local pid="$1"
  local needle="$2"
  local environ="/proc/${pid}/environ"
  [[ -r "$environ" ]] || return 1
  tr '\0' '\n' <"$environ" 2>/dev/null | grep -qxF "$needle"
}

server_store_hint() {
  local pid
  pid="$(read_pid_file "$SERVER_PID_FILE")"
  if ! pid_alive "$pid"; then
    pid="$(listen_pid_on_port "$SERVER_PORT")"
  fi
  if [[ -z "${pid:-}" ]] || ! pid_alive "$pid"; then
    echo "unknown (no listener)"
    return 0
  fi
  if proc_env_has "$pid" "AXIS_STORE=fs"; then
    local dir
    dir="$(tr '\0' '\n' </proc/${pid}/environ 2>/dev/null | sed -n 's/^AXIS_GAME_STORE_DIR=//p' | head -n1)"
    echo "fs (${dir:-unset AXIS_GAME_STORE_DIR}) pid=$pid"
    return 0
  fi
  if proc_env_has "$pid" "AXIS_STORE=tigris"; then
    echo "tigris (pinned) pid=$pid"
    return 0
  fi
  if proc_env_has "$pid" "AXIS_STORE=memory"; then
    echo "memory (pinned) pid=$pid"
    return 0
  fi
  # Unpinned — may have auto-picked Tigris on Cloud.
  if tr '\0' '\n' </proc/${pid}/environ 2>/dev/null | grep -qE '^(BUCKET_NAME|AWS_BUCKET_NAME|AWS_ACCESS_KEY_ID)='; then
    echo "unpinned + AWS/bucket env present (likely Tigris) pid=$pid — prefer AXIS_STORE=fs"
    return 0
  fi
  echo "unpinned (auto-try) pid=$pid"
}

# Overlay next to client/vite.config.ts (gitignored) — never edits the tracked file.
ensure_vite_cloud_config() {
  cat >"$VITE_CLOUD_CONFIG" <<'EOF'
import { defineConfig, mergeConfig } from 'vite'
import base from './vite.config'

export default mergeConfig(
  base,
  defineConfig({
    server: {
      host: '127.0.0.1',
      port: 5173,
      allowedHosts: ['.trycloudflare.com'],
    },
  }),
)
EOF
}

vite_uses_cloud_config() {
  local pid
  pid="$(read_pid_file "$VITE_PID_FILE")"
  pid_alive "$pid" || return 1
  tr '\0' ' ' <"/proc/${pid}/cmdline" 2>/dev/null | grep -q "vite.config.cloud-playtest"
}

ensure_cloudflared() {
  if [[ -x "$CLOUDFLARED_BIN" ]]; then
    return 0
  fi
  local arch asset
  arch="$(uname -m)"
  case "$arch" in
    x86_64) asset=cloudflared-linux-amd64 ;;
    aarch64|arm64) asset=cloudflared-linux-arm64 ;;
    *)
      echo "[cloud-playtest] unknown arch $arch" >&2
      return 1
      ;;
  esac
  echo "[cloud-playtest] downloading cloudflared ($asset)"
  curl -fsSL -o "$CLOUDFLARED_BIN" \
    "https://github.com/cloudflare/cloudflared/releases/latest/download/$asset"
  chmod +x "$CLOUDFLARED_BIN"
}

scrape_tunnel_url() {
  local log="$1"
  local i url
  for i in $(seq 1 60); do
    if [[ -f "$log" ]]; then
      url="$(grep -oE 'https://[a-zA-Z0-9-]+\.trycloudflare\.com' "$log" 2>/dev/null | head -n1 || true)"
      if [[ -n "$url" ]]; then
        printf '%s' "$url"
        return 0
      fi
    fi
    sleep 0.5
  done
  return 1
}

print_status_block() {
  local server_pid vite_pid tunnel_pid url
  server_pid="$(read_pid_file "$SERVER_PID_FILE")"
  vite_pid="$(read_pid_file "$VITE_PID_FILE")"
  tunnel_pid="$(read_pid_file "$TUNNEL_PID_FILE")"
  url="$(tunnel_url_from_file)"

  echo "=== cloud-playtest status ==="
  echo "AXIS_STORE=$AXIS_STORE"
  echo "AXIS_GAME_STORE_DIR=$AXIS_GAME_STORE_DIR"
  echo "AXIS_DEV_AUTH=$AXIS_DEV_AUTH"
  echo "server_port=$SERVER_PORT listening=$(port_in_use "$SERVER_PORT" && echo yes || echo no) healthy=$(server_healthy && echo yes || echo no)"
  echo "server_pid_file=${server_pid:-none} alive=$(pid_alive "${server_pid:-}" && echo yes || echo no)"
  echo "server_store=$(server_store_hint)"
  echo "vite_port=$VITE_PORT listening=$(port_in_use "$VITE_PORT" && echo yes || echo no) healthy=$(vite_healthy && echo yes || echo no)"
  echo "vite_pid_file=${vite_pid:-none} alive=$(pid_alive "${vite_pid:-}" && echo yes || echo no)"
  echo "vite_cloud_config=$([[ -f $VITE_CLOUD_CONFIG ]] && echo yes || echo no) vite_using_overlay=$(vite_uses_cloud_config && echo yes || echo no)"
  echo "tunnel_pid_file=${tunnel_pid:-none} alive=$(pid_alive "${tunnel_pid:-}" && echo yes || echo no)"
  echo "tunnel_url=${url:-none}"
  if [[ -n "$url" ]]; then
    if tunnel_verify "$url"; then
      echo "tunnel_verify=ok"
    else
      echo "tunnel_verify=fail"
    fi
  else
    echo "tunnel_verify=n/a"
  fi
  echo "============================="
}
