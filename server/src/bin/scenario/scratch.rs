//! Scratch: agent one-off slot.
//!
//! Current script (Larry Harris Med): German BB leaves SZ15 to sink the UK DD; stop on UK CombatMove.

#[cfg(axis_scenario_catalog)]
mod larry_harris_med {
    use axis_engine::domain::api::convert::test::{
        combat_move, empty_mobilization, empty_noncombat_move, empty_purchase, resolve_combat, select_defender_casualty, wire_move_new, wire_stack_new,
    };
    use axis_engine::domain::phase::TurnPhase;

    use super::super::ctx::ScenarioCtx;
    use super::super::{power, territory, unit};

    pub fn run(ctx: &mut ScenarioCtx<'_>) -> Result<(), Box<dyn std::error::Error>> {
        // USSR passes; Germany opens.
        ctx.pass_until_power(power::GERMANY)?;
        ctx.play(empty_purchase())?;

        // Med BB leaves the transport in SZ15 and combat-moves into SZ17 vs the UK destroyer.
        ctx.play(combat_move(vec![wire_move_new(
            [territory::SEA_ZONE_15, territory::SEA_ZONE_17],
            wire_stack_new(power::GERMANY, unit::BATTLESHIP, 1),
        )]))?;

        // BB hits (@4), DD misses (@2) — one batch, attacker dice then defender.
        ctx.force_hit_miss(&[true, false])?;
        ctx.play(resolve_combat(territory::SEA_ZONE_17))?;
        ctx.play(select_defender_casualty(power::UNITED_KINGDOM, unit::DESTROYER, 1))?;

        ctx.play(empty_noncombat_move())?;
        ctx.play(empty_mobilization())?;

        // UK's turn — purchase done, combat move open: cruiser in SZ13 can reach the lone transport in SZ15.
        ctx.pass_until_power(power::UNITED_KINGDOM)?;
        ctx.play(empty_purchase())?;

        if ctx.game.state.phase != TurnPhase::CombatMove {
            return Err(format!("expected CombatMove for UK, got {:?}", ctx.game.state.phase).into());
        }
        if ctx.game.state.current_power().id.get() != power::UNITED_KINGDOM {
            return Err("expected United Kingdom to be acting".into());
        }

        Ok(())
    }
}

use super::ctx::ScenarioCtx;

pub fn run(ctx: &mut ScenarioCtx<'_>) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(axis_scenario_catalog)]
    {
        return larry_harris_med::run(ctx);
    }
    #[cfg(not(axis_scenario_catalog))]
    {
        let _ = ctx;
        Ok(())
    }
}
