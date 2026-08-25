use axis::{
    ConductCombatAction, GameState, MobilizationAction, PhaseAction, PowerId, PurchaseAction,
    Ruleset, Territory, TerritoryId, UnitMovement, UnitTypeId,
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

    let mut state = GameState::from_ruleset(&ruleset);
    println!(
        "Start: power {} phase={:?} IPC={}",
        state.current_power,
        state.phase,
        state.ipc_of(state.current_power)
    );

    const INFANTRY: u16 = 0;
    const EASTLAND: u16 = 0;

    state
        .next_phase(
            &ruleset,
            PhaseAction::Purchase(PurchaseAction::new(vec![(UnitTypeId::new(INFANTRY), 2)])),
        )
        .expect("purchase");
    println!(
        "After purchase: phase={:?} IPC={} pending={:?}",
        state.phase,
        state.ipc_of(state.current_power),
        state.pending_purchases
    );

    state
        .next_phase(&ruleset, PhaseAction::CombatMove(UnitMovement::default()))
        .expect("combat move");
    state
        .next_phase(&ruleset, PhaseAction::ConductCombat(ConductCombatAction))
        .expect("combat");
    state
        .next_phase(
            &ruleset,
            PhaseAction::NoncombatMove(UnitMovement::default()),
        )
        .expect("noncombat move");
    state
        .next_phase(
            &ruleset,
            PhaseAction::Mobilization(MobilizationAction::new(vec![(
                UnitTypeId::new(INFANTRY),
                TerritoryId::new(EASTLAND),
                2,
            )])),
        )
        .expect("mobilization");

    println!(
        "After Red turn: power {} phase={:?} Red IPC={} Blue IPC={}",
        state.current_power,
        state.phase,
        state.ipc_of(PowerId::new(0)),
        state.ipc_of(PowerId::new(1))
    );
    for (id, territory) in ruleset.board.iter() {
        let owner = state
            .owner(id)
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".into());
        println!("  [{}] {} owner={}", id, territory.name(), owner);
        for stack in state.stacks_in(id) {
            let unit = &ruleset.unit_types[stack.unit_type().as_usize()];
            println!(
                "    {} x{} (power {})",
                unit.name,
                stack.count(),
                stack.power()
            );
        }
    }
}
