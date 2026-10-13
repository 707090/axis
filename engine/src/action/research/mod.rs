mod error;

use crate::domain::api::openapi_gen::DiceMode;
use crate::domain::catalog::{Tech, TechId};
use crate::domain::phase::{ResearchStep, TurnPhase};
use crate::domain::research::ResearchRules;
use crate::domain::state::GameState;
use crate::random::{GameRng, roll_hits};

pub use error::ResearchError;

/// Buy research dice (or skip with zero), roll for breakthrough success, and either advance to
/// Purchase or pause on [`ResearchStep::SelectChart`].
///
/// Any successful research die grants at most one breakthrough this phase. When multiple charts
/// are configured, the player picks a chart; otherwise a tech is chosen immediately from the sole
/// chart. The tech is drawn uniformly from chart entries the active power does not already own
/// (no grant when every entry is already owned).
pub fn apply_buy<'a>(
    state: &mut GameState,
    research: &ResearchRules,
    dice_count: u16,
    dice_mode: &DiceMode,
    rng: &mut dyn GameRng,
) -> Result<TurnPhase, ResearchError> {
    if dice_count == 0 {
        return Ok(TurnPhase::Purchase);
    }

    let have = state.ipc_of(state.current_power);
    let need = match dice_count.checked_mul(research.dice_cost) {
        Some(need) => need,
        None => {
            return Err(ResearchError::InsufficientIpc { need: u16::MAX, have });
        }
    };
    if need > have {
        return Err(ResearchError::InsufficientIpc { need, have });
    }
    *state.ipc_mut_of(state.current_power) -= need;

    let _ = rng.begin_batch();
    if !roll_research_success(rng, dice_count, research.success_threshold, dice_mode) {
        return Ok(TurnPhase::Purchase);
    }
    if research.charts.len() == 1 {
        grant_unowned_from_chart(state, &research.charts[0], rng);
        return Ok(TurnPhase::Purchase);
    }
    Ok(TurnPhase::Research {
        step: ResearchStep::SelectChart,
    })
}

/// Choose a breakthrough chart after a successful research roll and grant one unowned tech.
pub fn apply_select_chart<'a>(state: &mut GameState, research: &ResearchRules, chart: u16, rng: &mut dyn GameRng) -> Result<TurnPhase, ResearchError> {
    let n_charts = u16::try_from(research.charts.len()).unwrap_or(u16::MAX);
    let Some(techs) = research.charts.get(chart as usize) else {
        return Err(ResearchError::InvalidChart { chart, n_charts });
    };
    grant_unowned_from_chart(state, techs, rng);
    Ok(TurnPhase::Purchase)
}

/// Whether any research die succeeded (`roll_hits` > 0), using combat-style `face <= threshold`.
fn roll_research_success(rng: &mut dyn GameRng, dice: u16, threshold: u16, mode: &DiceMode) -> bool {
    roll_hits(rng, dice, threshold, mode) > 0
}

fn grant_unowned_from_chart(state: &mut GameState, chart: &[Tech], rng: &mut dyn GameRng) {
    let power = state.current_power().id;
    let owned = state.techs.get(&power).cloned().unwrap_or_default();
    let candidates: Vec<TechId> = chart.iter().map(|tech| tech.id).filter(|id| !owned.contains(id)).collect();
    if candidates.is_empty() {
        return;
    }
    let _ = rng.begin_batch();
    let pick = rng.roll_uniform(u16::try_from(candidates.len()).expect("candidate count fits u16"));
    let tech = candidates[pick as usize];
    state.techs.entry(power).or_default().insert(tech);
    // Long-Range is granted after begin-turn fuel refresh; bump fuel so it applies this turn.
    if tech == crate::domain::tech::ids::LONG_RANGE_AIRCRAFT {
        let owned = crate::domain::tech::owned_techs(&state.techs, power).clone();
        state.board.refresh_air_fuel_for_power(&state.catalogs, power, &owned);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{NextPhaseError, PhaseAction};
    use crate::domain::api::openapi_gen::{self, GameConfigOptionalRules, ResearchRules as WireResearchRules};
    use crate::domain::catalog::TechId;
    use crate::domain::catalog::test::*;
    use crate::domain::phase::{ResearchStep, TurnPhase};
    use crate::domain::ruleset::test::GameConfigBuilder;
    use crate::domain::state::GameState;
    use crate::random::test::TestGameRng;
    use std::collections::BTreeMap;

    fn research_config() -> openapi_gen::GameConfig {
        let mut game_config = GameConfigBuilder::new("research")
            .alliance()
            .power(0, 40)
            .unit(UNIT_INFANTRY.clone())
            .land(2, 0)
            .land(2, 0)
            .structure(crate::domain::structure::test::industrial_complex())
            .structure_at(0, 0)
            .edge(0, 1)
            .victory_cities_to_win([(0, 1)])
            .expect_build("research fixture");
        game_config.catalogs.techs = openapi_gen::CatalogsTechs {
            additional_properties: BTreeMap::from([
                ("0".into(), openapi_gen::Tech {}),
                ("1".into(), openapi_gen::Tech {}),
                ("2".into(), openapi_gen::Tech {}),
            ]),
        };
        if let Some(en) = game_config.strings.as_mut().and_then(|s| s.additional_properties.get_mut("en")) {
            en.insert_tech(0, "Alpha");
            en.insert_tech(1, "Beta");
            en.insert_tech(2, "Gamma");
        }
        game_config.optional_rules = Some(GameConfigOptionalRules {
            research: Some(WireResearchRules {
                dice_cost: 5,
                success_threshold: 1,
                charts: vec![vec![0, 1], vec![2]],
                shipyard_discounts: None,
            }),
            ..Default::default()
        });
        game_config.validate().expect("research fixture validates");
        game_config
    }

    #[test]
    fn skip_research_advances_to_purchase() {
        let game_config = research_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let optional = game_config.optional_rules.clone().unwrap();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::Research { step: ResearchStep::BuyDice };
        let mut rng = TestGameRng::new();
        state.next_phase(&catalogs, &ruleset, &optional, PhaseAction::ResearchBuy { dice_count: 0 }, &mut rng).unwrap();
        assert_eq!(state.phase, TurnPhase::Purchase);
        assert_eq!(state.ipc_of(state.current_power), 40);
        assert!(state.techs.is_empty());
    }

    #[test]
    fn buy_research_charges_ipc_and_miss_goes_to_purchase() {
        let game_config = research_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let optional = game_config.optional_rules.clone().unwrap();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::Research { step: ResearchStep::BuyDice };
        let mut rng = TestGameRng::new();
        rng.constant(6);
        state.next_phase(&catalogs, &ruleset, &optional, PhaseAction::ResearchBuy { dice_count: 2 }, &mut rng).unwrap();
        assert_eq!(state.phase, TurnPhase::Purchase);
        assert_eq!(state.ipc_of(state.current_power), 30);
        assert!(state.techs.is_empty());
    }

    #[test]
    fn success_with_multiple_charts_enters_select_chart() {
        let game_config = research_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let optional = game_config.optional_rules.clone().unwrap();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::Research { step: ResearchStep::BuyDice };
        let mut rng = TestGameRng::new();
        rng.constant(1);
        state.next_phase(&catalogs, &ruleset, &optional, PhaseAction::ResearchBuy { dice_count: 1 }, &mut rng).unwrap();
        assert_eq!(
            state.phase,
            TurnPhase::Research {
                step: ResearchStep::SelectChart
            }
        );
        assert_eq!(state.ipc_of(state.current_power), 35);
    }

    #[test]
    fn select_chart_grants_unowned_tech() {
        let game_config = research_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let optional = game_config.optional_rules.clone().unwrap();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::Research {
            step: ResearchStep::SelectChart,
        };
        let mut rng = TestGameRng::new();
        // Forced d6 face 1 → roll_uniform(2) = 0 → tech 0.
        rng.constant(1);
        state.next_phase(&catalogs, &ruleset, &optional, PhaseAction::ResearchSelectChart { chart: 0 }, &mut rng).unwrap();
        assert_eq!(state.phase, TurnPhase::Purchase);
        let owned = state.techs.get(&state.current_power().id).expect("tech granted");
        assert!(owned.contains(&TechId::new(0)));
    }

    #[test]
    fn insufficient_ipc_is_rejected() {
        let game_config = research_config();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let optional = game_config.optional_rules.clone().unwrap();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::Research { step: ResearchStep::BuyDice };
        *state.ipc_mut_of(state.current_power) = 4;
        let mut rng = TestGameRng::new();
        let err = state.next_phase(&catalogs, &ruleset, &optional, PhaseAction::ResearchBuy { dice_count: 1 }, &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::Research(ResearchError::InsufficientIpc { need: 5, have: 4 }));
    }

    #[test]
    fn single_chart_success_grants_immediately() {
        let mut game_config = research_config();
        if let Some(rules) = game_config.optional_rules.as_mut().and_then(|r| r.research.as_mut()) {
            rules.charts = vec![vec![0, 1, 2]];
        }
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let optional = game_config.optional_rules.clone().unwrap();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        state.phase = TurnPhase::Research { step: ResearchStep::BuyDice };
        let mut rng = TestGameRng::new();
        // First batch: hit (face 1). Second batch: uniform pick face 2 → index 1 → tech 1.
        rng.force_rolls_cycling([1, 2]);
        state.next_phase(&catalogs, &ruleset, &optional, PhaseAction::ResearchBuy { dice_count: 1 }, &mut rng).unwrap();
        assert_eq!(state.phase, TurnPhase::Purchase);
        let owned = state.techs.get(&state.current_power().id).expect("tech granted");
        assert!(owned.contains(&TechId::new(1)));
    }
}
