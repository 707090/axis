# Finish DTO folder removal

## Problem

The OpenAPI convergence effort moved wire types to `openapi_gen` and domain logic to `server/src/domain/`, but `server/src/dto/` remains as a thin layer: `catalog.rs` test helpers and re-exports of generated types (`power`, `territory`, `unit` modules). The original goal from [OpenAPI GameState conversion](e4e26d00-2d7e-483a-aeb6-2bc5684f816a) was to delete engine wire DTOs entirely and keep OpenAPI as the single wire shape.

Residual `dto/` increases indirection (`crate::power` vs `openapi_gen`) and obscures whether a type is generated or hand-written.

## Why deferred

Convergence proceeded one vertical slice at a time (PhaseAction, GameState, stacks, moves, ruleset file). Catalog `*Def` projections and `api_convert` free functions replaced most `*Ids` structs. Helpers like `Unit::new` and `ability_cargo` in `dto/catalog.rs` were kept for tests and config authoring.

## Suggested approach

1. Move `dto/catalog.rs` helpers to `domain/catalog.rs` or a `test_support` / `catalog::fixtures` module (clearly test-only where appropriate).
2. Replace `dto/mod.rs` re-exports with direct `openapi_gen` imports at call sites, or a single `crate::wire` module if a stable alias is still useful.
3. Grep for `crate::unit::`, `crate::power::`, `crate::territory::` re-export paths; update to `openapi_gen` or `domain` as appropriate.
4. Delete `server/src/dto/` when empty; update `lib.rs` exports.
5. Keep catalog newtypes (`TerritoryId`, etc.) in `domain/catalog.rs` — they are not wire DTOs.

## Code references

- Remaining DTO: `server/src/dto/mod.rs`, `server/src/dto/catalog.rs`
- Conversion boundary: `server/src/api_convert.rs`
- Domain catalog: `server/src/domain/catalog.rs` — `*Def`, `Catalogs`
- Generated types: build output `openapi_gen` (from `openapi/openapi.yaml`)
- Parity tests: `server/tests/openapi_parity.rs`

## Related work

OpenAPI convergence chats: [OpenAPI type migration](9fb7bbfa-b6ef-42cf-842f-abe23fa8d45d), [DTO UnitStacksIds removal](131eedec-d520-45a8-9571-d6fe10712285)
