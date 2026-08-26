use crate::ruleset::Ruleset;
use crate::state::GameState;
use crate::turn::{NextPhaseError, PhaseAction};

/// Live match bound to a borrowed ruleset: board state plus an append-only action log.
///
/// The caller owns the [`Ruleset`]; this session only borrows it for the match lifetime.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Session<'a> {
    pub ruleset: &'a Ruleset,
    pub state: GameState,
    pub history: Vec<PhaseAction>,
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

    /// Apply a phase action and append it to history only on success.
    pub fn play(&mut self, action: PhaseAction) -> Result<(), NextPhaseError> {
        self.state.next_phase(self.ruleset, action.clone())?;
        self.history.push(action);
        Ok(())
    }

    /// Rebuild a session by replaying `history` from a fresh ruleset setup.
    pub fn replay(
        ruleset: &'a Ruleset,
        history: impl IntoIterator<Item = PhaseAction>,
    ) -> Result<Self, NextPhaseError> {
        Self::replay_with_seed(ruleset, 0, history)
    }

    pub fn replay_with_seed(
        ruleset: &'a Ruleset,
        rng_seed: u64,
        history: impl IntoIterator<Item = PhaseAction>,
    ) -> Result<Self, NextPhaseError> {
        let mut session = Self::with_seed(ruleset, rng_seed);
        for entry in history {
            session.play(entry)?;
        }
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{PowerId, TerritoryId, UnitTypeId};
    use crate::turn::{MobilizationAction, PurchaseAction, TurnPhase, UnitMovement};

    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const INFANTRY: u16 = 0;
    const EASTLAND: u16 = 0;

    fn red_full_turn() -> Vec<PhaseAction> {
        vec![
            PhaseAction::Purchase(PurchaseAction::new(vec![(UnitTypeId::new(INFANTRY), 2)])),
            PhaseAction::CombatMove(UnitMovement::default()),
            PhaseAction::NoncombatMove(UnitMovement::default()),
            PhaseAction::Mobilization(MobilizationAction::new(vec![(
                UnitTypeId::new(INFANTRY),
                TerritoryId::new(EASTLAND),
                2,
            )])),
        ]
    }

    #[test]
    fn play_appends_on_success() {
        let ruleset = Ruleset::example_tiny();
        let mut session = Session::new(&ruleset);
        assert!(session.history.is_empty());

        for action in red_full_turn() {
            session.play(action).unwrap();
        }

        assert_eq!(session.history.len(), 4);
        assert_eq!(session.state.current_power, PowerId::new(BLUE));
        assert_eq!(session.state.phase, TurnPhase::Purchase);
    }

    #[test]
    fn failed_play_does_not_append() {
        let ruleset = Ruleset::example_tiny();
        let mut session = Session::new(&ruleset);
        let err = session
            .play(PhaseAction::CombatMove(UnitMovement::default()))
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::Purchase,
                got: TurnPhase::CombatMove,
            }
        );
        assert!(session.history.is_empty());
        assert_eq!(session.state.phase, TurnPhase::Purchase);
        assert_eq!(session.state.ipc_of(PowerId::new(RED)), 20);
    }

    #[test]
    fn replay_matches_live_state() {
        let ruleset = Ruleset::example_tiny();
        let mut live = Session::new(&ruleset);
        for action in red_full_turn() {
            live.play(action).unwrap();
        }

        let rebuilt = Session::replay(&ruleset, live.history.clone()).unwrap();
        assert_eq!(rebuilt.state, live.state);
        assert_eq!(rebuilt.history, live.history);
    }
}
