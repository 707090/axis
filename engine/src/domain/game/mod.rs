use super::catalog::Catalogs;
use super::game_options::GameOptions;
use super::ruleset::Ruleset;
use super::state::GameState;
use crate::action::{NextPhaseError, PhaseAction};
use crate::domain::api::convert;
use crate::domain::api::openapi_gen;
use crate::random::{CombatRngBox, RecordingRng, ReplayRng, RollSeed, SecureMasterRng};

/// Live match bound to an OpenAPI [`GameConfig`](openapi_gen::GameConfig) via borrowed catalogs.
///
/// Prefer [`Session::with_rng`] / [`Session::secure`]. Catalogs and the ruleset are projected from
/// the document; [`GameState`](super::state::GameState) and resolved [`PhaseAction`]s must not
/// outlive that document borrow.
///
/// Display strings are not part of the session — the server keeps them on `GameEntry`.
///
/// History stores OpenAPI wire actions ([`openapi_gen::PhaseAction`]). Prefer
/// [`Session::play_wire`] for the typical flow (resolve, play, append wire form).
#[derive(Clone, Debug)]
pub struct Session<'a> {
    pub catalogs: Catalogs<'a>,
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
    pub fn with_rng(game_config: &'a openapi_gen::GameConfig, rng: CombatRngBox, options: GameOptions) -> Self {
        let catalogs = game_config.try_catalogs().expect("GameConfig must be validated before Session::with_rng");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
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
    pub fn secure(game_config: &'a openapi_gen::GameConfig, master: [u8; 32]) -> Self {
        Self::with_rng(game_config, CombatRngBox::Secure(SecureMasterRng::from_master(master)), GameOptions::default())
    }

    pub fn secure_with_options(game_config: &'a openapi_gen::GameConfig, master: [u8; 32], options: GameOptions) -> Self {
        Self::with_rng(game_config, CombatRngBox::Secure(SecureMasterRng::from_master(master)), options)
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
        state.next_phase(&catalogs, ruleset, action, &mut recording)
    }

    /// Resolve a wire action, apply it, and append the wire payload to history on success.
    pub fn play_wire(&mut self, wire: openapi_gen::PhaseAction) -> Result<(), NextPhaseError> {
        let action = convert::phase_action_from_openapi(&self.catalogs, &self.ruleset, &wire)?;
        self.play(action)?;
        self.history.push(wire);
        Ok(())
    }

    /// Rebuild a session from its public record — wire history plus roll log, no master seed.
    ///
    /// This is the client-scrub / audit path: identical dice to the live game, with no ability to
    /// roll anything new.
    pub fn replay_from_log(
        game_config: &'a openapi_gen::GameConfig,
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
    ) -> Result<Self, ReplayError> {
        Self::replay_from_log_with_options(game_config, history, roll_log, GameOptions::default())
    }

    /// Rebuild a session from its public record with the same behavioral options used at create.
    pub fn replay_from_log_with_options(
        game_config: &'a openapi_gen::GameConfig,
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
        options: GameOptions,
    ) -> Result<Self, ReplayError> {
        let logged = roll_log.len();
        let mut session = Self::with_rng(game_config, ReplayRng::new(roll_log).into(), options);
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
        game_config: &'a openapi_gen::GameConfig,
        master: [u8; 32],
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
    ) -> Result<Self, ReplayError> {
        Self::resume_secure_with_options(game_config, master, history, roll_log, GameOptions::default())
    }

    pub fn resume_secure_with_options(
        game_config: &'a openapi_gen::GameConfig,
        master: [u8; 32],
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
        options: GameOptions,
    ) -> Result<Self, ReplayError> {
        let next_batch = roll_log.len() as u64;
        let mut session = Self::replay_from_log_with_options(game_config, history, roll_log, options)?;
        session.rng = SecureMasterRng::from_master_at(master, next_batch).into();
        Ok(session)
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::test::{empty_combat_move, empty_noncombat_move, mobilization_on, purchase_stack, purchase_stacks};
    use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::catalog::ids::test::{HOME_A, INFANTRY, RED};
    use crate::random::test::TestCombatRng;

    fn tiny() -> GameConfig {
        GameConfig::example_tiny()
    }

    #[test]
    fn play_appends_on_success() {
        let game_config = tiny();
        let mut session = Session::from_game_config(&game_config);
        session.play_wire(purchase_stacks([])).unwrap();
        assert_eq!(session.history.len(), 1);
    }

    #[test]
    fn failed_play_does_not_append() {
        let game_config = tiny();
        let mut session = Session::from_game_config(&game_config);
        let bad = purchase_stack(RED, INFANTRY, 99);
        assert!(session.play_wire(bad).is_err());
        assert!(session.history.is_empty());
    }

    #[test]
    fn replay_matches_live_state() {
        let game_config = tiny();
        let mut live = Session::from_game_config(&game_config);
        live.play_wire(purchase_stacks([])).unwrap();
        live.play_wire(empty_combat_move()).unwrap();
        let replayed = Session::replay(&game_config, live.history.clone()).unwrap();
        assert_eq!(replayed.state, live.state);
        assert_eq!(replayed.history.len(), live.history.len());
    }

    #[test]
    fn play_full_turn_advances_power() {
        let game_config = tiny();
        let mut session = Session::from_game_config(&game_config);
        let start = session.state.current_power().id;
        session.play_wire(purchase_stacks([])).unwrap();
        session.play_wire(empty_combat_move()).unwrap();
        session.play_wire(empty_noncombat_move()).unwrap();
        // Eastland IC is structure id 0 on territory 0
        session.play_wire(mobilization_on(HOME_A, vec![])).unwrap();
        assert_ne!(session.state.current_power().id, start);
    }

    #[test]
    fn game_options_plumb_sbr_escorts_flag_onto_state() {
        let game_config = tiny();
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

    fn live_red_turn(game_config: &GameConfig) -> Session<'_> {
        let mut session = Session::from_game_config(game_config);
        session.play_wire(purchase_stacks([])).unwrap();
        session.play_wire(empty_combat_move()).unwrap();
        session
    }

    #[test]
    fn replay_from_public_record_matches_live_state() {
        let game_config = tiny();
        let live = live_red_turn(&game_config);
        let replayed = Session::replay_from_log(&game_config, live.history.clone(), live.roll_log.clone()).unwrap();
        assert_eq!(replayed.state, live.state);
        assert_eq!(replayed.history.len(), live.history.len());
        assert_eq!(replayed.roll_log, live.roll_log);
    }

    #[test]
    fn replay_rejects_a_roll_log_that_does_not_match_the_history() {
        let game_config = tiny();
        let live = live_red_turn(&game_config);
        // Purchase + empty combat mint no batches; an extra published seed must be rejected.
        let err = Session::replay_from_log(&game_config, live.history.clone(), vec![crate::random::RollSeed([1u8; 32])]).unwrap_err();
        assert!(matches!(err, ReplayError::RollLogUnconsumed { .. }));
    }

    #[test]
    fn resume_secure_continues_batch_sequence_with_control_session() {
        let game_config = tiny();
        let master = [7u8; 32];
        let mut live = Session::secure(&game_config, master);
        live.play_wire(purchase_stacks([])).unwrap();
        live.play_wire(empty_combat_move()).unwrap();
        let resumed = Session::resume_secure(&game_config, master, live.history.clone(), live.roll_log.clone()).unwrap();
        assert_eq!(resumed.state, live.state);
        assert_eq!(resumed.roll_log, live.roll_log);
    }
}
