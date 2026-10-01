---
name: axis-scenario
description: >-
  Author and iterate offline Axis scenarios with axis-scenario (ScenarioCtx,
  scratch/sample, Larry Harris derivations, Scott lobby seats). Use when writing
  or changing scenario scripts, running axis-scenario, or setting up a game for
  browser playtesting via the filesystem store.
---

# Axis scenario editor (`axis-scenario`)

Offline scripted games → `PersistedGame` v3 + lobby player **Scott** (all seats) under `AXIS_GAME_STORE_DIR`. Prefer this over hand-editing store JSON.

## When to use

- User wants a **setup / mid-game position** for playtesting
- Editing `server/src/bin/scenario/scratch.rs` or adding a named scenario
- Running `axis-scenario` and opening `/game/{id}` as Scott

## Fast iteration (token + wall-clock)

Optimize for **edit scratch → run binary → play**. Avoid expensive side paths:

| Do | Don't |
| --- | --- |
| Edit `scratch.rs` only; reuse an existing derivation | Add new `config/components/…` layers for one-off unit counts (rebuild + compose cost) |
| Keep `axis-server` + Vite already running | Restart the server unless Scott’s player blob is new/changed **and** hydrate is stale |
| One `cargo run … --bin axis-scenario -- scratch` after edits | Long explore loops of the whole 1942 JSON before scripting |
| Verify with `curl` `/games/{id}` or `/debug` | Browser-driving unless the user asked for browser testing |
| Skip git commit/push on scratch try-outs unless asked | Bundling unrelated refactors into the scratch loop |

**Known pain (backlog):** lobby hydrate loads Scott once at boot — today a **new** Scott/`PlayerGame` write often needs a server restart. Games themselves lazy-load from the filesystem. Prefer not cycling the server for game-only rewrites when Scott already exists with keys.

## Env + rebuild

Catalog consts (`power::*`, `territory::*`, `unit::*`, …) and embedded `DERIVATION_JSON` come from **compile-time** `AXIS_SCENARIO_DERIVATION` (`server/build.rs`).

```bash
AXIS_SCENARIO_DERIVATION=server/scenario/derivation.json \  # or larry_harris.json, etc.
AXIS_CONFIG_DIR=config \
AXIS_GAME_STORE_DIR=./.game-store \
  cargo run -p axis-server --bin axis-scenario -- scratch
```

- Changing the **derivation file** or components it references → rebuild (build.rs).
- Changing **only** `scratch.rs` / `sample.rs` → normal incremental bin rebuild (cheap once warm).
- Unset derivation → stub catalog; `sample` / catalog-gated scratch bodies won’t compile in.
- `cargo run -p axis-server` (no `--bin`) → HTTP server (`default-run`).

Checked-in derivations:

- `server/scenario/derivation.json` — 1942 base + geometry
- `server/scenario/larry_harris.json` — + Larry Harris (+ optional scratch overlays)

## Where to edit

| Path | Role |
| --- | --- |
| `server/src/bin/scenario/scratch.rs` | **Default agent one-off.** Gate catalog-specific scripts with `#[cfg(axis_scenario_catalog)]`. |
| `server/src/bin/scenario/sample.rs` | Stable minimal example (consts + `force_hit_miss`). |
| `server/src/bin/scenario/ctx.rs` | `ScenarioCtx`: `play`, `pass_full_turn`, `pass_until_power`, `force_hit_miss`. |
| `server/src/bin/scenario/mod.rs` | Registry + CLI entry. |

Use generated consts from the build (`power::GERMANY`, `territory::SEA_ZONE_15`, `unit::BATTLESHIP`, …). Do **not** add runtime name→id lookup or profile expand in the binary.

## Scripting tips

- Prefer **`pass_until_power` / empty phase helpers** over hand-rolling every empty purchase/move when advancing the calendar.
- **`force_hit_miss(&[bool])`**: resume-safe; max length is `HIT_MISS_PATTERN_LEN` (currently **4**). `true`=HIT (face 1), `false`=MISS (face 6). Pad shorter patterns with MISS. Prefer this over `constant` / `force_rolls_cycling` when the game must persist/resume.
- Combat batches roll **attacker then defender** in one batch — order the HIT/MISS pattern accordingly.
- Transport-only seas are **trivial** and auto-sink on combat-move commit; leave a fighting unit if you need a real casualty UI.
- Stop mid-phase when the user will finish in the UI (e.g. defender casualties). Assert `ctx.game.state.phase` before returning.

Wire helpers live under `axis_engine::domain::api::convert::test` (`combat_move`, `resolve_combat`, `select_defender_casualty`, `wire_move_new`, `wire_stack_new`, empties, …). Package enables `axis-engine` feature `test-support`.

## After a successful run

Binary prints `game_id`, `/game/{id}`, store path, and the Scott/restart note.

Play stack (Cloud):

```bash
AXIS_GAME_STORE_DIR=./.game-store AXIS_DEV_AUTH=1 cargo run -p axis-server   # if :3000 free
# client/: npm run dev   # if :5173 free
```

- Open `http://localhost:5173/game/{id}`
- Dev-login as **Scott** (`AXIS_DEV_AUTH=1`)
- Scott holds **all** seats for that game

## Setup changes without new components (prefer)

Adding a one-off `config/components/1942/scratch_….json` layer works but is **slow to iterate** (compose + rebuild). Prefer:

1. Reuse Larry Harris / base setup and reach the position with moves + `force_hit_miss`, or
2. Future `ScenarioCtx` setup APIs (backlog) once available

Only add a component overlay when the starting `unit_setup` truly cannot be reached cheaply with play.

## Verify quickly

```bash
curl -fsS "http://127.0.0.1:3000/games/{id}" | jq '.state.phase, .state.current_power'
# or
curl -fsS "http://127.0.0.1:3000/games/{id}/debug" | jq .
```

Confirm `PersistedGame` `v: 3`, derivation layers, and board stacks in the territories you care about.
