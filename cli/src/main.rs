//! Axis host-side CLI: agent-oriented store tooling (scenario editor first).

mod scenario;

use std::path::PathBuf;
use std::process::ExitCode;

fn usage() -> ! {
    eprintln!(
        "Usage:
  axis-cli scenario list
  axis-cli scenario run <name|path>
  axis-cli scenario expand <derivation.json>
  axis-cli scenario expand --profile <id>"
    );
    std::process::exit(2);
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("missing command");
        usage();
    }

    let result = match args[0].as_str() {
        "scenario" => run_scenario_command(&args[1..]).await,
        other => {
            eprintln!("unknown command `{other}`");
            usage();
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("axis-cli failed: {err}");
            ExitCode::FAILURE
        }
    }
}

async fn run_scenario_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let Some(sub) = args.first().map(String::as_str) else {
        eprintln!("scenario requires a subcommand");
        usage();
    };

    match sub {
        "list" => {
            scenario::list_scenarios();
            Ok(())
        }
        "run" => {
            let Some(name) = args.get(1) else {
                eprintln!("scenario run requires a scenario name or path");
                usage();
            };
            scenario::run_scenario(name).await
        }
        "expand" => {
            if args.get(1).map(String::as_str) == Some("--profile") {
                let Some(id) = args.get(2) else {
                    eprintln!("scenario expand --profile requires a profile id");
                    usage();
                };
                scenario::expand_profile_id(id)
            } else {
                let Some(path) = args.get(1) else {
                    eprintln!("scenario expand requires a derivation JSON path or --profile <id>");
                    usage();
                };
                scenario::expand_derivation_file(&PathBuf::from(path))
            }
        }
        other => {
            eprintln!("unknown scenario subcommand `{other}`");
            usage();
        }
    }
}
