use axis::{
    MobilizationActionIds, PhaseAction, PhaseActionIds, PowerId, PurchaseActionIds, Ruleset,
    Session, Territory, TerritoryId, UnitMovementIds, UnitId,
};

fn main() {
    let ruleset = Ruleset::example_tiny();
    println!(
        "Loaded ruleset `{}` with {} territories, {} powers, {} unit types",
        ruleset.name,
        ruleset.board.territories.len(),
        ruleset.powers.len(),
        ruleset.units.len()
    );
    for (id, territory) in ruleset.board.iter() {
        let neighbors: Vec<_> = ruleset
            .board
            .neighbors(id)
            .iter()
            .map(|n| n.to_string())
            .collect();
        match territory {
            Territory::Land {
                name, ipc_value, ..
            } => println!(
                "  [{id}] {name} land ipc={ipc_value} neighbors={}",
                neighbors.join(", ")
            ),
            Territory::Sea { name } => {
                println!("  [{id}] {name} sea neighbors={}", neighbors.join(", "))
            }
        }
    }

    let mut session = Session::new(&ruleset);
    println!(
        "Start: power {} phase={:?} IPC={}",
        session.state.current_power,
        session.state.phase,
        session.state.ipc_of(session.state.current_power)
    );

    const INFANTRY: u16 = 0;
    const EASTLAND: u16 = 0;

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
        session.state.ipc_of(session.state.current_power),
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
        TerritoryId::new(EASTLAND),
        2,
    )]));
    session
        .play(PhaseAction::resolve(&ruleset, &mobilization).expect("resolve mobilization"))
        .expect("mobilization");
    session.history.push(mobilization);

    println!(
        "After Red turn: power {} phase={:?} Red IPC={} Blue IPC={} history={}",
        session.state.current_power,
        session.state.phase,
        session.state.ipc_of(PowerId::new(0)),
        session.state.ipc_of(PowerId::new(1)),
        session.history.len()
    );
    for (id, territory) in session.ruleset.board.iter() {
        let owner = session
            .state
            .owner(id)
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".into());
        println!("  [{}] {} owner={}", id, territory.name(), owner);
        for stack in session.state.stacks_in(id) {
            let unit = &session.ruleset.units[stack.unit().as_usize()];
            println!(
                "    {} x{} (power {})",
                unit.name,
                stack.count(),
                stack.power()
            );
        }
    }
}
