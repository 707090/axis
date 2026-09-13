use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::catalog::PowerDef;
use crate::domain::combat::{BattleSide, CombatHits, consume_casualty_intent, eligible_casualties, validate_aaa_casualties, validate_casualties};
use crate::domain::stack::{LayeredUnitStacks, UnitStack, UnitStacks};
use crate::domain::state::GameState;

use crate::domain::combat::CombatError;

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
