use crate::ruleset::Ruleset;
use crate::state::GameState;
use crate::turn::{NextPhaseError, PhaseAction};

/// Live match: current board state plus an append-only action log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Game {
    pub ruleset: Ruleset,
    pub state: GameState,
    pub history: Vec<PhaseAction>,
}

impl Game {
    pub fn new(ruleset: Ruleset) -> Self {
        Self::with_seed(ruleset, 0)
    }

    pub fn with_seed(ruleset: Ruleset, rng_seed: u64) -> Self {
        let state = GameState::from_ruleset_with_seed(&ruleset, rng_seed);
        Self {
            ruleset,
            state,
            history: Vec::new(),
        }
    }

    /// Apply a phase action and append it to history only on success.
    pub fn play(&mut self, action: PhaseAction) -> Result<(), NextPhaseError> {
        self.state.next_phase(&self.ruleset, action.clone())?;
        self.history.push(action.clone());
        Ok(())
    }

    /// Rebuild a game by replaying `history` from a fresh ruleset setup.
    pub fn replay(
        ruleset: Ruleset,
        history: impl IntoIterator<Item = PhaseAction>,
    ) -> Result<Self, NextPhaseError> {
        Self::replay_with_seed(ruleset, 0, history)
    }

    pub fn replay_with_seed(
        ruleset: Ruleset,
        rng_seed: u64,
        history: impl IntoIterator<Item = PhaseAction>,
    ) -> Result<Self, NextPhaseError> {
        let mut game = Self::with_seed(ruleset, rng_seed);
        for entry in history {
            game.play(entry)?;
        }
        Ok(game)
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
        let mut game = Game::new(Ruleset::example_tiny());
        assert!(game.history.is_empty());

        for action in red_full_turn() {
            game.play(action).unwrap();
        }

        assert_eq!(game.history.len(), 4);
        assert_eq!(game.state.current_power, PowerId::new(BLUE));
        assert_eq!(game.state.phase, TurnPhase::Purchase);
    }

    #[test]
    fn failed_play_does_not_append() {
        let mut game = Game::new(Ruleset::example_tiny());
        let err = game
            .play(PhaseAction::CombatMove(UnitMovement::default()))
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::Purchase,
                got: TurnPhase::CombatMove,
            }
        );
        assert!(game.history.is_empty());
        assert_eq!(game.state.phase, TurnPhase::Purchase);
        assert_eq!(game.state.ipc_of(PowerId::new(RED)), 20);
    }

    #[test]
    fn replay_matches_live_state() {
        let mut live = Game::new(Ruleset::example_tiny());
        for action in red_full_turn() {
            live.play(action).unwrap();
        }

        let rebuilt = Game::replay(Ruleset::example_tiny(), live.history.clone()).unwrap();
        assert_eq!(rebuilt.state, live.state);
        assert_eq!(rebuilt.history, live.history);
    }
}
