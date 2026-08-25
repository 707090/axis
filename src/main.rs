use axis::{GameState, Ruleset, Territory};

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

    let state = GameState::from_ruleset(&ruleset);
    println!(
        "Game: current power {} phase={:?} IPC={}",
        state.current_power,
        state.phase,
        state.ipc_of(state.current_power)
    );
    for (id, power) in ruleset.iter_powers() {
        println!("  power [{id}] {} ipc={}", power.name, state.ipc_of(id));
    }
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
