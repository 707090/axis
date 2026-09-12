use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::board_layer::{BoardLayer, BoardPlacements};
use crate::domain::catalog::{PowerDef, TerritoryDef};
use crate::domain::combat::{
    ActiveBattle, BattleSide, CombatHits, consume_casualty_intent, eligible_casualties, roll_aaa as combat_roll_aaa, roll_side, validate_aaa_casualties,
    validate_casualties,
};
use crate::domain::stack::{LayeredUnitStacks, UnitPred, UnitStack, UnitStackSlice, UnitStacks};
use crate::random::CombatRng;

use super::CombatError;

/// Last-casualty units may not be removed while other eligible units remain.
///
/// Damaging a sustain unit leaves it on the board (damaged), so it still blocks transport casualties.
fn validate_last_casualties_last<'a>(eligible: &[UnitStack<'a>], casualties: &[UnitStack<'a>]) -> Result<(), CombatError> {
    if !casualties.iter().any(|stack| stack.unit.has_ability(UnitAbilityTag::LastCasualty)) {
        return Ok(());
    }

    let mut remaining = UnitStacks::from_vec(eligible.to_vec());
    for stack in casualties {
        consume_casualty_intent(&mut remaining, stack)?;
    }

    if remaining.iter().any(|stack| !stack.unit.has_ability(UnitAbilityTag::LastCasualty)) {
        return Err(CombatError::TransportBeforeWarship);
    }
    Ok(())
}

/// Validate casualties for `side` against the given hits (first-strike, general combat).
pub fn validate(
    stacks: &[UnitStack<'_>],
    attacker: PowerDef<'_>,
    hits: &CombatHits,
    casualties: &[UnitStack<'_>],
    side: BattleSide,
) -> Result<(), CombatError> {
    validate_casualties(stacks, attacker, hits, casualties, side, None)?;
    let eligible: Vec<_> = eligible_casualties(stacks, side.relative_to(attacker)).iter().cloned().collect();
    validate_last_casualties_last(&eligible, casualties)
}

/// Validate AAA-phase attacker casualties (air units only).
pub fn validate_aaa(stacks: &[UnitStack<'_>], current_power: PowerDef<'_>, hits: &CombatHits, casualties: &[UnitStack<'_>]) -> Result<(), CombatError> {
    validate_aaa_casualties(stacks, current_power, hits, casualties)?;
    let eligible: Vec<_> = eligible_casualties(stacks, BattleSide::attacking(current_power))
        .iter()
        .filter(|stack| stack.unit.domain == crate::domain::api::openapi_gen::UnitDomain::Air)
        .cloned()
        .collect();
    validate_last_casualties_last(&eligible, casualties)
}

/// Apply one casualty stack: damage sustain units or destroy.
fn apply_casualty_at_layer<'a>(
    board: &mut BoardPlacements<'a>,
    layer: BoardLayer,
    territory: TerritoryDef<'a>,
    casualty: &UnitStack<'a>,
) -> Result<(), CombatError> {
    let territory_id = territory.id;
    let Some(stacks) = board.layer_mut(layer).get_mut(&territory_id) else {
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
        board.layer_mut(layer).remove(&territory_id);
    }
    Ok(())
}

/// Apply validated casualties (damage or destroy) and clear hits scored against `side`.
pub(crate) fn remove_casualties<'a>(
    board: &mut BoardPlacements<'a>,
    battle: &mut ActiveBattle<'a>,
    casualties: &LayeredUnitStacks<'a>,
    side: BattleSide,
) -> Result<(), CombatError> {
    for (layer, stacks) in casualties.iter() {
        for stack in stacks.iter() {
            apply_casualty_at_layer(board, *layer, battle.territory, stack)?;
        }
    }
    match side {
        BattleSide::Attacker => battle.defender_hits.clear(),
        BattleSide::Defender => battle.attacker_hits.clear(),
    }
    Ok(())
}

/// Validate and remove casualties for `side`; clear that side's hit bucket.
pub fn apply<'a>(
    board: &mut BoardPlacements<'a>,
    battle: &mut ActiveBattle<'a>,
    current_power: PowerDef<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &LayeredUnitStacks<'a>,
    side: BattleSide,
) -> Result<(), CombatError> {
    let hits = match side {
        BattleSide::Attacker => battle.defender_hits.clone(),
        BattleSide::Defender => battle.attacker_hits.clone(),
    };
    let flat = casualties.flattened();
    validate(battle_stacks, current_power, &hits, &flat, side)?;
    remove_casualties(board, battle, casualties, side)
}

/// Validate and remove AAA-phase air casualties; clear defender hit bucket.
pub fn apply_aaa<'a>(
    board: &mut BoardPlacements<'a>,
    battle: &mut ActiveBattle<'a>,
    current_power: PowerDef<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &LayeredUnitStacks<'a>,
) -> Result<(), CombatError> {
    let hits = battle.defender_hits.clone();
    let flat = casualties.flattened();
    validate_aaa(battle_stacks, current_power, &hits, &flat)?;
    remove_casualties(board, battle, casualties, BattleSide::Attacker)
}

/// Validate casualties against `side`'s hit bucket and stage them on the active battle instead of
/// removing them from the board — the chosen units stay live participants until
/// [`resolve_staged_casualties`] is called. Clears `side`'s hit bucket, same as the immediate-removal
/// [`apply`] path.
pub fn stage_casualties<'a>(
    battle: &mut ActiveBattle<'a>,
    current_power: PowerDef<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &LayeredUnitStacks<'a>,
    side: BattleSide,
) -> Result<(), CombatError> {
    let hits = match side {
        BattleSide::Attacker => battle.defender_hits.clone(),
        BattleSide::Defender => battle.attacker_hits.clone(),
    };
    let flat = casualties.flattened();
    validate(battle_stacks, current_power, &hits, &flat, side)?;

    battle.staged_casualties = casualties.clone();
    match side {
        BattleSide::Attacker => battle.defender_hits.clear(),
        BattleSide::Defender => battle.attacker_hits.clear(),
    }
    Ok(())
}

/// Apply any casualties staged by [`stage_casualties`], removing them from the board. A no-op when
/// nothing is staged. Does not touch hit buckets — those belong to whichever roll is active when
/// this is called.
pub fn resolve_staged_casualties<'a>(board: &mut BoardPlacements<'a>, battle: &mut ActiveBattle<'a>) -> Result<(), CombatError> {
    let staged = std::mem::take(&mut battle.staged_casualties);
    for (layer, stacks) in staged.into_iter_layers() {
        for stack in stacks.iter() {
            apply_casualty_at_layer(board, layer, battle.territory, stack)?;
        }
    }
    Ok(())
}

/// Roll AAA opening fire if eligible. Returns `true` when the attacker must select casualties.
pub fn roll_aaa(battle: &mut ActiveBattle<'_>, attacker: PowerDef<'_>, battle_stacks: &[UnitStack<'_>], rng: &mut dyn CombatRng) -> Result<bool, CombatError> {
    let seed = rng.begin_batch();
    let hits = combat_roll_aaa(battle_stacks, rng, attacker);
    let has_hits = !hits.is_empty();
    battle.roll_seed = Some(seed);
    battle.defender_hits = hits;
    Ok(has_hits)
}

/// Roll attacker and defender hits for stacks matching `include`, storing results on the active battle.
///
/// Both sides fire inside one batch: the defender's return fire is simultaneous, so it must not be
/// separately predictable from the attacker's.
pub fn roll_and_store_hits(
    battle: &mut ActiveBattle<'_>,
    current_power: PowerDef<'_>,
    battle_stacks: &[UnitStack<'_>],
    include: impl UnitPred,
    rng: &mut dyn CombatRng,
) -> Result<(), CombatError> {
    let rolling: Vec<_> = battle_stacks.filter_units(include).cloned().collect();
    let seed = rng.begin_batch();
    let attacker_hits = roll_side(&rolling, rng, current_power, BattleSide::Attacker);
    let defender_hits = roll_side(&rolling, rng, current_power, BattleSide::Defender);
    battle.roll_seed = Some(seed);
    battle.attacker_hits = attacker_hits;
    battle.defender_hits = defender_hits;
    Ok(())
}
