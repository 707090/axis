use axis::{
    ConductCombatAction, Game, MobilizationAction, PhaseAction, PowerId, PurchaseAction, Ruleset,
    Territory, TerritoryId, UnitMovement, UnitTypeId,
};

fn main() {
    let ruleset = Ruleset::example_tiny();
    println!(
        "Loaded ruleset `{}` with {} territories, {} powers, {} unit types",
        ruleset.name,
        ruleset.board.territories.len(),
        ruleset.powers.len(),
        ruleset.unit_types.len()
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

    let mut game = Game::new(ruleset);
    println!(
        "Start: power {} phase={:?} IPC={}",
        game.state.current_power,
        game.state.phase,
        game.state.ipc_of(game.state.current_power)
    );

    const INFANTRY: u16 = 0;
    const EASTLAND: u16 = 0;

    game.play(PhaseAction::Purchase(PurchaseAction::new(vec![(
        UnitTypeId::new(INFANTRY),
        2,
    )])))
    .expect("purchase");
    println!(
        "After purchase: phase={:?} IPC={} pending={:?} history={}",
        game.state.phase,
        game.state.ipc_of(game.state.current_power),
        game.state.pending_purchases,
        game.history.len()
    );

    game.play(PhaseAction::CombatMove(UnitMovement::default()))
        .expect("combat move");
    game.play(PhaseAction::ConductCombat(ConductCombatAction))
        .expect("combat");
    game.play(PhaseAction::NoncombatMove(UnitMovement::default()))
        .expect("noncombat move");
    game.play(PhaseAction::Mobilization(MobilizationAction::new(vec![(
        UnitTypeId::new(INFANTRY),
        TerritoryId::new(EASTLAND),
        2,
    )])))
    .expect("mobilization");

    println!(
        "After Red turn: power {} phase={:?} Red IPC={} Blue IPC={} history={}",
        game.state.current_power,
        game.state.phase,
        game.state.ipc_of(PowerId::new(0)),
        game.state.ipc_of(PowerId::new(1)),
        game.history.len()
    );
    for (id, territory) in game.ruleset.board.iter() {
        let owner = game
            .state
            .owner(id)
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".into());
        println!("  [{}] {} owner={}", id, territory.name(), owner);
        for stack in game.state.stacks_in(id) {
            let unit = &game.ruleset.unit_types[stack.unit_type().as_usize()];
            println!(
                "    {} x{} (power {})",
                unit.name,
                stack.count(),
                stack.power()
            );
        }
    }
}
