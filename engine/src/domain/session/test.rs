use super::Session;
use crate::action::NextPhaseError;
use crate::domain::api::game_config::LoadedGameConfig;
use crate::domain::api::openapi_gen;
use crate::domain::game_options::GameOptions;
use crate::random::test::TestCombatRng;

impl<'a> Session<'a> {
    /// Fresh session with a deterministic test RNG (convenient for non-dice tests).
    pub fn from_game_config(loaded: &'a LoadedGameConfig) -> Self {
        Self::with_rng(&loaded.game_config, &loaded.catalogs, TestCombatRng::new().into(), GameOptions::default())
    }

    pub fn from_game_config_with_options(loaded: &'a LoadedGameConfig, options: GameOptions) -> Self {
        Self::with_rng(&loaded.game_config, &loaded.catalogs, TestCombatRng::new().into(), options)
    }

    /// Rebuild a session by replaying OpenAPI wire history with a fresh test RNG.
    ///
    /// Prefer [`Self::replay_from_log`] when dice must match a recorded roll log.
    pub fn replay(game_config: &'a LoadedGameConfig, history: impl IntoIterator<Item = openapi_gen::PhaseAction>) -> Result<Self, NextPhaseError> {
        let history: Vec<openapi_gen::PhaseAction> = history.into_iter().collect();
        let mut session = Self::from_game_config(game_config);
        for entry in &history {
            session.play_wire(entry.clone())?;
        }
        session.history = history;
        Ok(session)
    }
}
