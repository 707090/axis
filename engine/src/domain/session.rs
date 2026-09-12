use super::catalog::Catalogs;
use super::ruleset::Ruleset;
use super::state::GameState;
use crate::action::{NextPhaseError, PhaseAction};
use crate::domain::api::convert;
use crate::domain::api::openapi_gen;
use crate::random::{CombatRngBox, RecordingRng, ReplayRng, RollSeed, SecureMasterRng};

/// Live match bound to borrowed catalogs and ruleset: board state plus an append-only action log.
///
/// The caller owns the [`Catalogs`] and [`Ruleset`]; this session only borrows them for the
/// entire match. [`GameState`](super::state::GameState) and resolved [`PhaseAction`]s must not
/// outlive that borrow.
///
/// History stores OpenAPI wire actions ([`openapi_gen::PhaseAction`]). Prefer
/// [`Session::play_wire`] for the typical flow (resolve, play, append wire form).
/// Manual flow:
/// 1. Decode wire [`openapi_gen::PhaseAction`].
/// 2. [`convert::phase_action_from_openapi`] against the session catalogs and ruleset.
/// 3. [`Session::play`] the resolved action.
/// 4. On success, push the OpenAPI wire action onto [`Session::history`].
#[derive(Clone, Debug)]
pub struct Session<'a> {
    pub catalogs: &'a Catalogs,
    pub ruleset: &'a Ruleset,
    pub state: GameState<'a>,
    pub history: Vec<openapi_gen::PhaseAction>,
    /// Public per-batch sub-seeds in mint order. Safe to publish: `history` + `roll_log` replay the
    /// whole game without the master seed.
    pub roll_log: Vec<RollSeed>,
    /// Secret in production. Never serialized — publishing it would let clients predict future dice.
    pub rng: CombatRngBox,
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
    pub fn new(catalogs: &'a Catalogs, ruleset: &'a Ruleset, rng: CombatRngBox) -> Self {
        let state = GameState::from_loaded(catalogs, ruleset);
        Self {
            catalogs,
            ruleset,
            state,
            history: Vec::new(),
            roll_log: Vec::new(),
            rng,
        }
    }

    /// Live game whose dice come from a secret master seed (callers supply CSPRNG bytes).
    pub fn secure(catalogs: &'a Catalogs, ruleset: &'a Ruleset, master: [u8; 32]) -> Self {
        Self::new(catalogs, ruleset, CombatRngBox::Secure(SecureMasterRng::from_master(master)))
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
        let action = convert::phase_action_from_openapi(self.catalogs, self.ruleset, &wire)?;
        self.play(action)?;
        self.history.push(wire);
        Ok(())
    }

    /// Rebuild a session from its public record — wire history plus roll log, no master seed.
    ///
    /// This is the client-scrub / audit path: identical dice to the live game, with no ability to
    /// roll anything new.
    pub fn replay_from_log(
        catalogs: &'a Catalogs,
        ruleset: &'a Ruleset,
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
        roll_log: Vec<RollSeed>,
    ) -> Result<Self, ReplayError> {
        let logged = roll_log.len();
        let mut session = Self::new(catalogs, ruleset, ReplayRng::new(roll_log).into());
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
}

#[cfg(test)]
mod tests {
    use super::super::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryId};
    use super::*;
    use crate::action::TurnPhase;
    use crate::domain::api::convert::{unit_stacks_single, wire_stack_new};
    use crate::domain::loaded::LoadedRuleset;
    use crate::random::TestCombatRng;
    use crate::test_support::{empty_combat_move, empty_noncombat_move, mobilization_on, purchase_stack};

    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const INFANTRY: u16 = 0;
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
        let loaded = LoadedRuleset::example_tiny();
        let mut session = Session::new(&loaded.catalogs, &loaded.ruleset, TestCombatRng::new().into());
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
        let loaded = LoadedRuleset::example_tiny();
        let mut session = Session::new(&loaded.catalogs, &loaded.ruleset, TestCombatRng::new().into());
        let err = session.play_wire(empty_combat_move()).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::Purchase,
                got: TurnPhase::CombatMove,
            }
        );
        assert!(session.history.is_empty());
        assert_eq!(session.state.phase, TurnPhase::Purchase);
        assert_eq!(session.state.ipc_of(PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(RED)))), 20);
    }

    fn live_red_turn(loaded: &LoadedRuleset) -> Session<'_> {
        // A secret master seed, as a real game would have.
        let mut live = Session::secure(&loaded.catalogs, &loaded.ruleset, [9u8; 32]);
        for action in red_full_turn() {
            live.play_wire(action).unwrap();
        }
        live
    }

    #[test]
    fn replay_from_public_record_matches_live_state() {
        let loaded = LoadedRuleset::example_tiny();
        let live = live_red_turn(&loaded);

        let rebuilt = Session::replay_from_log(&loaded.catalogs, &loaded.ruleset, live.history.clone(), live.roll_log.clone()).unwrap();
        assert_eq!(rebuilt.state, live.state);
        assert_eq!(rebuilt.history.len(), live.history.len());
        assert_eq!(rebuilt.roll_log, live.roll_log);
    }

    #[test]
    fn replay_rejects_a_roll_log_that_does_not_match_the_history() {
        let loaded = LoadedRuleset::example_tiny();
        let live = live_red_turn(&loaded);

        let mut padded = live.roll_log.clone();
        padded.push(RollSeed([0xcd; 32]));
        let err = Session::replay_from_log(&loaded.catalogs, &loaded.ruleset, live.history.clone(), padded).unwrap_err();
        assert_eq!(
            err,
            ReplayError::RollLogUnconsumed {
                consumed: live.roll_log.len(),
                logged: live.roll_log.len() + 1,
            }
        );
    }
}
