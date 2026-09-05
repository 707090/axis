use std::collections::BTreeMap;
use std::path::PathBuf;

use axis::domain::Session;
use axis::domain::api::convert::{
    phase_action_combat_move, phase_action_mobilization, phase_action_noncombat_move, phase_action_purchase, purchases_from_units, unit_stacks_single,
    wire_stack_new,
};
use axis::domain::catalog::TerritoryId;
use axis::domain::loaded::LoadedRuleset;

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
    println!("Powers: {}", catalogs.powers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "));

    let mut session = Session::new(catalogs, ruleset);
    println!(
        "Start: power {} phase={:?} IPC={}",
        session.state.current_power().name,
        session.state.phase,
        session.state.ipc_of(session.state.current_power())
    );

    const INFANTRY: u16 = 0;
    let russia = catalogs.iter_territories().find(|t| t.name == "Russia").map(|t| t.id).expect("Russia territory");

    session
        .play_wire(phase_action_purchase(purchases_from_units(unit_stacks_single(wire_stack_new(
            0u16, INFANTRY, 2,
        )))))
        .expect("purchase");
    println!(
        "After purchase: phase={:?} IPC={} pending={:?} history={}",
        session.state.phase,
        session.state.ipc_of(session.state.current_power()),
        session.state.pending_purchases,
        session.history.len()
    );

    session.play_wire(phase_action_combat_move(Vec::new(), Vec::new())).expect("combat move");
    session.play_wire(phase_action_noncombat_move(Vec::new())).expect("noncombat move");

    session
        .play_wire(phase_action_mobilization(
            BTreeMap::from([(
                TerritoryId::new(russia.get()),
                BTreeMap::from([(TerritoryId::new(russia.get()), unit_stacks_single(wire_stack_new(0u16, INFANTRY, 2)))]),
            )]),
            BTreeMap::new(),
        ))
        .expect("mobilization");

    println!(
        "After {} turn: power {} phase={:?} history={}",
        catalogs.powers[0].name,
        session.state.current_power().name,
        session.state.phase,
        session.history.len()
    );
}
