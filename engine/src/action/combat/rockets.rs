use crate::domain::catalog::Resolve;
use crate::domain::catalog::TerritoryId;
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::state::GameState;
use crate::random::GameRng;

/// Fire or decline the active Rockets battle.
///
/// `target == None` declines without damage. Either choice records the airbase in
/// `turn_history.rockets_resolved` and clears `active_battle`.
pub fn select_rocket_target(state: &mut GameState, target: Option<TerritoryId>, rng: &mut dyn GameRng) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    if battle.kind != BattleKind::Rockets {
        return Err(CombatError::NoActiveBattle);
    }
    let airbase = battle.territory;

    if let Some(target_id) = target {
        if !state.is_eligible_rocket_target(airbase, target_id) {
            return Err(CombatError::InvalidRocketTarget(target_id));
        }
        apply_rocket_damage(state, target_id, rng)?;
    }

    state.turn_history.record_rocket_resolved(airbase);
    state.active_battle = None;
    Ok(())
}

fn apply_rocket_damage(state: &mut GameState, target_id: TerritoryId, rng: &mut dyn GameRng) -> Result<(), CombatError> {
    let territory = *target_id.resolve(&state.rules);
    let Some(mut placement) = state.structure_at(target_id) else {
        return Err(CombatError::InvalidRocketTarget(target_id));
    };
    let Some(cap) = placement.bombing_damage_cap(&state.rules, territory.ipc_value) else {
        return Err(CombatError::InvalidRocketTarget(target_id));
    };

    let seed = rng.begin_batch();
    let hits = u16::from(rng.roll_d6());
    if let Some(battle) = state.active_battle.as_mut() {
        battle.roll_seed = Some(seed);
    }
    placement.apply_bombing_damage(hits, cap);
    state.structures.insert(target_id, placement);
    Ok(())
}
