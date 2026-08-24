use axis::{Ruleset, Territory};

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
            Territory::Land { name, ipc_value, .. } => println!(
                "  [{id}] {name} land ipc={ipc_value} neighbors={}",
                neighbors.join(", ")
            ),
            Territory::Sea { name } => {
                println!("  [{id}] {name} sea neighbors={}", neighbors.join(", "))
            }
        }
    }
}
