//! Scenario authoring context: a live [`Game`] driven by resume-safe [`TestCombatRng`].

use axis_engine::action::NextPhaseError;
use axis_engine::domain::Game;
use axis_engine::domain::api::convert::test::{empty_combat_move, empty_mobilization, empty_noncombat_move, empty_purchase};
use axis_engine::domain::api::game_config::GameConfig;
use axis_engine::domain::api::openapi_gen::PhaseAction;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::random::CombatRngBox;
use axis_engine::random::test::TestCombatRng;

/// Wraps a [`Game`] built with [`TestCombatRng::from_master`] so scenarios can script wire actions
/// and arm resume-safe HIT/MISS dice before combat resolve.
pub struct ScenarioCtx<'a> {
    pub game: Game<'a>,
}

impl<'a> ScenarioCtx<'a> {
    pub fn new(game_config: &'a GameConfig, master: [u8; 32]) -> Self {
        let rng = TestCombatRng::from_master(master);
        Self {
            game: Game::with_rng(game_config, rng.into()),
        }
    }

    /// Apply a wire [`PhaseAction`] via [`Game::play_wire`].
    #[allow(dead_code)] // scenario author API (sample may be cfg'd out on stub builds)
    pub fn play(&mut self, wire: PhaseAction) -> Result<(), NextPhaseError> {
        self.game.play_wire(wire)
    }

    /// Empty purchase → combat move → noncombat → mobilization (assumes [`TurnPhase::Purchase`]).
    #[allow(dead_code)] // scenario author API
    pub fn pass_full_turn(&mut self) -> Result<(), NextPhaseError> {
        self.play(empty_purchase())?;
        self.play(empty_combat_move())?;
        self.play(empty_noncombat_move())?;
        self.play(empty_mobilization())?;
        Ok(())
    }

    /// Pass full turns until `power_id` is the acting power (no-op if already there).
    #[allow(dead_code)] // scenario author API
    pub fn pass_until_power(&mut self, power_id: u16) -> Result<(), NextPhaseError> {
        loop {
            if let TurnPhase::GameOver { victor } = self.game.state.phase {
                return Err(NextPhaseError::GameOver { victor });
            }
            if self.game.state.current_power().id.get() == power_id {
                return Ok(());
            }
            self.pass_full_turn()?;
        }
    }

    /// Arm resume-safe HIT/MISS dice on the underlying [`TestCombatRng`].
    #[allow(dead_code)] // scenario author API
    pub fn force_hit_miss(&mut self, pattern: &[bool]) -> Result<(), String> {
        match &mut self.game.rng {
            CombatRngBox::Test(rng) => rng.force_hit_miss(pattern),
            _ => Err("ScenarioCtx rng is not TestCombatRng".to_string()),
        }
    }
}
