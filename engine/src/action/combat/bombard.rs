use crate::domain::board_layer::BoardPlacements;
use crate::domain::catalog::PowerDef;
use crate::domain::combat::{ActiveBattle, bombard_eligible_ships, roll_bombard as domain_roll_bombard};
use crate::domain::turn_history::TurnHistory;
use crate::random::CombatRng;

use super::CombatError;

/// Roll shore-bombardment opening fire if eligible. Returns `true` when the defender must
/// select casualties.
pub fn roll_bombard<'a>(
    battle: &mut ActiveBattle<'a>,
    turn_history: &TurnHistory<'a>,
    board: &BoardPlacements<'a>,
    current_power: PowerDef<'a>,
    rng: &mut dyn CombatRng,
) -> Result<bool, CombatError> {
    let land = battle.territory.id;
    if turn_history.bombard_commitments_for(land).next().is_none() {
        return Ok(false);
    }
    let ships = bombard_eligible_ships(board, turn_history, current_power, land);
    let seed = rng.begin_batch();
    let hits = domain_roll_bombard(&ships, rng);
    let has_hits = !hits.is_empty();
    battle.roll_seed = Some(seed);
    battle.attacker_hits = hits;
    Ok(has_hits)
}
