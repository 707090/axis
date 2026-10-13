use std::sync::Arc;

use super::catalog::Catalogs;
use super::ruleset::Ruleset;
use super::state::GameState;
use crate::action::{NextPhaseError, PhaseAction};
use crate::domain::api::convert;
use crate::domain::api::openapi_gen;
use crate::random::{GameRngBox, RecordingRng, ReplayRng, RollSeed, SecureMasterRng};

/// Live match built from an OpenAPI [`GameConfig`](openapi_gen::GameConfig), with its own owned
/// catalogs, ruleset, and state -- nothing here borrows from the originating document.
///
/// Prefer [`Game::with_rng`] / [`Game::secure`]. Catalogs and the ruleset are projected from
/// the document once at construction and then stand alone.
///
/// Display strings live on the owning [`GameConfig`](openapi_gen::GameConfig) (`strings`).
/// Behavioral flags (`dice_mode`, SBR escorts) are copied from
/// [`GameConfig::optional_rules`](openapi_gen::GameConfig) at construction.
///
/// History stores OpenAPI wire actions ([`openapi_gen::PhaseAction`]). Prefer
/// [`Game::play_wire`] for the typical flow (resolve, play, append wire form).
#[derive(Clone, Debug)]
pub struct Game {
    pub catalogs: Arc<Catalogs>,
    pub ruleset: Ruleset,
    pub state: GameState,
    pub history: Vec<openapi_gen::PhaseAction>,
    /// Public per-batch sub-seeds in mint order. Safe to publish: `history` + `roll_log` replay the
    /// whole game without the master seed.
    pub roll_log: Vec<RollSeed>,
    /// Secret in production. Never serialized — publishing it would let clients predict future dice.
    pub rng: GameRngBox,
    /// Per-game behavioral flags from [`GameConfig::optional_rules`](openapi_gen::GameConfig).
    pub optional_rules: openapi_gen::GameConfigOptionalRules,
}

#[cfg(feature = "trace")]
fn wire_action_kind(wire: &openapi_gen::PhaseAction) -> String {
    serde_json::to_value(wire).ok().and_then(|value| value.get("kind").and_then(|kind| kind.as_str()).map(str::to_owned)).unwrap_or_else(|| "?".to_owned())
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

impl<'a> Game {
    pub fn with_rng(game_config: &'a openapi_gen::GameConfig, rng: GameRngBox) -> Self {
        let catalogs = game_config.try_catalogs().expect("GameConfig must be validated before Game::with_rng");
        let ruleset = game_config.ruleset();
        let optional_rules = game_config.optional_rules.clone().unwrap_or_default();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        if optional_rules.research.is_some() && state.capital_controlled_by_original_owner(state.current_power()) {
            state.phase = crate::domain::phase::TurnPhase::Research {
                step: crate::domain::phase::ResearchStep::BuyDice,
            };
        }
        Self {
            catalogs: state.catalogs.clone(),
            ruleset,
            state,
            history: Vec::new(),
            roll_log: Vec::new(),
            rng,
            optional_rules,
        }
    }

    /// Live game whose dice come from a secret master seed (callers supply CSPRNG bytes).
    pub fn secure(game_config: &'a openapi_gen::GameConfig, master: [u8; 32]) -> Self {
        Self::with_rng(game_config, GameRngBox::Secure(SecureMasterRng::from_master(master)))
    }

    /// Apply a resolved phase action, recording any minted batch seeds. Does not append to history.
    pub fn play(&mut self, action: PhaseAction) -> Result<(), NextPhaseError> {
        let Self {
            catalogs,
            ruleset,
            state,
            roll_log,
            rng,
            optional_rules,
            ..
        } = self;
        let mut recording = RecordingRng { inner: rng, log: roll_log };
        state.next_phase(&catalogs, ruleset, optional_rules, action, &mut recording)
    }

    /// Resolve a wire action, apply it, and append the wire payload to history on success.
    pub fn play_wire(&mut self, wire: openapi_gen::PhaseAction) -> Result<(), NextPhaseError> {
        #[cfg(feature = "trace")]
        let index = self.history.len();
        #[cfg(feature = "trace")]
        let kind = wire_action_kind(&wire);
        #[cfg(feature = "trace")]
        crate::trace::emit(crate::trace::PlayEvent::ActionStart { index, kind: kind.clone() });

        let result = (|| {
            let action = convert::phase_action_from_openapi(&self.catalogs, &self.ruleset, &wire)?;
            self.play(action)?;
            Ok(())
        })();

        match result {
            Ok(()) => {
                self.history.push(wire);
                #[cfg(feature = "trace")]
                crate::trace::emit(crate::trace::PlayEvent::ActionEnd {
                    index,
                    phase: format!("{:?}", self.state.phase),
                    current_power: self.state.current_power.get(),
                });
                Ok(())
            }
            Err(err) => {
                #[cfg(feature = "trace")]
                crate::trace::emit(crate::trace::PlayEvent::ActionError {
                    index,
                    error: format!("{err:?}"),
                });
                Err(err)
            }
        }
    }

    /// Rebuild a game from its public record — wire history plus roll log, no master seed.
    ///
    /// This is the client-scrub / audit path: identical dice to the live game, with no ability to
    /// roll anything new.
    pub fn replay_from_log(
        game_config: &'a openapi_gen::GameConfig,
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
    ) -> Result<Self, ReplayError> {
        let logged = roll_log.len();
        let mut game = Self::with_rng(game_config, ReplayRng::new(roll_log).into());
        for entry in history {
            game.play_wire(entry).map_err(ReplayError::Phase)?;
        }

        // `play` records whatever the ReplayRng hands back, so a faithful replay rebuilds the log it
        // was given; a shortfall or overrun means the replay diverged from the live game.
        let GameRngBox::Replay(rng) = &game.rng else {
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
        Ok(game)
    }

    /// Rebuild a live game from a persisted event log: replay public history/roll log, then
    /// restore [`SecureMasterRng`] so subsequent batches continue from the same master.
    pub fn resume_secure(
        game_config: &'a openapi_gen::GameConfig,
        master: [u8; 32],
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
    ) -> Result<Self, ReplayError> {
        let next_batch = roll_log.len() as u64;
        let mut game = Self::replay_from_log(game_config, history, roll_log)?;
        game.rng = SecureMasterRng::from_master_at(master, next_batch).into();
        Ok(game)
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::test::{empty_combat_move, empty_noncombat_move, mobilization_on, purchase_stack, purchase_stacks};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::catalog::test::{HOME_A, INFANTRY, RED};

    fn tiny() -> GameConfig {
        GameConfig::example_tiny()
    }

    #[test]
    fn play_appends_on_success() {
        let game_config = tiny();
        let mut game = Game::from_game_config(&game_config);
        game.play_wire(purchase_stacks([])).unwrap();
        assert_eq!(game.history.len(), 1);
    }

    #[test]
    fn failed_play_does_not_append() {
        let game_config = tiny();
        let mut game = Game::from_game_config(&game_config);
        let bad = purchase_stack(RED, INFANTRY, 99);
        assert!(game.play_wire(bad).is_err());
        assert!(game.history.is_empty());
    }

    #[test]
    fn replay_matches_live_state() {
        let game_config = tiny();
        let mut live = Game::from_game_config(&game_config);
        live.play_wire(purchase_stacks([])).unwrap();
        live.play_wire(empty_combat_move()).unwrap();
        let replayed = Game::replay(&game_config, live.history.clone()).unwrap();
        assert_eq!(replayed.state, live.state);
        assert_eq!(replayed.history.len(), live.history.len());
    }

    #[test]
    fn play_full_turn_advances_power() {
        let game_config = tiny();
        let mut game = Game::from_game_config(&game_config);
        let start = game.state.current_power().id;
        game.play_wire(purchase_stacks([])).unwrap();
        game.play_wire(empty_combat_move()).unwrap();
        game.play_wire(empty_noncombat_move()).unwrap();
        // Eastland IC is structure id 0 on territory 0
        game.play_wire(mobilization_on(HOME_A, vec![])).unwrap();
        assert_ne!(game.state.current_power().id, start);
    }

    #[test]
    fn optional_rules_copied_from_game_config() {
        let mut game_config = tiny();
        game_config.optional_rules = Some(openapi_gen::GameConfigOptionalRules {
            dice_mode: None,
            sbr_escorts_interceptors: true,
            research: None,
        });
        let game = Game::from_game_config(&game_config);
        assert!(game.optional_rules.sbr_escorts_interceptors);
    }

    fn live_red_turn(game_config: &GameConfig) -> Game {
        let mut game = Game::from_game_config(game_config);
        game.play_wire(purchase_stacks([])).unwrap();
        game.play_wire(empty_combat_move()).unwrap();
        game
    }

    #[test]
    fn replay_from_public_record_matches_live_state() {
        let game_config = tiny();
        let live = live_red_turn(&game_config);
        let replayed = Game::replay_from_log(&game_config, live.history.clone(), live.roll_log.clone()).unwrap();
        assert_eq!(replayed.state, live.state);
        assert_eq!(replayed.history.len(), live.history.len());
        assert_eq!(replayed.roll_log, live.roll_log);
    }

    #[test]
    fn replay_rejects_a_roll_log_that_does_not_match_the_history() {
        let game_config = tiny();
        let live = live_red_turn(&game_config);
        // Purchase + empty combat mint no batches; an extra published seed must be rejected.
        let err = Game::replay_from_log(&game_config, live.history.clone(), vec![crate::random::RollSeed([1u8; 32])]).unwrap_err();
        assert!(matches!(err, ReplayError::RollLogUnconsumed { .. }));
    }

    #[test]
    fn resume_secure_continues_batch_sequence_with_control_game() {
        let game_config = tiny();
        let master = [7u8; 32];
        let mut live = Game::secure(&game_config, master);
        live.play_wire(purchase_stacks([])).unwrap();
        live.play_wire(empty_combat_move()).unwrap();
        let resumed = Game::resume_secure(&game_config, master, live.history.clone(), live.roll_log.clone()).unwrap();
        assert_eq!(resumed.state, live.state);
        assert_eq!(resumed.roll_log, live.roll_log);
    }
}
