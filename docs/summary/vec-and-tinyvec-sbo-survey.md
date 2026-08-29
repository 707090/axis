# Vec usage and small-buffer optimization (SBO) survey

Scott asked for a survey of `Vec` usage across the Axis game engine and whether small-buffer optimization (SBO)—specifically `TinyVec` for `UnitStacks`—made sense at this stage of the project. The goal was to avoid premature optimization while understanding which containers are bounded vs unbounded, and whether the stack types could benefit from inline storage.

## Recommendation

**Do not introduce SBO now.** `UnitStacks` is SBO-shaped (typically small, often mutated), but this is a turn-based rules engine over HTTP with no measured allocator pressure. A `Vec` of ~8 `UnitStack` entries is cheap relative to `BTreeMap` clones, JSON serialization, and request handling.

**`TinyVec` is the wrong crate for `UnitStacks`** due to `Copy` requirements and recursive carrier-cargo nesting. If SBO is revisited after a measured need (search, bot play, heavy state cloning), prefer **`smallvec`** with `cargo: Box<UnitStacks>` on carriers—not `tinyvec`.

## Vec inventory by role

```mermaid
flowchart LR
  catalogs["Catalogs: territories, powers, units"]
  boardAdj["BoardTopology adjacency lists"]
  stacks["UnitStacks per territory"]
  paths["UnitMove.path"]
  history["Session.history"]
  catalogs --> boardAdj
  stacks --> cargo["CarrierStack.cargo"]
  stacks --> combat["Combat clones / filters"]
  paths --> moves["UnitMovement.moves"]
```

### Keep as `Vec` (large, dense, or unbounded)

| Container | Why |
|---|---|
| Territory/power/unit catalogs | Load-once; length fixed per ruleset |
| `BoardTopology` adjacency (outer) | One slot per territory (~161 for 1942) |
| `GameState.control` | Dense vector, length = territory count |
| `GameState.ipc` | Dense vector, length = power count |
| `Session.history` | Append-only, unbounded |
| `UnitMovement.moves` | One action can list many simultaneous moves |

### Small / bounded (SBO-shaped, not worth changing yet)

| Container | Typical / max | Notes |
|---|---|---|
| `UnitStacks.inner` | Setup 1–6 identities/territory; runtime often teens | Hottest mutator: `merge` / `take` / `consolidate` |
| `CarrierStack.cargo` | Capacity 2 in 1942 | Nested `UnitStacks` |
| `UnitMove.path` | Length ≤ 7 (bomber movement 6) | `TerritoryId` is `Copy` |
| Adjacency inner lists | Degree 1–10, avg ~5 | Built once, read often |
| Combat scratch vecs | Per-hit / per-stack in one battle | Short-lived temps |

AA1942 setup stack **counts** are 1–4 per placement; Vec **length** is distinct stack identities (power × unit × kind × `moved`/`fuel`), plus **one entry per carrier** (carriers never merge). There is no stacking-limit rule in code.

Hottest stack churn: combat filter/clone, retreat, mobilization `pending_purchases.clone()`, end-of-turn `consolidate` over occupied territories. Turn-based, not a frame loop—no performance comments or measurements around these `Vec`s.

## Why TinyVec does not fit `UnitStacks`

### 1. `Copy` bound

`tinyvec::ArrayVec` / `TinyVec` require `T: Copy`. `GenericStack` and `AircraftStack` are `Copy`; **`UnitStack` is not**, because `CarrierStack` embeds `UnitStacks` (a `Vec`):

```rust
pub enum UnitStack<'a> {
    Generic(GenericStack<'a>),
    Carrier(CarrierStack<'a>),  // cargo: UnitStacks<'a>
    Aircraft(AircraftStack<'a>),
}
```

### 2. Recursive inline storage

`UnitStacks` holds `UnitStack`, and `UnitStack::Carrier` holds `UnitStacks`. `Vec` is a pointer so the type is finite. An inline array of `UnitStack` makes the type infinite unless you insert a `Box` (e.g. `cargo: Box<UnitStacks>`). That extra heap allocation on every carrier undercuts SBO gains—and carrier cargo is already capacity 2.

### Crate comparison

| Crate | `Copy` required? | Heap fallback? | Fit for `UnitStacks` |
|---|---|---|---|
| `tinyvec` | Yes (for inline path) | Yes | **No** — `UnitStack` not `Copy` |
| `smallvec` | No | Yes | **Maybe** — needs `Box` on cargo |
| `arrayvec` | No | No (fixed cap) | **Poor** — identity count unbounded (one slot per carrier) |

`TinyVec` *would* be legal on `Copy` slices (`UnitMove.path`, neighbor `TerritoryId` lists). Those are not the hot path and do not justify a dependency on their own.

## If revisited later

Only after a measured need (e.g. cloning `GameState` thousands of times for search):

1. **`UnitStacks`** — `SmallVec<[T; 8]>` (or 16), `cargo: Box<UnitStacks>`, keep `Deref` to `[T]`. `IntoIter` / `from_vec` types change; tests in `domain/stack.rs` are the contract.
2. Optionally **`UnitMove.path`** — `ArrayVec`/`SmallVec` of 8; 1942 movement max is 6.
3. Leave catalogs, `control`, `history`, and adjacency outers as `Vec`.

Until then: no new dependency, no API churn, no `Box` on cargo.

## Code references

- Stack types: [`server/src/domain/stack.rs`](../../server/src/domain/stack.rs)
- Board adjacency: [`server/src/domain/board.rs`](../../server/src/domain/board.rs)
- Combat stack churn: [`server/src/combat.rs`](../../server/src/combat.rs), [`server/src/action/casualties.rs`](../../server/src/action/casualties.rs)
