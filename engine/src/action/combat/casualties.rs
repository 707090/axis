use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::catalog::PowerDef;
use crate::domain::combat::{
    BattleSide, CombatHits, consume_casualty_intent, eligible_casualties, roll_aaa as combat_roll_aaa, roll_side, validate_aaa_casualties, validate_casualties,
};
use crate::domain::stack::{LayeredUnitStacks, UnitPred, UnitStack, UnitStackSlice, UnitStacks};
use crate::domain::state::GameState;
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

/// Apply validated casualties (damage or destroy) and clear hits scored against `side`.
pub(crate) fn remove_casualties<'a>(state: &mut GameState<'a>, casualties: &LayeredUnitStacks<'a>, side: BattleSide) -> Result<(), CombatError> {
    for (layer, stacks) in casualties.iter() {
        for stack in stacks.iter() {
            state.apply_casualty_in_active_battle_at_layer(*layer, stack)?;
        }
    }
    if let Some(battle) = state.active_battle.as_mut() {
        match side {
            BattleSide::Attacker => battle.defender_hits.clear(),
            BattleSide::Defender => battle.attacker_hits.clear(),
        }
    }
    Ok(())
}

/// Validate and remove casualties for `side`; clear that side's hit bucket.
///
/// Caller must ensure an active battle exists.
pub fn apply<'a>(state: &mut GameState<'a>, battle_stacks: &[UnitStack<'a>], casualties: &LayeredUnitStacks<'a>, side: BattleSide) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().expect("apply requires active battle");
    let hits = match side {
        BattleSide::Attacker => battle.defender_hits.clone(),
        BattleSide::Defender => battle.attacker_hits.clone(),
    };
    let flat = casualties.flattened();
    validate(battle_stacks, state.current_power(), &hits, &flat, side)?;
    remove_casualties(state, casualties, side)
}

/// Validate and remove AAA-phase air casualties; clear defender hit bucket.
pub fn apply_aaa<'a>(state: &mut GameState<'a>, battle_stacks: &[UnitStack<'a>], casualties: &LayeredUnitStacks<'a>) -> Result<(), CombatError> {
    let hits = state.active_battle.as_ref().expect("apply_aaa requires active battle").defender_hits.clone();
    let flat = casualties.flattened();
    validate_aaa(battle_stacks, state.current_power(), &hits, &flat)?;
    remove_casualties(state, casualties, BattleSide::Attacker)
}

/// Validate casualties against `side`'s hit bucket and stage them on the active battle instead of
/// removing them from the board — the chosen units stay live participants until
/// [`resolve_staged_casualties`] is called. Clears `side`'s hit bucket, same as the immediate-removal
/// [`apply`] path.
///
/// Caller must ensure an active battle exists.
pub fn stage_casualties<'a>(
    state: &mut GameState<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &LayeredUnitStacks<'a>,
    side: BattleSide,
) -> Result<(), CombatError> {
    let battle = state.active_battle.as_ref().expect("stage_casualties requires active battle");
    let hits = match side {
        BattleSide::Attacker => battle.defender_hits.clone(),
        BattleSide::Defender => battle.attacker_hits.clone(),
    };
    let flat = casualties.flattened();
    validate(battle_stacks, state.current_power(), &hits, &flat, side)?;

    let battle = state.active_battle.as_mut().expect("stage_casualties requires active battle");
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
///
/// Caller must ensure an active battle exists.
pub fn resolve_staged_casualties<'a>(state: &mut GameState<'a>) -> Result<(), CombatError> {
    let battle = state.active_battle.as_mut().expect("resolve_staged_casualties requires active battle");
    let staged = std::mem::take(&mut battle.staged_casualties);
    for (layer, stacks) in staged.into_iter_layers() {
        for stack in stacks.iter() {
            state.apply_casualty_in_active_battle_at_layer(layer, stack)?;
        }
    }
    Ok(())
}

/// Roll AAA opening fire if eligible. Returns `true` when the attacker must select casualties.
///
/// Caller must ensure an active battle exists.
pub fn roll_aaa(state: &mut GameState<'_>, battle_stacks: &[UnitStack<'_>], rng: &mut dyn CombatRng) -> Result<bool, CombatError> {
    let attacker = state.current_power();
    let seed = rng.begin_batch();
    let hits = combat_roll_aaa(battle_stacks, rng, attacker);
    let has_hits = !hits.is_empty();
    let battle = state.active_battle.as_mut().expect("roll_aaa requires active battle");
    battle.roll_seed = Some(seed);
    battle.defender_hits = hits;
    Ok(has_hits)
}

/// Roll attacker and defender hits for stacks matching `include`, storing results on the active battle.
///
/// Caller must ensure an active battle exists.
///
/// Both sides fire inside one batch: the defender's return fire is simultaneous, so it must not be
/// separately predictable from the attacker's.
pub fn roll_and_store_hits(
    state: &mut GameState<'_>,
    battle_stacks: &[UnitStack<'_>],
    include: impl UnitPred,
    rng: &mut dyn CombatRng,
) -> Result<(), CombatError> {
    let rolling: Vec<_> = battle_stacks.filter_units(include).cloned().collect();
    let current_power = state.current_power();
    let seed = rng.begin_batch();
    let attacker_hits = roll_side(&rolling, rng, current_power, BattleSide::Attacker);
    let defender_hits = roll_side(&rolling, rng, current_power, BattleSide::Defender);
    let battle = state.active_battle.as_mut().expect("roll_and_store_hits requires active battle");
    battle.roll_seed = Some(seed);
    battle.attacker_hits = attacker_hits;
    battle.defender_hits = defender_hits;
    Ok(())
}
