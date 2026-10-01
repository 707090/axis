---
name: axis-scenario
description: >-
  Author and iterate offline Axis scenarios with axis-scenario (ScenarioCtx,
  scratch/sample, Scott lobby seats). Use when writing or changing scenario
  scripts, running axis-scenario, or setting up a game for browser playtesting
  via the filesystem store.
---

# Axis scenario editor (`axis-scenario`)

Offline scripted games → `PersistedGame` v3 + lobby player **Scott** (all seats) under `AXIS_GAME_STORE_DIR`. Prefer this over hand-editing store JSON.

## When to use

- User wants a **setup / mid-game position** for playtesting
- Editing `server/src/bin/scenario/scratch.rs` or adding a named scenario
- Running `axis-scenario` and opening `/game/{id}` as Scott

## PR hygiene (testing scenarios)

Playtest / one-off scenario work stays **out of the product PR**:

- Develop testing scenario bodies on a **separate branch based on the current PR tip** (not on the PR branch itself).
- Do **not** commit scratch playtest scripts, one-off derivation overlays, or throwaway `config/components/…` layers into the product PR.
- The checked-in `scratch.rs` on the product branch should remain an empty stub (or the stable sample only).

## Fast iteration (token + wall-clock)

Optimize for **edit scratch → run binary → play**. Avoid expensive side paths:

| Do | Don't |
| --- | --- |
| Edit `scratch.rs` only; reuse the checked-in `scratch.json` derivation (or a side-branch copy) | Edit `config/components/1942/base.json` (or other shared product components) for a temporary setup |
| Reach positions with play + `force_hit_miss` (prefer over new layers) | Long explore loops of the whole 1942 JSON before scripting |
| Keep `axis-server` + Vite already running | Restart the server unless Scott’s player blob is new/changed **and** hydrate is stale |
| One `cargo run … --bin axis-scenario -- scratch` after edits | Browser-driving unless the user asked for browser testing |
| Verify with `curl` `/games/{id}` or `/debug`; skip commit/push on scratch try-outs unless asked | Bundling unrelated refactors into the scratch loop |

**Known pain (backlog):** lobby hydrate loads Scott once at boot — today a **new** Scott/`PlayerGame` write often needs a server restart. Games themselves lazy-load from the filesystem. Prefer not cycling the server for game-only rewrites when Scott already exists with keys.

## Durable setup: play-through (not in-memory mutation)

A persisted game is **derivation → composed `unit_setup` → replay `history`**. There is no durable `ScenarioCtx` setup-mutation API: patching the live board or an in-memory config does **not** survive server load, because the store never saves `GameState` or an overlay—only derivation + history (+ roll log / master).

**Prefer play-through** on the existing derivation so the history itself encodes the position:

Example — “2 German BB in the Med” without a setup overlay: standard start already has 1 BB + transport in SZ15. Have every other power pass round 1; Germany purchases + mobilizes one extra BB into SZ15; begin the interesting script in round 2 (now 2 BB + transport). Same idea for other reachable deltas: empty turns, buys, moves, and `force_hit_miss` as needed.

**One-off component layers** (`config/components/1942/scratch_….json` referenced from a side-branch derivation): discouraged for iteration cost (compose + rebuild). They *are* fine when the desired start is **unreachable** (or painfully expensive) via legal play—keep them on the side branch, not the product PR. Never patch shared `base.json` for a temporary setup.

## Env + rebuild

Catalog consts (`power::*`, `territory::*`, `unit::*`, …) and embedded `DERIVATION_JSON` come from **compile-time** `AXIS_SCENARIO_DERIVATION` (`server/build.rs`).

```bash
AXIS_SCENARIO_DERIVATION=server/scenario/scratch.json \
AXIS_CONFIG_DIR=config \
AXIS_GAME_STORE_DIR=./.game-store \
  cargo run -p axis-server --bin axis-scenario -- scratch
```

- Changing the **derivation file** or components it references → rebuild (build.rs).
- Changing **only** `scratch.rs` / `sample.rs` → normal incremental bin rebuild (cheap once warm).
- Unset derivation → stub catalog; `sample` / catalog-gated scratch bodies won’t compile in.
- `cargo run -p axis-server` (no `--bin`) → HTTP server (`default-run`).

Checked-in derivation (only one):

- `server/scenario/scratch.json` — 1942 base + geometry (default for agent/playtest iteration)

Side-branch copies (e.g. + Larry Harris) are fine for local playtests; do not land them on the product PR unless they are lasting product config.

## Where to edit

| Path | Role |
| --- | --- |
| `server/src/bin/scenario/scratch.rs` | **Default agent one-off.** Gate catalog-specific scripts with `#[cfg(axis_scenario_catalog)]`. Keep empty on product PRs. |
| `server/src/bin/scenario/sample.rs` | Stable minimal example (consts + `force_hit_miss`). |
| `server/src/bin/scenario/ctx.rs` | `ScenarioCtx`: `play`, `pass_full_turn`, `pass_until_power`, `force_hit_miss`. |
| `server/src/bin/scenario/mod.rs` | Registry + CLI entry. |

Use generated consts from the build (`power::GERMANY`, `territory::SEA_ZONE_15`, `unit::BATTLESHIP`, …). Do **not** add runtime name→id lookup or profile expand in the binary.

## Scripting tips

- Prefer **`pass_until_power` / empty phase helpers** over hand-rolling every empty purchase/move when advancing the calendar.
- **`force_hit_miss(&[bool])`**: resume-safe; max length is `HIT_MISS_PATTERN_LEN` (currently **12**). `true`=HIT (face 1), `false`=MISS (face 6). Pad shorter patterns with MISS. Prefer this over `constant` / `force_rolls_cycling` when the game must persist/resume.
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

## Verify quickly

```bash
curl -fsS "http://127.0.0.1:3000/games/{id}" | jq '.state.phase, .state.current_power'
# or
curl -fsS "http://127.0.0.1:3000/games/{id}/debug" | jq .
```

Confirm `PersistedGame` `v: 3`, derivation layers, and board stacks in the territories you care about.
