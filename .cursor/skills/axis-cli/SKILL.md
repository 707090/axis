---
name: axis-cli
description: >-
  Agent-oriented Axis store editor (entity CRUD + scenario tooling via axis-cli).
  Use when listing/getting/putting/deleting games, players, rooms, or sessions;
  writing scenario scripts; running axis-cli scenario; or setting up a game for
  browser playtesting via fs or Tigris store.
---

# Axis CLI (`axis-cli`)

Host-side store editor. Global `--store fs|tigris` (default `fs`). Prefer this over hand-editing store JSON.

## Store backends

| `--store` | Env | Label printed on scenario run |
| --- | --- | --- |
| `fs` (default) | `AXIS_GAME_STORE_DIR` required | filesystem path |
| `tigris` | `BUCKET_NAME`/`AWS_BUCKET_NAME`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` (optional `AWS_ENDPOINT_URL_S3` / `AWS_REGION`) | `tigris:<bucket>` |

CLI `--store` fails hard if that backend’s env is missing (no auto-fallback). Shared opener: `axis_store::open_store` / `open_from_env` (also used by `axis-server`).

**Server auto-detect** (`AXIS_STORE` unset): try construct Tigris → fs → memory; take the first `Ok`. **Pin fs for Cloud playtests:** `AXIS_STORE=fs` + `AXIS_GAME_STORE_DIR=…` on `axis-server` (same dir as `axis-cli --store fs`).

**Delete vs hot cache:** `game delete` (or removing blobs under the store dir) updates durable storage only. A running `axis-server` keeps games in an in-process hot cache and will keep serving deleted ids until bounce. After out-of-band deletes (or a panic left corrupted memory state), **restart `axis-server`** — compile caches stay warm; that is the intended playtest workaround.

## Entity CRUD

```bash
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- <entity> list
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- <entity> get <uuid>
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- <entity> create --file body.json   # default --file -
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- <entity> put <uuid> --file body.json
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- <entity> delete <uuid>
cargo run -p axis-cli -- --store tigris <entity> list
```

Entities: `game` | `player` | `room` | `session`.

| Verb | Behavior |
| --- | --- |
| `list` | One uuid per line |
| `get` / `create` / `put` | Pretty JSON on stdout |
| `create` | New uuid; overwrites `id` in body |
| `put` | Path id must match JSON `id` (missing / null / `""` filled from path) |
| `delete` / `get` | Non-zero exit if missing |
| `game delete` | Drops matching seat entries from players listed on the game's `GameSeatRoster` (falls back to scanning all players when no roster, e.g. scenario-run games), then deletes the roster blob |

## Sign a phase action (no HTTP)

Agents should **not** hand-roll Ed25519. `action sign` loads the game’s `history_len` and the seat `private_key` from a lobby player blob, signs, and prints a `SignedPhaseAction` JSON body on stdout. Pipe that into curl yourself:

```bash
# action.json = unsigned PhaseAction, e.g. {"kind":"ResolveCombat"} or Purchase / Move / …
AXIS_GAME_STORE_DIR=./.game-store \
  cargo run -p axis-cli -- action sign <game-uuid> --seat Germany --file action.json \
| curl -fsS -X POST "http://127.0.0.1:3000/games/<game-uuid>/actions" \
    -H 'content-type: application/json' \
    -d @-
```

- `--seat` — catalog power id (`1`) or `power_name` as stored on the player seat (`Germany`), case-insensitive for names.
- `--file` — PhaseAction JSON path, or `-` for stdin (same as CRUD).
- `history_len` comes from the **store** game blob (server write-through keeps it in sync when using the same store). Stale blob → signature/`history_len` reject from the server.
- The CLI does **not** POST; keep HTTP out of store tooling.

### Game replay (play-trace)

Step-replay a persisted game's `history` + `roll_log`. Progress lines go to stderr; structured `PlayEvent` JSONL goes to stdout (sink installed for the replay only). Requires axis-engine feature `trace` (enabled on `axis-cli`).

```bash
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- game replay <uuid>
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- game replay --file persisted.json
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- game replay <uuid> --until 19
```

Events include `action_start` / `action_end` / `action_error`, battle open/end/chain, `roll_batch` + `hits_stored`, casualty step/apply/reject, attacker/submerge decisions, and `turn_advanced`.

## Scenario editor

Offline scripted games → `PersistedGame` + seat keys on an **existing** lobby player (UUID required on `scenario run`). No Scott auto-upsert.

**Local / Cloud with `AXIS_DEV_AUTH`:** create Scott via CRUD first, then pass the returned `id`:

```bash
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- player create --file - <<'EOF'
{"name":"Scott","rating":1000,"games":[]}
EOF
# capture id from JSON stdout, then:
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- scenario run <your-scenario> <scott-uuid>
```

**Fly / Tigris:** use a real passkey player uuid already in the bucket:

```bash
cargo run -p axis-cli -- --store tigris scenario run <your-scenario> <lobby-player-uuid>
```

## When to use

- Inspecting or editing store blobs (games, players, rooms, sessions) without hand-editing JSON paths
- User wants a **setup / mid-game position** for playtesting
- Copying `cli/scenario/scratch/` into a new named folder and scripting it
- Running `axis-cli scenario run … <player>` and opening `/game/{id}` as that player
- Expanding a derivation or profile to inspect the composed `GameConfig`

## Starting a playtest scenario

Checked-in templates under `cli/scenario/`:

| Folder | Role |
| --- | --- |
| `scratch/` | Empty stub (`build` is a no-op). **Copy this** to start a playtest. |
| `sample/` | Minimal scripted example (`force_hit_miss` + generated consts). Read-only reference. |

Other folders under `cli/scenario/` are **gitignored** (playtest setup only — never commit them, never open a scenario PR).

**Default workflow** — one playtest at a time:

```bash
cp -r cli/scenario/scratch cli/scenario/<name>
# edit cli/scenario/<name>/derivation.json and scenario.rs
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- scenario run <name> <player-uuid>
```

- Prefer a **new copy** over editing tracked `scratch/` so product diffs stay clean (`scratch`’s `build` should remain empty on commits).
- Only create additional named folders when you need **multiple** scenarios side by side.
- Rebuild once after adding a folder (`derivation.json` drives catalog codegen). Changing only `scenario.rs` `build` is a cheap incremental rebuild.

## Layout (one folder per scenario)

```text
cli/scenario/<name>/
  derivation.json   # GameConfigDerivation (component refs and/or inline layers)
  scenario.rs       # get_derivation() + build(ctx)
```

Discovery: any subdirectory of `cli/scenario/` with both files. Folder name = CLI name (valid Rust module ident).

`cli/build.rs` reads `derivation.json` **statically** (no compiling scenario Rust for catalogs) to emit per-scenario `power` / `territory` / … consts. The binary path-includes `scenario.rs` only.

**Resume-safe customizations:** put overlays in `derivation.json` as inline `GameConfigLayer` steps (partial GameConfig). Layer fields are all optional: `name` / `rules` / `setup` / `geometry` / `strings` (`rules` holds the ID-keyed catalogs, `board`, `victory`, and `options`; `setup` holds starting `units` / `structures`). Those layers are stored on the persisted derivation and recomposed on server resume — no need for throwaway files under `config/components/`.

### Profile variants in a derivation

`scenario expand --profile 1942` uses **empty** selections (profile defaults only). To pin a profile slot (e.g. minor/major ICs), look up `config/profiles/1942.json` for the slot’s choice component and add it as a layer, e.g.:

```json
{
  "layers": [
    { "component": "1942/base" },
    { "component": "1942/geometry" },
    { "component": "1942/minor_major_ic" }
  ]
}
```

Do **not** expect `scenario expand --profile` alone to apply non-default slots.

## Fast iteration (token + wall-clock)

Optimize for **edit your copy → run binary → play**. Avoid expensive side paths:

| Do | Don't |
| --- | --- |
| `cp -r cli/scenario/scratch cli/scenario/<name>` then edit that copy | Fill tracked `scratch/`’s `build` for a one-off playtest |
| Tweak `<name>/derivation.json` for overlays | Patch shared `config/components/1942/base.json` for a temporary setup |
| Reach positions with play + `force_hit_miss` (prefer over new layers when reachable) | Long explore loops of the whole 1942 JSON before scripting |
| `ctx.grant_technology(tech)` + sole-tech research chart in derivation | Mutating `state.techs`, or reinventing ResearchBuy / chart RNG |
| Dedicated fs store dir for the playtest (`AXIS_GAME_STORE_DIR=/tmp/…`); same dir for `scenario run` **and** `axis-server` | Writing to `./.game-store` then wondering why the server shows a different game |
| `AXIS_STORE=fs` on `axis-server` in Cloud when you want fs-only | Assuming `AXIS_GAME_STORE_DIR` wins while Tigris env is also set and `AXIS_STORE` is unset |
| Keep `axis-server` + Vite already running | Restart after game-only or player seat rewrites (game lazy-load; dev login scans the store) |
| One `cargo run -p axis-cli -- scenario run <name> <player>` after edits | Browser-driving unless the user asked for browser testing |
| Verify with `curl` `/games/{id}` or `/debug`; no commit of gitignored scenario folders | Opening a PR for playtest scenario files |
| `action sign … --seat … --file … \| curl …/actions -d @-` | Digging `private_key` out of player JSON and hand-rolling Ed25519 |

## Durable setup: play-through (not in-memory mutation)

A persisted game is **derivation → composed `setup` → replay `history`**. There is no durable `ScenarioCtx` setup-mutation API: patching the live board or an in-memory config does **not** survive server load, because the store never saves `GameState` or an overlay—only derivation + history (+ roll log / master).

**Prefer play-through** on the existing derivation so the history itself encodes the position when the position is reachable via legal play.

**Inline derivation layers** (in `derivation.json`) are the resume-safe way to customize start state that play-through cannot cheaply reach (including enabling `options.research` so `grant_technology` can own a tech via history).

## Env + CLI

```bash
AXIS_CONFIG_DIR=config \
AXIS_GAME_STORE_DIR=./.game-store \
  cargo run -p axis-cli -- scenario run <name> <player-uuid>
```

| Command | Behavior |
| --- | --- |
| `action sign <game> --seat <id\|name> --file <phase.json\|->` | Sign PhaseAction → SignedPhaseAction JSON on stdout (curl separately) |
| `scenario list` | Print discovered scenario folder names |
| `scenario run <name\|path> <player-uuid>` | Compose, `build`, persist; attach all seats to that existing player |
| `scenario expand <derivation.json>` | Compose a derivation file → pretty `GameConfig` on stdout |
| `scenario expand --profile <id>` | `expand_profile` (empty selections) then compose → stdout |
| `<entity> list\|get\|create\|put\|delete` | See Entity CRUD above |

- Changing **`derivation.json`** or on-disk components it references → rebuild (catalog codegen).
- Changing **only** `scenario.rs` `build` → normal incremental bin rebuild (cheap once warm).
- `cargo run -p axis-server` → HTTP server (`default-run`).

## Where to edit

| Path | Role |
| --- | --- |
| `cli/scenario/scratch/` | Checked-in empty template — **copy**, don’t fill for playtests. |
| `cli/scenario/sample/` | Checked-in demonstration (`force_hit_miss` + consts). |
| `cli/scenario/<name>/` | Your playtest copy (gitignored). |
| `cli/src/scenario/ctx.rs` | `ScenarioCtx`: `play`, `pass_full_turn`, `pass_until_power`, `force_hit_miss`, `grant_technology`. |
| `cli/src/scenario/mod.rs` | Scenario orchestration (`list` / `run` / `expand`). |

`get_derivation` typically `include_str!("derivation.json")` so runtime matches catalog codegen. In `build`, use generated consts via `use super::{power, territory, unit}`.

## Scripting tips

- Prefer **`pass_until_power` / empty phase helpers** over hand-rolling every empty purchase/move when advancing the calendar. `pass_full_turn` skips Research with `ResearchBuy { dice_count: 0 }` when that phase is active.
- **`force_hit_miss(&[bool])`**: resume-safe; max length is `HIT_MISS_PATTERN_LEN` (currently **12**). `true`=HIT (face 1), `false`=MISS (face 6). Pad shorter patterns with MISS. Prefer this over `constant` / `force_rolls_cycling` when the game must persist/resume.
- Combat batches roll **attacker then defender** in one batch — order the HIT/MISS pattern accordingly.
- Transport-only seas are **trivial** and auto-sink on combat-move commit; leave a fighting unit if you need a real casualty UI.
- Stop mid-phase when the user will finish in the UI (e.g. defender casualties). Assert `ctx.game.state.phase` before returning.

### Granting tech in a playtest (`grant_technology`)

`setup` cannot seed `GameState.techs`. Mutating `ctx.game.state.techs` is **not** durable (resume replays history only). Use Research play-through:

```rust
// derivation.json inline layer — enable research with the target tech alone on a chart:
// "rules": { "options": { "research": { "dice_cost": 5, "success_threshold": 1, "charts": [[11]] } } }
ctx.grant_technology(11)?;
// phase is now Purchase; current power owns tech 11
```

| Requirement | Detail |
| --- | --- |
| Phase | Research `BuyDice` (game starts there when `options.research` is set and capital is held) |
| Recipient | Current power (use `pass_until_power` first if needed) |
| Chart shape | `tech` must be the **sole unowned** entry on some `charts` row — use `charts: [[tech]]` for playtests |
| Dice | Buys one die (charges `dice_cost` IPC), forces a breakthrough via resume-safe `force_hit_miss` |
| Idempotent | No-op if the current power already owns `tech` |
| Multi-chart | Picks the chart whose unowned entries are exactly `[tech]` (SelectChart when needed) |

Do **not** hand-roll `ResearchBuy` + chart pick for a guaranteed tech — call `grant_technology`. Wire helpers: `research_buy`, `research_select_chart` in `convert::test` (for skip / other scripting).

Wire helpers live under `axis_engine::domain::api::convert::test` (`combat_move`, `resolve_combat`, `select_defender_casualty`, `wire_move_new`, `wire_stack_new`, `research_buy`, `research_select_chart`, empties, …). Package enables `axis-engine` feature `test-support`.

## After a successful run

Binary prints `game_id`, `/game/{id}`, store label, and `player_id`.

Play stack (Cloud / local with `AXIS_DEV_AUTH`):

```bash
# Same AXIS_GAME_STORE_DIR as scenario run; pin AXIS_STORE=fs when Cloud injects Tigris env
AXIS_STORE=fs AXIS_GAME_STORE_DIR=./.game-store AXIS_DEV_AUTH=1 cargo run -p axis-server   # if :3000 free
# client/: npm run dev   # if :5173 free
```

- Open `http://localhost:5173/game/{id}`
- Dev-login as the player you attached (e.g. **Scott** after `player create`)
- That player holds **all** seats for that game

## Verify quickly

```bash
curl -fsS "http://127.0.0.1:3000/games/{id}" | jq '.state.phase, .state.current_power'
# or
curl -fsS "http://127.0.0.1:3000/games/{id}/debug" | jq .
```

Confirm `PersistedGame` derivation layers and board stacks in the territories you care about.
