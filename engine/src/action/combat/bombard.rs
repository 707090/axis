use crate::domain::combat::{bombard_eligible_ships, roll_bombard as domain_roll_bombard};
use crate::domain::state::GameState;
use crate::random::CombatRng;

use super::CombatError;

/// Roll shore-bombardment opening fire if eligible. Returns `true` when the defender must
/// select casualties.
///
/// Caller must ensure an active battle exists.
pub fn roll_bombard(state: &mut GameState<'_>, rng: &mut dyn CombatRng) -> Result<bool, CombatError> {
    let battle = state.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
    if state.turn_history.bombard_commitments_for(battle.territory.id).next().is_none() {
        return Ok(false);
    }
    let land = battle.territory.id;
    let ships = bombard_eligible_ships(state, land);
    let seed = rng.begin_batch();
    let hits = domain_roll_bombard(&ships, rng);
    let has_hits = !hits.is_empty();
    let battle = state.active_battle.as_mut().expect("checked above");
    battle.roll_seed = Some(seed);
    battle.attacker_hits = hits;
    Ok(has_hits)
}
