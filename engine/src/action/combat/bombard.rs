use crate::domain::combat::{bombard_can_fire, bombard_eligible_ships, roll_bombard as domain_roll_bombard};
use crate::domain::state::GameState;

use super::CombatError;

/// Roll shore-bombardment opening fire if eligible. Returns `true` when the defender must
/// select casualties.
///
/// A no-op (returns `Ok(false)` without touching RNG state) for any battle that isn't a round-1
/// Regular land battle targeted by a combat-unload edge this turn — see
/// [`crate::domain::combat::bombard_can_fire`].
///
/// Caller must ensure an active battle exists.
pub fn roll_bombard(state: &mut GameState<'_>) -> Result<bool, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    if !bombard_can_fire(state, battle) {
        return Ok(false);
    }
    let land = battle.territory.id;
    let ships = bombard_eligible_ships(state, land);
    let hits = domain_roll_bombard(&ships, &mut state.rng_seed);
    let has_hits = !hits.is_empty();
    state.active_battle.as_mut().expect("checked above").attacker_hits = hits;
    Ok(has_hits)
}
