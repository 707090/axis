use crate::action::{NextPhaseError, PhaseAction};
use crate::openapi_gen;
use crate::ruleset::Ruleset;
use crate::state::GameState;

/// Live match bound to a borrowed ruleset: board state plus an append-only action log.
///
/// The caller owns the [`Ruleset`]; this session only borrows it for the entire match.
/// [`GameState`](crate::state::GameState) and resolved [`PhaseAction`]s must not outlive
/// that borrow.
///
/// History stores OpenAPI wire actions ([`openapi_gen::PhaseAction`]). Prefer
/// [`Session::play_wire`] for the typical flow (resolve, play, append wire form).
/// Manual flow:
/// 1. Decode wire [`openapi_gen::PhaseAction`].
/// 2. [`PhaseAction::resolve`] against the session ruleset.
/// 3. [`Session::play`] the resolved action.
/// 4. On success, push the OpenAPI wire action onto [`Session::history`].
#[derive(Clone, Debug)]
pub struct Session<'a> {
    pub ruleset: &'a Ruleset,
    pub state: GameState<'a>,
    pub history: Vec<openapi_gen::PhaseAction>,
}

impl<'a> Session<'a> {
    pub fn new(ruleset: &'a Ruleset) -> Self {
        Self::with_seed(ruleset, 0)
    }

    pub fn with_seed(ruleset: &'a Ruleset, rng_seed: u64) -> Self {
        let state = GameState::from_ruleset_with_seed(ruleset, rng_seed);
        Self {
            ruleset,
            state,
            history: Vec::new(),
        }
    }

    /// Apply a resolved phase action. Does not append to [`Session::history`].
    pub fn play(&mut self, action: PhaseAction<'a>) -> Result<(), NextPhaseError> {
        self.state.next_phase(self.ruleset, action)
    }

    /// Resolve a wire action, apply it, and append the wire payload to history on success.
    pub fn play_wire(&mut self, wire: openapi_gen::PhaseAction) -> Result<(), NextPhaseError> {
        let action = PhaseAction::resolve(self.ruleset, &wire)?;
        self.play(action)?;
        self.history.push(wire);
        Ok(())
    }

    /// Rebuild a session by replaying OpenAPI wire history from a fresh ruleset setup.
    pub fn replay(
        ruleset: &'a Ruleset,
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
    ) -> Result<Self, NextPhaseError> {
        Self::replay_with_seed(ruleset, 0, history)
    }

    pub fn replay_with_seed(
        ruleset: &'a Ruleset,
        rng_seed: u64,
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
    ) -> Result<Self, NextPhaseError> {
        let history: Vec<openapi_gen::PhaseAction> = history.into_iter().collect();
        let mut session = Self::with_seed(ruleset, rng_seed);
        for entry in &history {
            let action = PhaseAction::resolve(ruleset, entry)?;
            session.play(action)?;
        }
        session.history = history;
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::TurnPhase;
    use crate::api_convert::unit_stacks_single;
    use crate::catalog::TerritoryId;
    use crate::dto::stack::UnitStackIds;
    use crate::test_support::{
        empty_combat_move, empty_noncombat_move, mobilization, purchase_stack,
    };
    use std::collections::BTreeMap;

    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const INFANTRY: u16 = 0;
    const EASTLAND: u16 = 0;

    fn red_full_turn() -> Vec<openapi_gen::PhaseAction> {
        vec![
            purchase_stack(UnitStackIds::new(RED, INFANTRY, 2)),
            empty_combat_move(),
            empty_noncombat_move(),
            mobilization(BTreeMap::from([(
                TerritoryId::new(EASTLAND),
                unit_stacks_single(UnitStackIds::new(RED, INFANTRY, 2)),
            )])),
        ]
    }

    #[test]
    fn play_appends_on_success() {
        let ruleset = Ruleset::example_tiny();
        let mut session = Session::new(&ruleset);
        assert!(session.history.is_empty());

        for action in red_full_turn() {
            session.play_wire(action).unwrap();
        }

        assert_eq!(session.history.len(), 4);
        assert_eq!(session.state.current_power, &ruleset.powers[BLUE as usize]);
        assert_eq!(session.state.phase, TurnPhase::Purchase);
    }

    #[test]
    fn failed_play_does_not_append() {
        let ruleset = Ruleset::example_tiny();
        let mut session = Session::new(&ruleset);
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
        assert_eq!(
            session
                .state
                .ipc_of(&ruleset, &ruleset.powers[RED as usize]),
            20
        );
    }

    #[test]
    fn replay_matches_live_state() {
        let ruleset = Ruleset::example_tiny();
        let mut live = Session::new(&ruleset);
        for action in red_full_turn() {
            live.play_wire(action).unwrap();
        }

        let rebuilt = Session::replay(&ruleset, live.history.clone()).unwrap();
        assert_eq!(rebuilt.state, live.state);
        assert_eq!(rebuilt.history.len(), live.history.len());
    }
}
