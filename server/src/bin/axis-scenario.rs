//! Offline scenario CLI: script a game, persist it, and attach seat keys to lobby player Scott.
//!
//! Catalog consts come from `server/build.rs` via `OUT_DIR/scenario_catalog.rs` (requires
//! `AXIS_SCENARIO_DERIVATION` at compile time).

mod scenario;

#[tokio::main]
async fn main() {
    let name = std::env::args().nth(1).unwrap_or_else(|| "scratch".to_string());
    if let Err(err) = scenario::run(&name).await {
        eprintln!("axis-scenario `{name}` failed: {err}");
        std::process::exit(1);
    }
}
