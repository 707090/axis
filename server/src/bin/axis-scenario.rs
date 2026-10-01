//! Offline scenario CLI. Catalog consts come from `server/build.rs` via `OUT_DIR/scenario_catalog.rs`.

include!(concat!(env!("OUT_DIR"), "/scenario_catalog.rs"));

fn main() {
    let name = std::env::args().nth(1);

    if STUB {
        eprintln!(
            "axis-scenario: scenario catalog is a stub. Set AXIS_SCENARIO_DERIVATION to a GameConfigDerivation JSON path (and optionally AXIS_CONFIG_DIR) and rebuild, e.g.:\n  AXIS_SCENARIO_DERIVATION=server/scenario/derivation.json AXIS_CONFIG_DIR=config cargo run -p axis-server --bin axis-scenario -- scratch"
        );
        std::process::exit(1);
    }

    let scenario = name.as_deref().unwrap_or("(none)");
    println!("axis-scenario: `{scenario}`");
    println!(
        "catalog: powers={} territories={} units={} structures={} alliances={}",
        power::COUNT,
        territory::COUNT,
        unit::COUNT,
        structure::COUNT,
        alliance::COUNT
    );
    println!("derivation_json_bytes={}", DERIVATION_JSON.len());
}
