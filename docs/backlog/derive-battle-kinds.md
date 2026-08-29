# Derive amphibious and strategic bombing battle kinds

## Problem

`pending_battles()` derives contested territories from live stacks but assigns every battle `BattleKind::Regular`. The phase system already defines `Amphibious` and `StrategicBombing` with ordering rules (`AmphibiousMustResolveFirst` in `action/phase.rs`), yet nothing populates those kinds from actual combat moves.

Without correct kinds, amphibious assault priority and future SBR-specific resolution cannot run. Tests manually construct `PendingBattle` with non-Regular kinds.

## Why deferred

[Combat resolve subphases](combat_resolve_subphases_ca0f017c.plan.md) listed “derive Amphibious / StrategicBombing from unload and SBR moves” as the next slice after basic combat selection. Combat move validation and stack-based moves were prioritized first.

## Suggested approach

1. **Amphibious** — when combat move places land units onto an enemy-controlled land territory from a sea zone (unload from transport or amphibious-capable path), tag that territory’s pending battle as `Amphibious`. Requires [`transport-load-unload.md`](transport-load-unload.md) or heuristics on move paths (sea → land hop).
2. **Strategic bombing** — when combat move sends bombers (or units with `StrategicBomber` ability) to an enemy industrial complex / facility without accompanying land assault, tag `StrategicBombing`. Depends on structures catalog for targets; interim: territory trait or placeholder flag.
3. Update `GameState::pending_battles()` to emit the correct kind per territory.
4. Keep `check_battle_order` behavior; add integration tests that combat moves produce the expected pending battle kinds.

## Code references

- Derivation site: `server/src/domain/state.rs` — `pending_battles`, `is_contested`
- Kinds and ordering: `server/src/action/phase.rs` — `BattleKind`, `check_battle_order`
- Combat move apply: `server/src/action/movement.rs` — `apply_combat_move`
- Wire enum: `openapi/schemas/domain/BattleKind.yaml`

## Related backlog

- [`transport-load-unload.md`](transport-load-unload.md)
- [`strategic-bombing-resolution.md`](strategic-bombing-resolution.md)
- Structures catalog (in progress) — bombing targets on facilities
