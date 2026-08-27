use std::path::PathBuf;

use axis::{
    MobilizationActionIds, PhaseActionIds, PurchaseActionIds, Ruleset, Session, Territory,
    TerritoryId, UnitMovementIds, UnitId, UnitStackIds, UnitStacksIds,
};
use std::collections::BTreeMap;

fn main() {
    let config_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config/aa_1942.json");
    let ruleset = Ruleset::from_json_path(&config_path).unwrap_or_else(|err| {
        panic!("failed to load {}: {err}", config_path.display());
    });

    println!(
        "Loaded ruleset `{}` with {} territories, {} powers, {} unit types",
        ruleset.name,
        ruleset.board.territories.len(),
        ruleset.powers.len(),
        ruleset.units.len()
    );
    println!(
        "Powers: {}",
        ruleset
            .powers
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );

    let mut session = Session::new(&ruleset);
    println!(
        "Start: power {} phase={:?} IPC={}",
        session.state.current_power.name,
        session.state.phase,
        session.state.ipc_of(&ruleset, session.state.current_power)
    );

    // Demo turn uses unit/territory ids from the loaded catalog (Infantry=0, Russia capital).
    const INFANTRY: u16 = 0;
    let russia = ruleset
        .board
        .iter()
        .find(|(_, t)| matches!(t, Territory::Land { name, .. } if name == "Russia"))
        .map(|(id, _)| id)
        .expect("Russia territory");

    session
        .play_ids(PhaseActionIds::Purchase(PurchaseActionIds::new(
            UnitStacksIds::single(UnitStackIds::new(0u16, UnitId::new(INFANTRY), 2)),
        )))
        .expect("purchase");
    println!(
        "After purchase: phase={:?} IPC={} pending={:?} history={}",
        session.state.phase,
        session.state.ipc_of(&ruleset, session.state.current_power),
        session.state.pending_purchases,
        session.history.len()
    );

    session
        .play_ids(PhaseActionIds::CombatMove(UnitMovementIds::default()))
        .expect("combat move");

    session
        .play_ids(PhaseActionIds::NoncombatMove(UnitMovementIds::default()))
        .expect("noncombat move");

    session
        .play_ids(PhaseActionIds::Mobilization(MobilizationActionIds::new(
            BTreeMap::from([(
                TerritoryId::new(russia.get()),
                UnitStacksIds::single(UnitStackIds::new(0u16, UnitId::new(INFANTRY), 2)),
            )]),
        )))
        .expect("mobilization");

    println!(
        "After {} turn: power {} phase={:?} history={}",
        ruleset.powers[0].name,
        session.state.current_power.name,
        session.state.phase,
        session.history.len()
    );
}
