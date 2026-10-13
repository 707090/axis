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

Fail hard if required env is missing — no memory fallback. Same S3/bucket env as the Fly app for `tigris`.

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
AXIS_GAME_STORE_DIR=./.game-store cargo run -p axis-cli -- scenario run scratch <scott-uuid>
```

**Fly / Tigris:** use a real passkey player uuid already in the bucket:

```bash
cargo run -p axis-cli -- --store tigris scenario run scratch <lobby-player-uuid>
```

## When to use

- Inspecting or editing store blobs (games, players, rooms, sessions) without hand-editing JSON paths
- User wants a **setup / mid-game position** for playtesting
- Editing `cli/scenario/scratch/` or adding a named scenario folder
- Running `axis-cli scenario run … <player>` and opening `/game/{id}` as that player
- Expanding a derivation or profile to inspect the composed `GameConfig`

## PR hygiene (testing scenarios)

Playtest / one-off scenario work stays **out of the product PR**:

- Develop testing scenario bodies on a **separate branch based on the current PR tip** (not on the PR branch itself).
- Do **not** commit scratch playtest scripts, one-off derivation overlays, or throwaway `config/components/…` layers into the product PR.
- The checked-in `scratch/scenario.rs` `build` body on the product branch should remain an empty stub (or the stable sample only).

## Layout (one folder per scenario)

```text
cli/scenario/<name>/
  derivation.json   # GameConfigDerivation (component refs and/or inline layers)
  scenario.rs       # get_derivation() + build(ctx)
```

Discovery: any subdirectory of `cli/scenario/` with both files. Folder name = CLI name.

`cli/build.rs` reads `derivation.json` **statically** (no compiling scenario Rust for catalogs) to emit per-scenario `power` / `territory` / … consts. The binary path-includes `scenario.rs` only.

**Resume-safe customizations:** put overlays in `derivation.json` as inline `GameConfigLayer` steps (partial GameConfig). Those layers are stored on the persisted derivation and recomposed on server resume — no need for throwaway files under `config/components/`.

## Fast iteration (token + wall-clock)

Optimize for **edit scratch → run binary → play**. Avoid expensive side paths:

| Do | Don't |
| --- | --- |
| Edit `scratch/scenario.rs` `build`; tweak `derivation.json` for overlays | Patch shared `config/components/1942/base.json` for a temporary setup |
| Reach positions with play + `force_hit_miss` (prefer over new layers when reachable) | Long explore loops of the whole 1942 JSON before scripting |
| Keep `axis-server` + Vite already running | Restart after game-only or player seat rewrites (games lazy-load; dev login scans the store) |
| One `cargo run -p axis-cli -- scenario run scratch <player>` after edits | Browser-driving unless the user asked for browser testing |
| Verify with `curl` `/games/{id}` or `/debug`; skip commit/push on scratch try-outs unless asked | Bundling unrelated refactors into the scratch loop |

## Durable setup: play-through (not in-memory mutation)

A persisted game is **derivation → composed `unit_setup` → replay `history`**. There is no durable `ScenarioCtx` setup-mutation API: patching the live board or an in-memory config does **not** survive server load, because the store never saves `GameState` or an overlay—only derivation + history (+ roll log / master).

**Prefer play-through** on the existing derivation so the history itself encodes the position when the position is reachable via legal play.

**Inline derivation layers** (in `derivation.json`) are the resume-safe way to customize start state that play-through cannot cheaply reach.

## Env + CLI

```bash
AXIS_CONFIG_DIR=config \
AXIS_GAME_STORE_DIR=./.game-store \
  cargo run -p axis-cli -- scenario run scratch <player-uuid>
```

| Command | Behavior |
| --- | --- |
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
| `cli/scenario/scratch/derivation.json` | Scratch recipe (1942 base + geometry by default; add inline layers as needed). |
| `cli/scenario/scratch/scenario.rs` | **Default agent one-off** — `get_derivation` + `build`. Keep `build` empty on product PRs. |
| `cli/scenario/sample/` | Stable minimal example (`force_hit_miss` + consts). |
| `cli/src/scenario/ctx.rs` | `ScenarioCtx`: `play`, `pass_full_turn`, `pass_until_power`, `force_hit_miss`. |
| `cli/src/scenario/mod.rs` | Scenario orchestration (`list` / `run` / `expand`). |

`get_derivation` typically `include_str!("derivation.json")` so runtime matches catalog codegen. In `build`, use generated consts via `use super::{power, territory, unit}`.

## Scripting tips

- Prefer **`pass_until_power` / empty phase helpers** over hand-rolling every empty purchase/move when advancing the calendar.
- **`force_hit_miss(&[bool])`**: resume-safe; max length is `HIT_MISS_PATTERN_LEN` (currently **12**). `true`=HIT (face 1), `false`=MISS (face 6). Pad shorter patterns with MISS. Prefer this over `constant` / `force_rolls_cycling` when the game must persist/resume.
- Combat batches roll **attacker then defender** in one batch — order the HIT/MISS pattern accordingly.
- Transport-only seas are **trivial** and auto-sink on combat-move commit; leave a fighting unit if you need a real casualty UI.
- Stop mid-phase when the user will finish in the UI (e.g. defender casualties). Assert `ctx.game.state.phase` before returning.

Wire helpers live under `axis_engine::domain::api::convert::test` (`combat_move`, `resolve_combat`, `select_defender_casualty`, `wire_move_new`, `wire_stack_new`, empties, …). Package enables `axis-engine` feature `test-support`.

## After a successful run

Binary prints `game_id`, `/game/{id}`, store label, and `player_id`.

Play stack (Cloud / local with `AXIS_DEV_AUTH`):

```bash
AXIS_GAME_STORE_DIR=./.game-store AXIS_DEV_AUTH=1 cargo run -p axis-server   # if :3000 free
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
