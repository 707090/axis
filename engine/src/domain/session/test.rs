use super::Session;
use crate::action::NextPhaseError;
use crate::domain::api::loaded::EngineGameConfig;
use crate::domain::api::openapi_gen;
use crate::domain::game_options::GameOptions;
use crate::random::test::TestCombatRng;

impl<'a> Session<'a> {
    /// Fresh session with a deterministic test RNG (convenient for non-dice tests).
    pub fn from_loaded(loaded: &'a EngineGameConfig) -> Self {
        Self::with_rng(loaded, TestCombatRng::new().into(), GameOptions::default())
    }

    pub fn from_loaded_with_options(loaded: &'a EngineGameConfig, options: GameOptions) -> Self {
        Self::with_rng(loaded, TestCombatRng::new().into(), options)
    }

    /// Rebuild a session by replaying OpenAPI wire history with a fresh test RNG.
    ///
    /// Prefer [`Self::replay_from_log`] when dice must match a recorded roll log.
    pub fn replay(loaded: &'a EngineGameConfig, history: impl IntoIterator<Item = openapi_gen::PhaseAction>) -> Result<Self, NextPhaseError> {
        let history: Vec<openapi_gen::PhaseAction> = history.into_iter().collect();
        let mut session = Self::from_loaded(loaded);
        for entry in &history {
            session.play_wire(entry.clone())?;
        }
        session.history = history;
        Ok(session)
    }
}
