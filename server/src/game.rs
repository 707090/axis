use crate::ruleset::Ruleset;
use crate::state::GameState;
use crate::action::{NextPhaseError, PhaseAction};
use crate::dto::turn::PhaseActionIds;

/// Live match bound to a borrowed ruleset: board state plus an append-only action log.
///
/// The caller owns the [`Ruleset`]; this session only borrows it for the entire match.
/// [`GameState`](crate::state::GameState) and resolved [`PhaseAction`]s must not outlive
/// that borrow.
///
/// History is **not** updated by [`Session::play`]. Prefer [`Session::play_ids`] for the
/// typical request flow (resolve, play, append on success). Manual flow:
/// 1. Decode [`PhaseActionIds`] (wire / client payload).
/// 2. [`PhaseAction::resolve`] against `session.ruleset` (unknown ids fail here).
/// 3. [`Session::play`] the resolved action.
/// 4. On success, push the original ids onto [`Session::history`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Session<'a> {
    pub ruleset: &'a Ruleset,
    pub state: GameState<'a>,
    pub history: Vec<PhaseActionIds>,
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

    /// Resolve wire ids, apply the action, and append to history on success.
    pub fn play_ids(&mut self, ids: PhaseActionIds) -> Result<(), NextPhaseError> {
        let action = PhaseAction::resolve(self.ruleset, &ids)?;
        self.play(action)?;
        self.history.push(ids);
        Ok(())
    }

    /// Rebuild a session by replaying wire/history ids from a fresh ruleset setup.
    pub fn replay(
        ruleset: &'a Ruleset,
        history: impl IntoIterator<Item = PhaseActionIds>,
    ) -> Result<Self, NextPhaseError> {
        Self::replay_with_seed(ruleset, 0, history)
    }

    pub fn replay_with_seed(
        ruleset: &'a Ruleset,
        rng_seed: u64,
        history: impl IntoIterator<Item = PhaseActionIds>,
    ) -> Result<Self, NextPhaseError> {
        let history: Vec<PhaseActionIds> = history.into_iter().collect();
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
    use crate::ids::{TerritoryId, UnitId};
    use crate::action::TurnPhase;
    use crate::dto::stack::UnitMovementIds;
    use crate::dto::turn::{
        MobilizationActionIds, PhaseActionIds, PurchaseActionIds,
    };

    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const INFANTRY: u16 = 0;
    const EASTLAND: u16 = 0;

    fn red_full_turn() -> Vec<PhaseActionIds> {
        vec![
            PhaseActionIds::Purchase(PurchaseActionIds::new(vec![(
                UnitId::new(INFANTRY),
                2,
            )])),
            PhaseActionIds::CombatMove(UnitMovementIds::default()),
            PhaseActionIds::NoncombatMove(UnitMovementIds::default()),
            PhaseActionIds::Mobilization(MobilizationActionIds::new(vec![(
                UnitId::new(INFANTRY),
                TerritoryId::new(EASTLAND),
                2,
            )])),
        ]
    }

    fn play_recorded(session: &mut Session<'_>, ids: PhaseActionIds) -> Result<(), NextPhaseError> {
        session.play_ids(ids)
    }

    #[test]
    fn play_appends_on_success() {
        let ruleset = Ruleset::example_tiny();
        let mut session = Session::new(&ruleset);
        assert!(session.history.is_empty());

        for action in red_full_turn() {
            play_recorded(&mut session, action).unwrap();
        }

        assert_eq!(session.history.len(), 4);
        assert_eq!(session.state.current_power, &ruleset.powers[BLUE as usize]);
        assert_eq!(session.state.phase, TurnPhase::Purchase);
    }

    #[test]
    fn failed_play_does_not_append() {
        let ruleset = Ruleset::example_tiny();
        let mut session = Session::new(&ruleset);
        let ids = PhaseActionIds::CombatMove(UnitMovementIds::default());
        let err = play_recorded(&mut session, ids).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::Purchase,
                got: TurnPhase::CombatMove,
            }
        );
        assert!(session.history.is_empty());
        assert_eq!(session.state.phase, TurnPhase::Purchase);
        assert_eq!(session.state.ipc_of(&ruleset, &ruleset.powers[RED as usize]), 20);
    }

    #[test]
    fn replay_matches_live_state() {
        let ruleset = Ruleset::example_tiny();
        let mut live = Session::new(&ruleset);
        for action in red_full_turn() {
            play_recorded(&mut live, action).unwrap();
        }

        let rebuilt = Session::replay(&ruleset, live.history.clone()).unwrap();
        assert_eq!(rebuilt.state, live.state);
        assert_eq!(rebuilt.history, live.history);
    }
}
