//! Offline scenario CLI: list/run discovered scenarios, expand derivations/profiles.
//!
//! Per-scenario catalogs come from `server/build.rs` via `get_derivation()` in each
//! `server/scenario/<name>/derivation.rs`.

mod scenario;

use std::path::PathBuf;
use std::process::ExitCode;

fn usage() -> ! {
    eprintln!(
        "Usage:
  axis-scenario list
  axis-scenario run [name|path]     (default: scratch)
  axis-scenario expand <derivation.json>
  axis-scenario expand --profile <id>
  axis-scenario <name>              (compat → run <name>)"
    );
    std::process::exit(2);
}

#[tokio::main]
async fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() {
        args.push("run".into());
        args.push("scratch".into());
    }

    let result = match args[0].as_str() {
        "list" => {
            scenario::list_scenarios();
            Ok(())
        }
        "run" => {
            let name = args.get(1).map(String::as_str).unwrap_or("scratch");
            scenario::run_scenario(name).await
        }
        "expand" => {
            if args.get(1).map(String::as_str) == Some("--profile") {
                let Some(id) = args.get(2) else {
                    eprintln!("expand --profile requires a profile id");
                    usage();
                };
                scenario::expand_profile_id(id)
            } else {
                let Some(path) = args.get(1) else {
                    eprintln!("expand requires a derivation JSON path or --profile <id>");
                    usage();
                };
                scenario::expand_derivation_file(&PathBuf::from(path))
            }
        }
        other => {
            // Compat: bare scenario name → run
            if other.starts_with('-') {
                eprintln!("unknown option `{other}`");
                usage();
            }
            scenario::run_scenario(other).await
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("axis-scenario failed: {err}");
            ExitCode::FAILURE
        }
    }
}
