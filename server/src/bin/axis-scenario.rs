//! Skeleton CLI for offline scenario runs (full runner lands in a later PR).

fn main() {
    let name = std::env::args().nth(1);
    match name.as_deref() {
        Some(scenario) => println!("axis-scenario: `{scenario}` — full scenario running comes in a later PR"),
        None => println!("axis-scenario: full scenario running comes in a later PR"),
    }
}
