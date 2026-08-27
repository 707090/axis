use std::path::PathBuf;

use axis::{
    MobilizationActionIds, PhaseAction, PhaseActionIds, PurchaseActionIds, Ruleset, Session,
    Territory, TerritoryId, UnitMovementIds, UnitId,
};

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

    let purchase = PhaseActionIds::Purchase(PurchaseActionIds::new(vec![(
        UnitId::new(INFANTRY),
        2,
    )]));
    session
        .play(PhaseAction::resolve(&ruleset, &purchase).expect("resolve purchase"))
        .expect("purchase");
    session.history.push(purchase);
    println!(
        "After purchase: phase={:?} IPC={} pending={:?} history={}",
        session.state.phase,
        session.state.ipc_of(&ruleset, session.state.current_power),
        session.state.pending_purchases,
        session.history.len()
    );

    let combat_move = PhaseActionIds::CombatMove(UnitMovementIds::default());
    session
        .play(PhaseAction::resolve(&ruleset, &combat_move).expect("resolve combat move"))
        .expect("combat move");
    session.history.push(combat_move);

    let noncombat_move = PhaseActionIds::NoncombatMove(UnitMovementIds::default());
    session
        .play(PhaseAction::resolve(&ruleset, &noncombat_move).expect("resolve noncombat move"))
        .expect("noncombat move");
    session.history.push(noncombat_move);

    let mobilization = PhaseActionIds::Mobilization(MobilizationActionIds::new(vec![(
        UnitId::new(INFANTRY),
        TerritoryId::new(russia.get()),
        2,
    )]));
    session
        .play(PhaseAction::resolve(&ruleset, &mobilization).expect("resolve mobilization"))
        .expect("mobilization");
    session.history.push(mobilization);

    println!(
        "After {} turn: power {} phase={:?} history={}",
        ruleset.powers[0].name,
        session.state.current_power.name,
        session.state.phase,
        session.history.len()
    );
    println!(
        "IPC: {}",
        ruleset
            .powers
            .iter()
            .map(|p| format!("{}={}", p.name, session.state.ipc_of(&ruleset, p)))
            .collect::<Vec<_>>()
            .join(", ")
    );
}
