use super::api::LoadedRuleset;
use super::catalog::Catalogs;
use super::ruleset::Ruleset;
use super::state::GameState;
use crate::action::{NextPhaseError, PhaseAction};
use crate::domain::api::convert;
use crate::domain::api::openapi_gen;

/// Live match bound to borrowed catalogs and an owned catalog-resolved ruleset view.
///
/// Prefer [`Session::from_loaded`] so the ruleset board is built from the loaded catalogs.
/// [`GameState`](super::state::GameState) and resolved [`PhaseAction`]s must not outlive the
/// catalogs borrow.
///
/// History stores OpenAPI wire actions ([`openapi_gen::PhaseAction`]). Prefer
/// [`Session::play_wire`] for the typical flow (resolve, play, append wire form).
#[derive(Clone, Debug)]
pub struct Session<'a> {
    pub catalogs: &'a Catalogs,
    pub ruleset: Ruleset<'a>,
    pub state: GameState<'a>,
    pub history: Vec<openapi_gen::PhaseAction>,
}

impl<'a> Session<'a> {
    pub fn from_loaded(loaded: &'a LoadedRuleset) -> Self {
        Self::from_loaded_with_seed(loaded, 0)
    }

    pub fn from_loaded_with_seed(loaded: &'a LoadedRuleset, rng_seed: u64) -> Self {
        let ruleset = loaded.ruleset();
        let state = GameState::from_loaded_with_seed(&loaded.catalogs, &ruleset, rng_seed);
        Self {
            catalogs: &loaded.catalogs,
            ruleset,
            state,
            history: Vec::new(),
        }
    }

    pub fn new(catalogs: &'a Catalogs, ruleset: Ruleset<'a>) -> Self {
        Self::with_seed(catalogs, ruleset, 0)
    }

    pub fn with_seed(catalogs: &'a Catalogs, ruleset: Ruleset<'a>, rng_seed: u64) -> Self {
        let state = GameState::from_loaded_with_seed(catalogs, &ruleset, rng_seed);
        Self {
            catalogs,
            ruleset,
            state,
            history: Vec::new(),
        }
    }

    /// Apply a resolved phase action. Does not append to [`Session::history`].
    pub fn play(&mut self, action: PhaseAction<'a>) -> Result<(), NextPhaseError> {
        self.state.next_phase(self.catalogs, &self.ruleset, action)
    }

    /// Resolve a wire action, apply it, and append the wire payload to history on success.
    pub fn play_wire(&mut self, wire: openapi_gen::PhaseAction) -> Result<(), NextPhaseError> {
        let action = convert::phase_action_from_openapi(self.catalogs, &self.ruleset, &wire)?;
        self.play(action)?;
        self.history.push(wire);
        Ok(())
    }

    /// Rebuild a session by replaying OpenAPI wire history from a fresh ruleset setup.
    pub fn replay(loaded: &'a LoadedRuleset, history: impl IntoIterator<Item = openapi_gen::PhaseAction>) -> Result<Self, NextPhaseError> {
        Self::replay_with_seed(loaded, 0, history)
    }

    pub fn replay_with_seed(
        loaded: &'a LoadedRuleset,
        rng_seed: u64,
        history: impl IntoIterator<Item = openapi_gen::PhaseAction>,
    ) -> Result<Self, NextPhaseError> {
        let history: Vec<openapi_gen::PhaseAction> = history.into_iter().collect();
        let mut session = Self::from_loaded_with_seed(loaded, rng_seed);
        for entry in &history {
            let action = convert::phase_action_from_openapi(session.catalogs, &session.ruleset, entry)?;
            session.play(action)?;
        }
        session.history = history;
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::convert::wire_stack_new;
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::catalog::{CatalogResolved, PowerDef, PowerId, TerritoryId};
    use crate::test_support::ids::{INFANTRY, RED};
    use crate::test_support::{empty_combat_move, purchase_stacks};

    #[test]
    fn play_appends_on_success() {
        let loaded = LoadedRuleset::example_tiny();
        let mut session = Session::from_loaded(&loaded);
        let wire = purchase_stacks([wire_stack_new(RED, INFANTRY, 1)]);
        session.play_wire(wire.clone()).expect("purchase");
        assert_eq!(session.history.len(), 1);
        assert_eq!(serde_json::to_string(&session.history[0]).unwrap(), serde_json::to_string(&wire).unwrap());
    }

    #[test]
    fn failed_play_does_not_append() {
        let loaded = LoadedRuleset::example_tiny();
        let mut session = Session::from_loaded(&loaded);
        let wire = empty_combat_move();
        assert!(session.play_wire(wire).is_err());
        assert!(session.history.is_empty());
    }

    #[test]
    fn replay_matches_live_state() {
        let loaded = LoadedRuleset::example_tiny();
        let mut live = Session::from_loaded(&loaded);
        let wire = purchase_stacks([wire_stack_new(RED, INFANTRY, 1)]);
        live.play_wire(wire).expect("purchase");
        let replayed = Session::replay(&loaded, live.history.clone()).expect("replay");
        assert_eq!(replayed.state.phase, live.state.phase);
        assert_eq!(
            replayed.state.ipc_of(PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(RED)))),
            live.state.ipc_of(PowerDef::expect_from_wire(&loaded.catalogs, &(PowerId::new(RED))))
        );
        assert_eq!(
            replayed.state.board.stacks_in(TerritoryId::new(0)).len(),
            live.state.board.stacks_in(TerritoryId::new(0)).len()
        );
    }
}
