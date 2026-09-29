use super::catalog::Catalogs;
use super::game_options::GameOptions;
use super::ruleset::Ruleset;
use super::state::GameState;
use crate::action::{NextPhaseError, PhaseAction};
use crate::domain::api::convert;
use crate::domain::api::openapi_gen;
use crate::domain::api::ruleset as project_ruleset;
use crate::random::{CombatRngBox, RecordingRng, ReplayRng, RollSeed, SecureMasterRng};

/// Live match bound to borrowed catalogs and an owned catalog-resolved ruleset view.
///
/// Prefer [`Session::with_rng`] / [`Session::secure`]. The ruleset is projected from an OpenAPI
/// [`GameConfig`](openapi_gen::GameConfig) via [`project_ruleset`]. [`GameState`](super::state::GameState)
/// and resolved [`PhaseAction`]s must not outlive the catalogs borrow.
///
/// Display strings are not part of the session — the server keeps them on `GameEntry`.
///
/// History stores OpenAPI wire actions ([`openapi_gen::PhaseAction`]). Prefer
/// [`Session::play_wire`] for the typical flow (resolve, play, append wire form).
#[derive(Clone, Debug)]
pub struct Session<'a> {
    pub catalogs: &'a Catalogs,
    pub ruleset: Ruleset<'a>,
    pub state: GameState<'a>,
    pub history: Vec<openapi_gen::PhaseAction>,
    /// Public per-batch sub-seeds in mint order. Safe to publish: `history` + `roll_log` replay the
    /// whole game without the master seed.
    pub roll_log: Vec<RollSeed>,
    /// Secret in production. Never serialized — publishing it would let clients predict future dice.
    pub rng: CombatRngBox,
    /// Per-game behavioral flags (`dice_mode`, SBR escorts). Component layers are baked into `ruleset`.
    pub options: GameOptions,
}

/// Replaying recorded history against a recorded roll log went off the rails.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReplayError {
    Phase(NextPhaseError),
    /// Replay wanted more roll batches than the log holds.
    RollLogExhausted {
        missing: usize,
    },
    /// Replay finished without consuming the whole log.
    RollLogUnconsumed {
        consumed: usize,
        logged: usize,
    },
}

impl<'a> Session<'a> {
    pub fn with_rng(game_config: &openapi_gen::GameConfig, catalogs: &'a Catalogs, rng: CombatRngBox, options: GameOptions) -> Self {
        let ruleset = project_ruleset(game_config, catalogs);
        let mut state = GameState::from_game_config(catalogs, &ruleset);
        state.dice_mode = options.dice_mode.clone();
        state.sbr_escorts_interceptors = options.sbr_escorts_interceptors;
        Self {
            catalogs,
            ruleset,
            state,
            history: Vec::new(),
            roll_log: Vec::new(),
            rng,
            options,
        }
    }

    /// Live game whose dice come from a secret master seed (callers supply CSPRNG bytes).
    pub fn secure(game_config: &openapi_gen::GameConfig, catalogs: &'a Catalogs, master: [u8; 32]) -> Self {
        Self::with_rng(
            game_config,
            catalogs,
            CombatRngBox::Secure(SecureMasterRng::from_master(master)),
            GameOptions::default(),
        )
    }

    pub fn secure_with_options(game_config: &openapi_gen::GameConfig, catalogs: &'a Catalogs, master: [u8; 32], options: GameOptions) -> Self {
        Self::with_rng(game_config, catalogs, CombatRngBox::Secure(SecureMasterRng::from_master(master)), options)
    }

    /// Apply a resolved phase action, recording any minted batch seeds. Does not append to history.
    pub fn play(&mut self, action: PhaseAction<'a>) -> Result<(), NextPhaseError> {
        let Self {
            catalogs,
            ruleset,
            state,
            roll_log,
            rng,
            ..
        } = self;
        let mut recording = RecordingRng { inner: rng, log: roll_log };
        state.next_phase(catalogs, ruleset, action, &mut recording)
    }

    /// Resolve a wire action, apply it, and append the wire payload to history on success.
    pub fn play_wire(&mut self, wire: openapi_gen::PhaseAction) -> Result<(), NextPhaseError> {
        let action = convert::phase_action_from_openapi(self.catalogs, &self.ruleset, &wire)?;
        self.play(action)?;
        self.history.push(wire);
        Ok(())
    }

    /// Rebuild a session from its public record — wire history plus roll log, no master seed.
    ///
    /// This is the client-scrub / audit path: identical dice to the live game, with no ability to
    /// roll anything new.
    pub fn replay_from_log(
        game_config: &openapi_gen::GameConfig,
        catalogs: &'a Catalogs,
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
    ) -> Result<Self, ReplayError> {
        Self::replay_from_log_with_options(game_config, catalogs, history, roll_log, GameOptions::default())
    }

    /// Rebuild a session from its public record with the same behavioral options used at create.
    pub fn replay_from_log_with_options(
        game_config: &openapi_gen::GameConfig,
        catalogs: &'a Catalogs,
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
        options: GameOptions,
    ) -> Result<Self, ReplayError> {
        let logged = roll_log.len();
        let mut session = Self::with_rng(game_config, catalogs, ReplayRng::new(roll_log).into(), options);
        for entry in history {
            session.play_wire(entry).map_err(ReplayError::Phase)?;
        }

        // `play` records whatever the ReplayRng hands back, so a faithful replay rebuilds the log it
        // was given; a shortfall or overrun means the replay diverged from the live game.
        let CombatRngBox::Replay(rng) = &session.rng else {
            unreachable!("replay_from_log installs a ReplayRng");
        };
        if rng.missing() > 0 {
            return Err(ReplayError::RollLogExhausted { missing: rng.missing() });
        }
        if rng.consumed() != logged {
            return Err(ReplayError::RollLogUnconsumed {
                consumed: rng.consumed(),
                logged,
            });
        }
        Ok(session)
    }

    /// Rebuild a live session from a persisted event log: replay public history/roll log, then
    /// restore [`SecureMasterRng`] so subsequent batches continue from the same master.
    pub fn resume_secure(
        game_config: &openapi_gen::GameConfig,
        catalogs: &'a Catalogs,
        master: [u8; 32],
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
    ) -> Result<Self, ReplayError> {
        Self::resume_secure_with_options(game_config, catalogs, master, history, roll_log, GameOptions::default())
    }

    pub fn resume_secure_with_options(
        game_config: &openapi_gen::GameConfig,
        catalogs: &'a Catalogs,
        master: [u8; 32],
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
        options: GameOptions,
    ) -> Result<Self, ReplayError> {
        let next_batch = roll_log.len() as u64;
        let mut session = Self::replay_from_log_with_options(game_config, catalogs, history, roll_log, options)?;
        session.rng = SecureMasterRng::from_master_at(master, next_batch).into();
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::test::{empty_combat_move, empty_noncombat_move, mobilization_on, purchase_stack, purchase_stacks};
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
    use crate::domain::api::game_config::LoadedGameConfig;
    use crate::domain::catalog::ids::test::{INFANTRY, RED};
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryId};
    use crate::domain::phase::TurnPhase;

    const BLUE: u16 = 1;
    const EASTLAND: u16 = 0;

    fn red_full_turn() -> Vec<openapi_gen::PhaseAction> {
        vec![
            purchase_stack(RED, INFANTRY, 1),
            empty_combat_move(),
            empty_noncombat_move(),
            mobilization_on(TerritoryId::new(EASTLAND), unit_stacks_single(wire_stack_new(RED, INFANTRY, 1))),
        ]
    }

    #[test]
    fn play_appends_on_success() {
        let game_config = LoadedGameConfig::example_tiny();
        let mut session = Session::from_game_config(&game_config);
        let wire = purchase_stacks([wire_stack_new(RED, INFANTRY, 1)]);
        session.play_wire(wire.clone()).expect("purchase");
        assert_eq!(session.history.len(), 1);
        assert_eq!(serde_json::to_string(&session.history[0]).unwrap(), serde_json::to_string(&wire).unwrap());
    }

    #[test]
    fn game_options_plumb_sbr_escorts_flag_onto_state() {
        let game_config = LoadedGameConfig::example_tiny();
        let session = Session::from_game_config_with_options(
            &game_config,
            GameOptions {
                sbr_escorts_interceptors: true,
                ..GameOptions::default()
            },
        );
        assert!(session.state.sbr_escorts_interceptors);
        assert!(session.options.sbr_escorts_interceptors);
    }

    #[test]
    fn play_full_turn_advances_power() {
        let game_config = LoadedGameConfig::example_tiny();
        let mut session = Session::from_game_config(&game_config);
        assert!(session.history.is_empty());

        for action in red_full_turn() {
            session.play_wire(action).unwrap();
        }

        assert_eq!(session.history.len(), 4);
        assert_eq!(session.state.current_power().id, PowerId::new(BLUE));
        assert_eq!(session.state.phase, TurnPhase::Purchase);
    }

    #[test]
    fn failed_play_does_not_append() {
        let game_config = LoadedGameConfig::example_tiny();
        let mut session = Session::from_game_config(&game_config);
        let err = session.play_wire(empty_combat_move()).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::Purchase,
                got: TurnPhase::CombatMove,
            }
        );
        assert!(session.history.is_empty());
    }

    #[test]
    fn replay_matches_live_state() {
        let game_config = LoadedGameConfig::example_tiny();
        let mut live = Session::from_game_config(&game_config);
        let wire = purchase_stacks([wire_stack_new(RED, INFANTRY, 1)]);
        live.play_wire(wire).expect("purchase");
        let replayed = Session::replay(&game_config, live.history.clone()).expect("replay");
        assert_eq!(replayed.state.phase, live.state.phase);
        assert_eq!(
            replayed.state.ipc_of(PowerDef::expect_from_wire(&game_config.catalogs, &(PowerId::new(RED)))),
            live.state.ipc_of(PowerDef::expect_from_wire(&game_config.catalogs, &(PowerId::new(RED))))
        );
        assert_eq!(
            replayed.state.board.stacks_in(TerritoryId::new(0)).len(),
            live.state.board.stacks_in(TerritoryId::new(0)).len()
        );
    }

    fn live_red_turn(game_config: &LoadedGameConfig) -> Session<'_> {
        let mut live = Session::secure(&game_config.game_config, &game_config.catalogs, [9u8; 32]);
        for action in red_full_turn() {
            live.play_wire(action).unwrap();
        }
        live
    }

    #[test]
    fn replay_from_public_record_matches_live_state() {
        let game_config = LoadedGameConfig::example_tiny();
        let live = live_red_turn(&game_config);

        let rebuilt = Session::replay_from_log(&game_config.game_config, &game_config.catalogs, live.history.clone(), live.roll_log.clone()).unwrap();
        assert_eq!(rebuilt.state, live.state);
        assert_eq!(rebuilt.history.len(), live.history.len());
        assert_eq!(rebuilt.roll_log, live.roll_log);
    }

    #[test]
    fn replay_rejects_a_roll_log_that_does_not_match_the_history() {
        let game_config = LoadedGameConfig::example_tiny();
        let live = live_red_turn(&game_config);

        let mut padded = live.roll_log.clone();
        padded.push(RollSeed([0xcd; 32]));
        let err = Session::replay_from_log(&game_config.game_config, &game_config.catalogs, live.history.clone(), padded).unwrap_err();
        assert_eq!(
            err,
            ReplayError::RollLogUnconsumed {
                consumed: live.roll_log.len(),
                logged: live.roll_log.len() + 1,
            }
        );
    }

    #[test]
    fn resume_secure_continues_batch_sequence_with_control_session() {
        use crate::random::CombatRng;

        let game_config = LoadedGameConfig::example_tiny();
        let master = [9u8; 32];
        let mut control = Session::secure(&game_config.game_config, &game_config.catalogs, master);
        for action in red_full_turn() {
            control.play_wire(action).unwrap();
        }

        let mut resumed = Session::resume_secure(
            &game_config.game_config,
            &game_config.catalogs,
            master,
            control.history.clone(),
            control.roll_log.clone(),
        )
        .expect("resume");
        assert_eq!(resumed.state, control.state);
        assert_eq!(resumed.history.len(), control.history.len());
        assert_eq!(resumed.roll_log, control.roll_log);

        let expected = control.rng.begin_batch();
        let got = resumed.rng.begin_batch();
        assert_eq!(got, expected);
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
