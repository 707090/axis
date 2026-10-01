//! Auto-maintained by `server/build.rs` — lists `derivation.rs` modules for in-process catalog codegen.
//! Do not hand-edit; add a scenario folder and rebuild (may take two cargo invocations).

use axis_engine::domain::api::compose::ComponentLibrary;
use axis_engine::domain::api::openapi_gen::GameConfigDerivation;

pub type GetDerivationFn = fn() -> (GameConfigDerivation, ComponentLibrary);

#[path = "sample/derivation.rs"]
pub mod sample;
#[path = "scratch/derivation.rs"]
pub mod scratch;

pub const SCENARIOS: &[(&str, GetDerivationFn)] = &[("sample", sample::get_derivation), ("scratch", scratch::get_derivation)];
