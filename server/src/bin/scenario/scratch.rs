//! Scratch: agent one-off slot.
//!
//! Larry Harris Med (2 BB): one BB sinks the SZ17 DD; UK cruiser hits the remaining BB+Trn;
//! stop on Germany's defender casualty pick.

#[cfg(axis_scenario_catalog)]
mod larry_harris_med {
    use axis_engine::domain::api::convert::test::{
        combat_move, empty_mobilization, empty_noncombat_move, empty_purchase, resolve_combat, select_defender_casualty, wire_move_new, wire_stack_new,
    };
    use axis_engine::domain::phase::{CombatStep, TurnPhase};
    use axis_engine::domain::stack::BattleSide;

    use super::super::ctx::ScenarioCtx;
    use super::super::{power, territory, unit};

    pub fn run(ctx: &mut ScenarioCtx<'_>) -> Result<(), Box<dyn std::error::Error>> {
        // USSR passes; Germany opens with 2 BB + transport in SZ15 (scratch_med_two_bb layer).
        ctx.pass_until_power(power::GERMANY)?;
        ctx.play(empty_purchase())?;

        // One BB leaves SZ15 (1 BB + Trn remain) and sinks the UK destroyer in SZ17.
        ctx.play(combat_move(vec![wire_move_new(
            [territory::SEA_ZONE_15, territory::SEA_ZONE_17],
            wire_stack_new(power::GERMANY, unit::BATTLESHIP, 1),
        )]))?;
        ctx.force_hit_miss(&[true, false])?;
        ctx.play(resolve_combat(territory::SEA_ZONE_17))?;
        ctx.play(select_defender_casualty(power::UNITED_KINGDOM, unit::DESTROYER, 1))?;

        ctx.play(empty_noncombat_move())?;
        ctx.play(empty_mobilization())?;

        // UK cruiser SZ13 → SZ14 → SZ15 vs the remaining BB + transport.
        ctx.pass_until_power(power::UNITED_KINGDOM)?;
        ctx.play(empty_purchase())?;
        ctx.play(combat_move(vec![wire_move_new(
            [territory::SEA_ZONE_13, territory::SEA_ZONE_14, territory::SEA_ZONE_15],
            wire_stack_new(power::UNITED_KINGDOM, unit::CRUISER, 1),
        )]))?;

        // Cruiser hits, German BB misses — leave Germany assigning the defender casualty.
        ctx.force_hit_miss(&[true, false])?;
        ctx.play(resolve_combat(territory::SEA_ZONE_15))?;

        let expected = TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false,
            },
        };
        if ctx.game.state.phase != expected {
            return Err(format!("expected {:?}, got {:?}", expected, ctx.game.state.phase).into());
        }
        if ctx.game.state.current_power().id.get() != power::UNITED_KINGDOM {
            return Err("expected United Kingdom still acting through the battle".into());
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
