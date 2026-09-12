use crate::domain::board_layer::BoardPlacements;
use crate::domain::catalog::PowerDef;
use crate::domain::combat::ActiveBattle;
use crate::domain::stack::{LayeredUnitStacks, UnitStack};
use crate::domain::strategic_bombing::{facility_aaa_can_fire, facility_aaa_hits_to_combat_hits, roll_bombing_damage, roll_facility_aaa};
use crate::domain::structure::{PlacedStructures, apply_bombing_damage, bombing_damage_cap, has_bombing_target};
use crate::random::CombatRng;

use super::CombatError;
use super::casualties;

pub enum SbrRaidStep {
    FacilityAaaCasualties,
    Complete,
}

/// Begin a strategic bombing raid: facility AA only (ground-stack AAA does not participate).
pub fn begin_raid<'a>(
    battle: &mut ActiveBattle<'a>,
    battle_stacks: &[UnitStack<'a>],
    current_power: PowerDef<'a>,
    structures: &mut PlacedStructures<'a>,
    rng: &mut dyn CombatRng,
) -> Result<SbrRaidStep, CombatError> {
    if facility_aaa_can_fire(battle_stacks, current_power) {
        let seed = rng.begin_batch();
        let hits = roll_facility_aaa(battle_stacks, rng, current_power);
        battle.roll_seed = Some(seed);
        if hits > 0 {
            battle.defender_hits = facility_aaa_hits_to_combat_hits(hits);
            return Ok(SbrRaidStep::FacilityAaaCasualties);
        }
    }
    apply_structure_damage(battle, battle_stacks, current_power, structures, rng)?;
    Ok(SbrRaidStep::Complete)
}

/// Apply bomber casualties from facility AA; caller ends the battle afterward.
pub fn apply_aaa_casualties<'a>(
    board: &mut BoardPlacements<'a>,
    battle: &mut ActiveBattle<'a>,
    current_power: PowerDef<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &LayeredUnitStacks<'a>,
    structures: &mut PlacedStructures<'a>,
    rng: &mut dyn CombatRng,
) -> Result<(), CombatError> {
    casualties::apply_aaa(board, battle, current_power, battle_stacks, casualties)?;
    apply_structure_damage(battle, battle_stacks, current_power, structures, rng)
}

/// Roll industrial damage from surviving raiders and write `StructurePlacement.damage`.
pub fn apply_structure_damage<'a>(
    battle: &mut ActiveBattle<'a>,
    battle_stacks: &[UnitStack<'a>],
    current_power: PowerDef<'a>,
    structures: &mut PlacedStructures<'a>,
    rng: &mut dyn CombatRng,
) -> Result<(), CombatError> {
    let territory = battle.territory;
    let Some(mut placement) = structures.get(&territory).copied() else {
        return Err(CombatError::InvalidBombingTarget(territory.id));
    };
    if !has_bombing_target(placement) {
        return Err(CombatError::InvalidBombingTarget(territory.id));
    }

    let seed = rng.begin_batch();
    let hits = roll_bombing_damage(battle_stacks, rng, current_power);
    battle.roll_seed = Some(seed);
    let cap = bombing_damage_cap(placement, territory.ipc_value);
    apply_bombing_damage(&mut placement, hits, cap);
    structures.insert(territory, placement);
    Ok(())
}
