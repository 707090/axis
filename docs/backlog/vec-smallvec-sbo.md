# SmallVec / SBO for UnitStacks

## Problem

`UnitStacks` uses `Vec<UnitStack>` internally. Typical territory occupancy is small (single-digit stack identities; carriers are non-mergeable one-per-entry), so the container is a natural small-buffer optimization (SBO) candidate. A survey concluded SBO is the right **shape** but not worth doing without measured allocator pressure.

`TinyVec` specifically does not fit: `UnitStack` is not `Copy` because `CarrierStack` embeds nested `UnitStacks`. If revisited, `smallvec` with `Box<UnitStacks>` on carrier cargo is the viable path.

## Why deferred

[Vec usage and TinyVec fit](5425617c-6c6d-4e57-9439-ef5f4ab21116) — turn-based HTTP engine, no profiling hotspot. Premature optimization would add dependency and API churn (`IntoIter` types, `from_vec`) for negligible gain today.

## Suggested approach

1. **Trigger to revisit:** cloning `GameState` thousands of times (search, bot, replay fuzz) or profiler shows `Vec` allocation in `merge`/`consolidate` hot paths.
2. Replace `UnitStacks.inner` with `SmallVec<[UnitStack; 8]>` (or 16); use `cargo: Box<UnitStacks>` on `CarrierStack` to break recursive inline size.
3. Keep `Deref` to `[UnitStack]` so most call sites unchanged.
4. Optionally SBO `UnitMove.path` (`ArrayVec`/`SmallVec` of 8) — 1942 movement max is 6.
5. Leave catalogs, `control`, `history`, adjacency outers as `Vec`.

## Code references

- `server/src/domain/stack.rs` — `UnitStacks`, `CarrierStack`
- Hot paths: `server/src/combat.rs`, `server/src/action/casualties.rs`, `server/src/domain/state.rs` — `consolidate`, combat filter/clone
- Research: [`../summary/vec-and-tinyvec-sbo-survey.md`](../summary/vec-and-tinyvec-sbo-survey.md)

## When to revisit

After a measured need — do not add `smallvec` dependency until benchmarks justify it.
