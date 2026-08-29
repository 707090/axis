use std::path::PathBuf;

use axis::domain::Session;
use axis::domain::api::convert::unit_stacks_single;
use axis::domain::catalog::TerritoryId;
use axis::domain::loaded::LoadedRuleset;
use axis::test_support::{empty_combat_move, empty_noncombat_move, mobilization, purchase_stack};
use std::collections::BTreeMap;

fn main() {
    let config_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config/aa_1942.json");
    let loaded = LoadedRuleset::from_json_path(&config_path).unwrap_or_else(|err| {
        panic!("failed to load {}: {err}", config_path.display());
    });
    let catalogs = &loaded.catalogs;
    let ruleset = &loaded.ruleset;

    println!(
        "Loaded ruleset `{}` with {} territories, {} powers, {} unit types",
        ruleset.name,
        catalogs.territories.len(),
        catalogs.powers.len(),
        catalogs.units.len()
    );
    println!(
        "Powers: {}",
        catalogs
            .powers
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );

    let mut session = Session::new(catalogs, ruleset);
    println!(
        "Start: power {} phase={:?} IPC={}",
        session.state.current_power().name,
        session.state.phase,
        session.state.ipc_of(session.state.current_power())
    );

    // Demo turn uses unit/territory ids from the loaded catalog (Infantry=0, Russia capital).
    const INFANTRY: u16 = 0;
    let russia = catalogs
        .iter_territories()
        .find(|t| t.name == "Russia")
        .map(|t| t.id)
        .expect("Russia territory");

    session
        .play_wire(purchase_stack(0u16, INFANTRY, 2))
        .expect("purchase");
    println!(
        "After purchase: phase={:?} IPC={} pending={:?} history={}",
        session.state.phase,
        session.state.ipc_of(session.state.current_power()),
        session.state.pending_purchases,
        session.history.len()
    );

    session.play_wire(empty_combat_move()).expect("combat move");

    session
        .play_wire(empty_noncombat_move())
        .expect("noncombat move");

    session
        .play_wire(mobilization(BTreeMap::from([(
            TerritoryId::new(russia.get()),
            unit_stacks_single(axis::domain::api::convert::wire_stack_new(
                0u16, INFANTRY, 2,
            )),
        )])))
        .expect("mobilization");

    println!(
        "After {} turn: power {} phase={:?} history={}",
        catalogs.powers[0].name,
        session.state.current_power().name,
        session.state.phase,
        session.history.len()
    );
}
