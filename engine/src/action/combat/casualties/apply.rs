use crate::domain::active_battle::ActiveBattle;
use crate::domain::catalog::{PowerDef, TerritoryId};
use crate::domain::combat::BattleSide;
use crate::domain::combat::CombatError;
use crate::domain::stack::{BoardLayer, BoardPlacements, UnitStack};

use super::ValidatedCasualties;
use super::validate::{validate, validate_aaa};

/// Apply one casualty stack in the active battle: damage sustain units or destroy.
///
/// - `sustain_damage: false` → flip undamaged ships to damaged (stay on board).
/// - `sustain_damage: true` → destroy damaged ships, or undamaged ships at 2-hit cost (already validated).
/// - no sustain → remove matching unit identity.
///
/// Defending carrier fighters are already free on the sea when combat starts
/// ([`crate::action::movement::air_carrier::launch_defender_aircraft_from_carriers`]), so destroying
/// a carrier never needs to eject air cargo.
fn apply_casualty_in_active_battle_at_layer<'a>(
    board: &mut BoardPlacements<'a>,
    territory: TerritoryId,
    layer: BoardLayer,
    casualty: &UnitStack<'a>,
) -> Result<(), CombatError> {
    let Some(stacks) = board.layer_mut(layer).get_mut(&territory) else {
        return Err(CombatError::BadCasualties);
    };

    if casualty.is_sustain_damage_intent() {
        let taken = stacks.take_unit(casualty).map_err(|_| CombatError::BadCasualties)?;
        stacks.merge(taken.with_sustain_damage(true));
    } else if casualty.abilities.sustain_damage == Some(true) {
        match stacks.take_unit(casualty) {
            Ok(_) => {}
            Err(_) => {
                let undamaged = casualty.with_sustain_damage(false);
                stacks.take_unit(&undamaged).map_err(|_| CombatError::BadCasualties)?;
            }
        }
    } else {
        stacks.take_unit(casualty).map_err(|_| CombatError::BadCasualties)?;
    }

    let empty = stacks.is_empty();
    if empty {
        board.layer_mut(layer).remove(&territory);
    }
    Ok(())
}

/// Apply validated casualties (damage or destroy) and clear hits scored against `side`.
fn remove_casualties<'a>(
    board: &mut BoardPlacements<'a>,
    battle: &mut ActiveBattle<'a>,
    casualties: &ValidatedCasualties<'a>,
    side: BattleSide,
) -> Result<(), CombatError> {
    let territory = battle.territory.id;
    for (layer, stacks) in casualties.iter() {
        for stack in stacks.iter() {
            apply_casualty_in_active_battle_at_layer(board, territory, *layer, stack)?;
        }
    }
    match side {
        BattleSide::Attacker => battle.defender_hits.clear(),
        BattleSide::Defender => battle.attacker_hits.clear(),
    }
    Ok(())
}

/// Validate and remove casualties for `side`; clear that side's hit bucket.
///
/// Caller must ensure an active battle exists.
pub fn apply<'a>(
    board: &mut BoardPlacements<'a>,
    battle: &mut ActiveBattle<'a>,
    current: PowerDef<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &ValidatedCasualties<'a>,
    side: BattleSide,
) -> Result<(), CombatError> {
    let hits = match side {
        BattleSide::Attacker => battle.defender_hits.clone(),
        BattleSide::Defender => battle.attacker_hits.clone(),
    };
    validate(battle_stacks, current, &hits, casualties.inner(), side)?;
    remove_casualties(board, battle, casualties, side)
}

/// Validate and remove AAA-phase air casualties; clear defender hit bucket.
pub fn apply_aaa<'a>(
    board: &mut BoardPlacements<'a>,
    battle: &mut ActiveBattle<'a>,
    current: PowerDef<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &ValidatedCasualties<'a>,
) -> Result<(), CombatError> {
    let hits = battle.defender_hits.clone();
    validate_aaa(battle_stacks, current, &hits, casualties.inner())?;
    remove_casualties(board, battle, casualties, BattleSide::Attacker)
}

/// Validate casualties against `side`'s hit bucket and stage them on the active battle instead of
/// removing them from the board — the chosen units stay live participants until
/// [`resolve_staged_casualties`] is called. Clears `side`'s hit bucket, same as the immediate-removal
/// [`apply`] path.
///
/// Caller must ensure an active battle exists.
pub fn stage_casualties<'a>(
    battle: &mut ActiveBattle<'a>,
    current: PowerDef<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &ValidatedCasualties<'a>,
    side: BattleSide,
) -> Result<(), CombatError> {
    let hits = match side {
        BattleSide::Attacker => battle.defender_hits.clone(),
        BattleSide::Defender => battle.attacker_hits.clone(),
    };
    validate(battle_stacks, current, &hits, casualties.inner(), side)?;

    battle.staged_casualties = casualties.clone().into_inner();
    match side {
        BattleSide::Attacker => battle.defender_hits.clear(),
        BattleSide::Defender => battle.attacker_hits.clear(),
    }
    Ok(())
}

/// Apply any casualties staged by [`stage_casualties`], removing them from the board. A no-op when
/// nothing is staged. Does not touch hit buckets — those belong to whichever roll is active when
/// this is called.
///
/// Caller must ensure an active battle exists.
pub fn resolve_staged_casualties<'a>(board: &mut BoardPlacements<'a>, battle: &mut ActiveBattle<'a>) -> Result<(), CombatError> {
    let territory = battle.territory.id;
    let staged = std::mem::take(&mut battle.staged_casualties);
    for (layer, stacks) in staged.into_iter_layers() {
        for stack in stacks.iter() {
            apply_casualty_in_active_battle_at_layer(board, territory, layer, stack)?;
        }
    }
    Ok(())
}
