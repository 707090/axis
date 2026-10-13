use crate::domain::active_battle::ActiveBattle;
use crate::domain::catalog::{Catalogs, PowerId, TerritoryId};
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
fn apply_casualty_in_active_battle_at_layer(
    catalogs: &Catalogs,
    board: &mut BoardPlacements,
    territory: TerritoryId,
    layer: BoardLayer,
    casualty: &UnitStack,
) -> Result<(), CombatError> {
    let Some(stacks) = board.layer_mut(layer).get_mut(&territory) else {
        return Err(CombatError::BadCasualties);
    };

    // Damage (not destroy) intent: flip an undamaged sustain unit to damaged (1 hit).
    if casualty.abilities(catalogs).sustain_damage() == Some(false) {
        let mut taken = stacks.take_unit(casualty).map_err(|_| CombatError::BadCasualties)?;
        if let Some(damaged) = taken.abilities_mut(catalogs).sustain_damage_mut() {
            *damaged = true;
        }
        stacks.merge(taken);
    } else if casualty.abilities(catalogs).sustain_damage() == Some(true) {
        match stacks.take_unit(casualty) {
            Ok(_) => {}
            Err(_) => {
                let mut undamaged = casualty.clone();
                if let Some(damaged) = undamaged.abilities_mut(catalogs).sustain_damage_mut() {
                    *damaged = false;
                }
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
fn remove_casualties(
    catalogs: &Catalogs,
    board: &mut BoardPlacements,
    battle: &mut ActiveBattle,
    casualties: &ValidatedCasualties,
    side: BattleSide,
) -> Result<(), CombatError> {
    let territory = battle.territory;
    for (layer, stacks) in casualties.iter() {
        for stack in stacks.iter() {
            apply_casualty_in_active_battle_at_layer(catalogs, board, territory, *layer, stack)?;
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
pub fn apply(
    catalogs: &Catalogs,
    board: &mut BoardPlacements,
    battle: &mut ActiveBattle,
    current: PowerId,
    battle_stacks: &[UnitStack],
    casualties: &ValidatedCasualties,
    side: BattleSide,
) -> Result<(), CombatError> {
    let hits = match side {
        BattleSide::Attacker => battle.defender_hits.clone(),
        BattleSide::Defender => battle.attacker_hits.clone(),
    };
    if let Err(err) = validate(catalogs, battle_stacks, current, &hits, casualties.inner(), side) {
        #[cfg(feature = "trace")]
        crate::trace::emit(crate::trace::PlayEvent::CasualtyRejected {
            side: crate::trace::battle_side_name(side).into(),
            required_hits: hits.total(),
            error: format!("{err:?}"),
        });
        return Err(err);
    }
    remove_casualties(catalogs, board, battle, casualties, side)?;
    #[cfg(feature = "trace")]
    crate::trace::emit(crate::trace::PlayEvent::CasualtiesApplied {
        side: crate::trace::battle_side_name(side).into(),
        stacks: crate::trace::stack_list(casualties.inner()),
    });
    Ok(())
}

/// Validate and remove AAA-phase air casualties; clear defender hit bucket.
pub fn apply_aaa(
    catalogs: &Catalogs,
    board: &mut BoardPlacements,
    battle: &mut ActiveBattle,
    current: PowerId,
    battle_stacks: &[UnitStack],
    casualties: &ValidatedCasualties,
) -> Result<(), CombatError> {
    let hits = battle.defender_hits.clone();
    if let Err(err) = validate_aaa(catalogs, battle_stacks, current, &hits, casualties.inner()) {
        #[cfg(feature = "trace")]
        crate::trace::emit(crate::trace::PlayEvent::CasualtyRejected {
            side: "attacker".into(),
            required_hits: hits.total(),
            error: format!("{err:?}"),
        });
        return Err(err);
    }
    remove_casualties(catalogs, board, battle, casualties, BattleSide::Attacker)?;
    #[cfg(feature = "trace")]
    crate::trace::emit(crate::trace::PlayEvent::CasualtiesApplied {
        side: "attacker".into(),
        stacks: crate::trace::stack_list(casualties.inner()),
    });
    Ok(())
}

/// Validate casualties against `side`'s hit bucket and stage them on the active battle instead of
/// removing them from the board — the chosen units stay live participants until
/// [`resolve_staged_casualties`] is called. Clears `side`'s hit bucket, same as the immediate-removal
/// [`apply`] path.
///
/// Caller must ensure an active battle exists.
pub fn stage_casualties(
    catalogs: &Catalogs,
    battle: &mut ActiveBattle,
    current: PowerId,
    battle_stacks: &[UnitStack],
    casualties: &ValidatedCasualties,
    side: BattleSide,
) -> Result<(), CombatError> {
    let hits = match side {
        BattleSide::Attacker => battle.defender_hits.clone(),
        BattleSide::Defender => battle.attacker_hits.clone(),
    };
    if let Err(err) = validate(catalogs, battle_stacks, current, &hits, casualties.inner(), side) {
        #[cfg(feature = "trace")]
        crate::trace::emit(crate::trace::PlayEvent::CasualtyRejected {
            side: crate::trace::battle_side_name(side).into(),
            required_hits: hits.total(),
            error: format!("{err:?}"),
        });
        return Err(err);
    }

    battle.staged_casualties = casualties.clone().into_inner();
    match side {
        BattleSide::Attacker => battle.defender_hits.clear(),
        BattleSide::Defender => battle.attacker_hits.clear(),
    }
    #[cfg(feature = "trace")]
    crate::trace::emit(crate::trace::PlayEvent::CasualtiesApplied {
        side: crate::trace::battle_side_name(side).into(),
        stacks: crate::trace::stack_list(casualties.inner()),
    });
    Ok(())
}

/// Apply any casualties staged by [`stage_casualties`], removing them from the board. A no-op when
/// nothing is staged. Does not touch hit buckets — those belong to whichever roll is active when
/// this is called.
///
/// Caller must ensure an active battle exists.
pub fn resolve_staged_casualties(catalogs: &Catalogs, board: &mut BoardPlacements, battle: &mut ActiveBattle) -> Result<(), CombatError> {
    let territory = battle.territory;
    let staged = std::mem::take(&mut battle.staged_casualties);
    for (layer, stacks) in staged.into_iter_layers() {
        for stack in stacks.iter() {
            apply_casualty_in_active_battle_at_layer(catalogs, board, territory, layer, stack)?;
        }
    }
    Ok(())
}
