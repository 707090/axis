//! Axis host-side CLI: agent-oriented store editor (scenarios + CRUD).

mod action;
mod crud;
mod game;
mod player;
mod room;
mod scenario;
mod session;
mod store_open;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use uuid::Uuid;

use crud::CrudCmd;
use store_open::StoreKind;

#[derive(Debug, Parser)]
#[command(name = "axis-cli")]
struct Cli {
    /// Game/lobby blob store backend (`fs` needs `AXIS_GAME_STORE_DIR`; `tigris` needs S3/bucket env).
    #[arg(long, global = true, value_enum, default_value_t = StoreKind::Fs)]
    store: StoreKind,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Persisted game event-log blobs (`games/{id}.json`).
    #[command(subcommand)]
    Game(CrudCmd),
    /// Lobby player blobs (`lobby/players/{id}.json`).
    #[command(subcommand)]
    Player(CrudCmd),
    /// Lobby room blobs (`lobby/rooms/{id}.json`).
    #[command(subcommand)]
    Room(CrudCmd),
    /// Lobby session blobs (`lobby/sessions/{id}.json`).
    #[command(subcommand)]
    Session(CrudCmd),
    /// Offline scenario authoring.
    Scenario(ScenarioCmd),
    /// Sign a phase action with a lobby seat key (no HTTP).
    Action(ActionCmd),
}

#[derive(Debug, Args)]
struct ActionCmd {
    #[command(subcommand)]
    action: ActionVerb,
}

#[derive(Debug, Subcommand)]
enum ActionVerb {
    /// Sign an unsigned PhaseAction JSON; print SignedPhaseAction for curl.
    Sign {
        /// Persisted game UUID.
        game: Uuid,
        /// Power id (`1`) or power name (`Germany`) as stored on the lobby player seat.
        #[arg(long)]
        seat: String,
        /// PhaseAction JSON path, or `-` for stdin (default).
        #[arg(long, default_value = "-")]
        file: String,
    },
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
    /// Compose, build, and persist a scenario (attach seats to an existing lobby player).
    Run {
        /// Scenario name or path under `cli/scenario/`.
        name: String,
        /// Existing lobby player UUID that receives all seat keys.
        player: Uuid,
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
        Commands::Scenario(cmd) => run_scenario(cli.store, cmd).await,
        Commands::Game(cmd) => {
            let opened = store_open::open_game_store(cli.store)?;
            game::run(opened.store.as_ref(), cmd).await
        }
        Commands::Player(cmd) => {
            let opened = store_open::open_game_store(cli.store)?;
            player::run(opened.store.as_ref(), cmd).await
        }
        Commands::Room(cmd) => {
            let opened = store_open::open_game_store(cli.store)?;
            room::run(opened.store.as_ref(), cmd).await
        }
        Commands::Session(cmd) => {
            let opened = store_open::open_game_store(cli.store)?;
            session::run(opened.store.as_ref(), cmd).await
        }
        Commands::Action(cmd) => {
            let opened = store_open::open_game_store(cli.store)?;
            run_action(opened.store.as_ref(), cmd).await
        }
    }
}

async fn run_action(store: &dyn axis_store::GameStore, cmd: ActionCmd) -> Result<(), Box<dyn std::error::Error>> {
    match cmd.action {
        ActionVerb::Sign { game, seat, file } => action::sign(store, game, &seat, &file).await,
    }
}

async fn run_scenario(store_kind: StoreKind, cmd: ScenarioCmd) -> Result<(), Box<dyn std::error::Error>> {
    match cmd.action {
        ScenarioAction::List => {
            scenario::list_scenarios();
            Ok(())
        }
        ScenarioAction::Run { name, player } => {
            let opened = store_open::open_game_store(store_kind)?;
            scenario::run_scenario(opened.store.as_ref(), opened.label, &name, player).await
        }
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
