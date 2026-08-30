//! Shared helpers for unit and integration tests.
//!
//! Compiled when running unit tests (`--cfg test`) or with the `test-support` feature
//! (required for integration tests under `tests/`).

pub mod combat;
pub mod ids;
pub mod rulesets;
pub mod structures;
pub mod units;
pub mod wire;

pub use combat::*;
pub use ids::*;
pub use rulesets::*;
pub use structures::industrial_complex;
pub use units::*;
pub use wire::*;
