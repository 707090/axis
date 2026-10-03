//! Axis host-side CLI: agent-oriented store editor (scenarios + entity CRUD).

mod entity;
mod game;
mod player;
mod room;
mod scenario;
mod session;
mod store_open;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use entity::EntityCmd;

#[derive(Debug, Parser)]
#[command(name = "axis-cli")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Persisted game event-log blobs (`games/{id}.json`).
    Game(EntityCmd),
    /// Lobby player blobs (`lobby/players/{id}.json`).
    Player(EntityCmd),
    /// Lobby room blobs (`lobby/rooms/{id}.json`).
    Room(EntityCmd),
    /// Lobby session blobs (`lobby/sessions/{id}.json`).
    Session(EntityCmd),
    /// Offline scenario authoring.
    Scenario(ScenarioCmd),
}

#[derive(Debug, Args)]
struct ScenarioCmd {
    #[command(subcommand)]
    action: ScenarioAction,
}

#[derive(Debug, Subcommand)]
enum ScenarioAction {
    /// List discovered scenario folder names.
    List,
    /// Compose, build, and persist a scenario.
    Run {
        /// Scenario name or path under `cli/scenario/`.
        name: String,
    },
    /// Compose a derivation or profile to pretty `GameConfig` JSON on stdout.
    Expand {
        /// Profile id (`expand_profile` with empty selections).
        #[arg(long)]
        profile: Option<String>,
        /// Path to a `GameConfigDerivation` JSON file.
        #[arg(conflicts_with = "profile")]
        derivation: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = run(cli).await;
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("axis-cli failed: {err}");
            ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.command {
        Commands::Scenario(cmd) => run_scenario(cmd).await,
        Commands::Game(cmd) => {
            let store = store_open::open_game_store()?;
            game::run(store.as_ref(), cmd.action).await
        }
        Commands::Player(cmd) => {
            let store = store_open::open_game_store()?;
            player::run(store.as_ref(), cmd.action).await
        }
        Commands::Room(cmd) => {
            let store = store_open::open_game_store()?;
            room::run(store.as_ref(), cmd.action).await
        }
        Commands::Session(cmd) => {
            let store = store_open::open_game_store()?;
            session::run(store.as_ref(), cmd.action).await
        }
    }
}

async fn run_scenario(cmd: ScenarioCmd) -> Result<(), Box<dyn std::error::Error>> {
    match cmd.action {
        ScenarioAction::List => {
            scenario::list_scenarios();
            Ok(())
        }
        ScenarioAction::Run { name } => scenario::run_scenario(&name).await,
        ScenarioAction::Expand {
            profile: Some(id),
            derivation: None,
        } => scenario::expand_profile_id(&id),
        ScenarioAction::Expand {
            profile: None,
            derivation: Some(path),
        } => scenario::expand_derivation_file(&path),
        ScenarioAction::Expand {
            profile: None,
            derivation: None,
        } => Err("scenario expand requires a derivation JSON path or --profile <id>".into()),
        ScenarioAction::Expand {
            profile: Some(_),
            derivation: Some(_),
        } => unreachable!("clap conflicts_with"),
    }
}
