use crate::action::{NextPhaseError, PhaseAction};
use crate::dto::turn::PhaseActionIds;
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
/// [`Session::play_ids`] for the typical flow (resolve DTO ids, play, append wire form).
/// Manual flow:
/// 1. Decode wire [`openapi_gen::PhaseAction`] (or build [`PhaseActionIds`]).
/// 2. Convert to [`PhaseActionIds`] if needed, then [`PhaseAction::resolve`].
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

    /// Resolve wire ids, apply the action, and append the OpenAPI form to history on success.
    pub fn play_ids(&mut self, ids: PhaseActionIds) -> Result<(), NextPhaseError> {
        let wire = openapi_gen::PhaseAction::from(&ids);
        self.play_recording(ids, wire)
    }

    /// Resolve ids, apply the action, and append the provided OpenAPI wire action on success.
    ///
    /// Prefer this at the HTTP edge so history keeps the client payload rather than a
    /// DTO→OpenAPI round-trip.
    pub fn play_recording(
        &mut self,
        ids: PhaseActionIds,
        wire: openapi_gen::PhaseAction,
    ) -> Result<(), NextPhaseError> {
        let action = PhaseAction::resolve(self.ruleset, &ids)?;
        self.play(action)?;
        self.history.push(wire);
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
        session.history = history.iter().map(openapi_gen::PhaseAction::from).collect();
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::TurnPhase;
    use crate::api_convert::phase_action_to_engine;
    use crate::dto::stack::{UnitMovementIds, UnitStackIds, UnitStacksIds};
    use crate::dto::turn::{MobilizationActionIds, PhaseActionIds, PurchaseActionIds};
    use crate::ids::TerritoryId;
    use std::collections::BTreeMap;

    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const INFANTRY: u16 = 0;
    const EASTLAND: u16 = 0;

    fn red_full_turn() -> Vec<PhaseActionIds> {
        vec![
            PhaseActionIds::Purchase(PurchaseActionIds::new(UnitStacksIds::single(
                UnitStackIds::new(RED, INFANTRY, 2),
            ))),
            PhaseActionIds::CombatMove(UnitMovementIds::default()),
            PhaseActionIds::NoncombatMove(UnitMovementIds::default()),
            PhaseActionIds::Mobilization(MobilizationActionIds::new(BTreeMap::from([(
                TerritoryId::new(EASTLAND),
                UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, 2)),
            )]))),
        ]
    }

    fn play_recorded(session: &mut Session<'_>, ids: PhaseActionIds) -> Result<(), NextPhaseError> {
        session.play_ids(ids)
    }

    fn history_as_ids(history: &[openapi_gen::PhaseAction]) -> Vec<PhaseActionIds> {
        history
            .iter()
            .map(|action| phase_action_to_engine(action).expect("history converts to ids"))
            .collect()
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
            play_recorded(&mut live, action).unwrap();
        }

        let rebuilt = Session::replay(&ruleset, history_as_ids(&live.history)).unwrap();
        assert_eq!(rebuilt.state, live.state);
        assert_eq!(
            history_as_ids(&rebuilt.history),
            history_as_ids(&live.history)
        );
    }
}
