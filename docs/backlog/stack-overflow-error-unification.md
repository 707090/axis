# Stack overflow error unification

## Problem

Arithmetic overflow on stack operations is handled inconsistently. `UnitStack::total_cost` returns `NextPhaseError::CostOverflow` (a phase/action error), while `UnitStacks` merge/take/sub operations use `StackError` with variants like `UnitCountOverflow`. Purchase validation duplicates overflow concerns in `action/error.rs`.

Mixing `NextPhaseError`, `StackError`, and ad-hoc overflow variants makes it hard to handle failures uniformly and leaks phase-specific errors into domain stack math.

## Why deferred

Stack `Add`/`Sub` and purchase flows were built incrementally; `total_cost` was added for purchase validation before a crate-wide overflow policy was defined. A TODO in `stack.rs` notes the preference for a standard overflow error.

## Suggested approach

1. Introduce a small `OverflowError` (or use `StackError::CountOverflow` consistently) in `domain/stack.rs` or `action/error.rs`.
2. Map overflow at action boundaries to `NextPhaseError` only where a phase transition is involved; keep domain stack ops returning `StackError` or the unified overflow type.
3. Refactor `total_cost`, `UnitStacks::merge`/`take`/`add`, and purchase cost summation to use the same checked-math helper.
4. Audit `checked_mul` / `checked_add` sites from the checked-math inventory; align error types.

## Code references

- TODO: `server/src/domain/stack.rs` — `total_cost`, `StackError`
- Purchase: `server/src/action/purchase.rs`, `server/src/action/error.rs` — `CostOverflow`, `UnitCountOverflow`
- Stack ops: `server/src/domain/stack.rs` — `UnitStacks::merge`, `take`, `TryAdd` patterns

## Related research

No dedicated summary; overflow sites were listed in [Checked and unchecked math ops](de908b5d-8eed-4b73-b27b-e61ca0ab7c2a) chat.
