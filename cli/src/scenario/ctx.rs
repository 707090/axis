//! Scenario authoring context: a live [`Game`] driven by resume-safe [`TestGameRng`].

use axis_engine::action::NextPhaseError;
use axis_engine::domain::CatalogResolved;
use axis_engine::domain::Game;
use axis_engine::domain::api::convert::test::{
    empty_combat_move, empty_mobilization, empty_noncombat_move, empty_purchase, research_buy, research_select_chart,
};
use axis_engine::domain::api::game_config::GameConfig;
use axis_engine::domain::api::openapi_gen::PhaseAction;
use axis_engine::domain::catalog::{PowerId, TechId};
use axis_engine::domain::phase::{ResearchStep, TurnPhase};
use axis_engine::domain::research::ResearchRules;
use axis_engine::random::GameRngBox;
use axis_engine::random::test::TestGameRng;

/// Wraps a [`Game`] built with [`TestGameRng::from_master`] so scenarios can script wire actions
/// and arm resume-safe HIT/MISS dice before combat resolve.
pub struct ScenarioCtx {
    pub game: Game,
}

impl ScenarioCtx {
    pub fn new(game_config: &GameConfig, master: [u8; 32]) -> Self {
        let rng = TestGameRng::from_master(master);
        Self {
            game: Game::with_rng(game_config, rng.into()),
        }
    }

    /// Apply a wire [`PhaseAction`] via [`Game::play_wire`].
    #[allow(dead_code)] // scenario author API (sample may be cfg'd out on stub builds)
    pub fn play(&mut self, wire: PhaseAction) -> Result<(), NextPhaseError> {
        self.game.play_wire(wire)
    }

    /// Skip research (if active) → empty purchase → combat move → noncombat → mobilization.
    #[allow(dead_code)] // scenario author API
    pub fn pass_full_turn(&mut self) -> Result<(), NextPhaseError> {
        if matches!(self.game.state.phase, TurnPhase::Research { step: ResearchStep::BuyDice }) {
            self.play(research_buy(0))?;
        }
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

    /// Arm resume-safe HIT/MISS dice on the underlying [`TestGameRng`].
    #[allow(dead_code)] // scenario author API
    pub fn force_hit_miss(&mut self, pattern: &[bool]) -> Result<(), String> {
        match &mut self.game.rng {
            GameRngBox::Test(rng) => rng.force_hit_miss(pattern),
            _ => Err("ScenarioCtx rng is not TestGameRng".to_string()),
        }
    }

    /// During Research `BuyDice`, buy one die, force a breakthrough, and grant `tech` to `power`.
    ///
    /// Resume-safe (`force_hit_miss`). `power` must be the current power. `tech` must be the **sole
    /// unowned** entry on some `rules.options.research.charts` row — playtest tip: put it alone,
    /// e.g. `"charts": [[11]]`. No-op if `power` already owns `tech`. Leaves the phase at Purchase.
    #[allow(dead_code)] // scenario author API
    pub fn grant_technology(&mut self, power: u16, tech: u16) -> Result<(), String> {
        let power_id = PowerId::new(power);
        let tech_id = TechId::new(tech);

        if !matches!(self.game.state.phase, TurnPhase::Research { step: ResearchStep::BuyDice }) {
            return Err(format!("grant_technology requires Research BuyDice (phase={:?})", self.game.state.phase));
        }
        if self.game.state.current_power().id != power_id {
            return Err(format!(
                "grant_technology power {power} is not current ({})",
                self.game.state.current_power().id.get()
            ));
        }
        if self.game.state.techs.get(&power_id).is_some_and(|owned| owned.contains(&tech_id)) {
            return Ok(());
        }

        let wire_research = self.game.rules.options.research.as_ref().ok_or_else(|| "grant_technology requires rules.options.research".to_string())?;
        let research = ResearchRules::expect_from_wire(&self.game.rules, wire_research);
        let owned = self.game.state.techs.get(&power_id).cloned().unwrap_or_default();
        let chart = find_sole_unowned_chart(&research, &owned, tech_id)?;

        let need = research.dice_cost;
        let have = self.game.state.ipc_of(power_id);
        if need > have {
            return Err(format!("grant_technology needs {need} IPC for one research die (have {have})"));
        }

        self.force_hit_miss(&[true])?;
        self.play(research_buy(1)).map_err(|err| format!("grant_technology ResearchBuy: {err}"))?;

        if matches!(
            self.game.state.phase,
            TurnPhase::Research {
                step: ResearchStep::SelectChart
            }
        ) {
            self.play(research_select_chart(chart)).map_err(|err| format!("grant_technology ResearchSelectChart({chart}): {err}"))?;
        }

        if !self.game.state.techs.get(&power_id).is_some_and(|owned| owned.contains(&tech_id)) {
            return Err(format!(
                "grant_technology failed to grant tech {tech} to power {power} (phase={:?})",
                self.game.state.phase
            ));
        }
        Ok(())
    }
}

/// Index of a chart whose unowned entries are exactly `[tech]`.
fn find_sole_unowned_chart(research: &ResearchRules, owned: &std::collections::BTreeSet<TechId>, tech: TechId) -> Result<u16, String> {
    let mut containing = false;
    for (idx, chart) in research.charts.iter().enumerate() {
        if chart.iter().any(|entry| entry.id == tech) {
            containing = true;
        }
        let candidates: Vec<TechId> = chart.iter().map(|entry| entry.id).filter(|id| !owned.contains(id)).collect();
        if candidates == [tech] {
            return u16::try_from(idx).map_err(|_| "research chart index exceeds u16".to_string());
        }
    }
    if !containing {
        return Err(format!(
            "tech {} is not on any research chart (add it, e.g. charts: [[{}]])",
            tech.get(),
            tech.get()
        ));
    }
    Err(format!(
        "tech {} must be the sole unowned entry on some research chart (playtest tip: charts: [[{}]])",
        tech.get(),
        tech.get()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axis_engine::domain::api::openapi_gen::{self, Options, ResearchRules as WireResearchRules};
    use axis_engine::domain::catalog::test::*;
    use axis_engine::domain::rules::test::GameConfigBuilder;
    use std::collections::BTreeMap;

    fn research_game_config(charts: Vec<Vec<u16>>) -> GameConfig {
        let mut game_config = GameConfigBuilder::new("scenario-grant-tech")
            .alliance()
            .power(0u16, 40)
            .unit(UNIT_INFANTRY.clone())
            .land(2, 0u16)
            .land(2, 0u16)
            .structure(axis_engine::domain::structure::test::industrial_complex())
            .structure_at(0u16, 0u16)
            .edge(0u16, 1u16)
            .victory_cities_to_win([(0u16, 1)])
            .expect_build("scenario grant tech fixture");
        game_config.rules.techs = openapi_gen::RulesOverlayTechs {
            additional_properties: BTreeMap::from([
                ("0".into(), openapi_gen::Tech {}),
                ("1".into(), openapi_gen::Tech {}),
                ("11".into(), openapi_gen::Tech {}),
            ]),
        };
        if let Some(en) = game_config.strings.as_mut().and_then(|s| s.additional_properties.get_mut("en")) {
            en.insert_tech(0u16, "Alpha");
            en.insert_tech(1u16, "Beta");
            en.insert_tech(11u16, "Improved Mechanized Infantry");
        }
        game_config.rules.options = Some(Options {
            research: Some(WireResearchRules {
                dice_cost: 5,
                success_threshold: 1,
                charts,
            }),
            ..Default::default()
        });
        game_config.validate().expect("fixture validates");
        game_config
    }

    #[test]
    fn grant_technology_from_sole_tech_chart() {
        let game_config = research_game_config(vec![vec![11]]);
        let mut ctx = ScenarioCtx::new(&game_config, [0x11; 32]);
        assert!(matches!(ctx.game.state.phase, TurnPhase::Research { step: ResearchStep::BuyDice }));
        ctx.grant_technology(0, 11).expect("grant");
        assert!(ctx.game.state.techs.get(&PowerId::new(0)).unwrap().contains(&TechId::new(11)));
        assert_eq!(ctx.game.state.phase, TurnPhase::Purchase);
        assert_eq!(ctx.game.state.ipc_of(PowerId::new(0)), 35);
    }

    #[test]
    fn grant_technology_selects_matching_chart_among_several() {
        let game_config = research_game_config(vec![vec![0, 1], vec![11]]);
        let mut ctx = ScenarioCtx::new(&game_config, [0x22; 32]);
        ctx.grant_technology(0, 11).expect("grant from second chart");
        let owned = ctx.game.state.techs.get(&PowerId::new(0)).unwrap();
        assert!(owned.contains(&TechId::new(11)));
        assert!(!owned.contains(&TechId::new(0)));
        assert!(!owned.contains(&TechId::new(1)));
    }

    #[test]
    fn grant_technology_rejects_crowded_chart() {
        let game_config = research_game_config(vec![vec![0, 11]]);
        let mut ctx = ScenarioCtx::new(&game_config, [0x33; 32]);
        let err = ctx.grant_technology(0, 11).expect_err("crowded");
        assert!(err.contains("sole unowned"), "{err}");
    }

    #[test]
    fn grant_technology_is_idempotent_when_already_owned() {
        let game_config = research_game_config(vec![vec![11]]);
        let mut ctx = ScenarioCtx::new(&game_config, [0x45; 32]);
        ctx.game.state.techs.insert(PowerId::new(0), [TechId::new(11)].into());
        ctx.grant_technology(0, 11).expect("already owned");
        assert!(matches!(ctx.game.state.phase, TurnPhase::Research { step: ResearchStep::BuyDice }));
        assert_eq!(ctx.game.state.ipc_of(PowerId::new(0)), 40, "no IPC spent when already owned");
    }
}
