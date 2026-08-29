use crate::domain::api::openapi_gen::UnitAbilityTag;
use crate::domain::catalog::PowerDef;
use crate::domain::combat::{
    BattleSide, CombatHits, aaa_can_fire, eligible_casualties, roll_aaa as combat_roll_aaa,
    roll_side, validate_attacker_casualties, validate_defender_casualties,
};
use crate::domain::stack::{UnitStack, UnitStacks, with_ability};
use crate::domain::state::GameState;

use super::error::NextPhaseError;

/// Last-casualty units may not be removed while other eligible units remain.
fn validate_last_casualties_last<'a>(
    eligible: &[UnitStack<'a>],
    casualties: &[UnitStack<'a>],
) -> Result<(), NextPhaseError> {
    if !casualties
        .iter()
        .any(|stack| stack.unit.has_ability(UnitAbilityTag::LastCasualty))
    {
        return Ok(());
    }

    let mut remaining = UnitStacks::from_vec(eligible.to_vec());
    for stack in casualties {
        remaining
            .take_unit(stack)
            .map_err(|_| NextPhaseError::BadCasualties)?;
    }

    if remaining
        .iter()
        .any(|stack| !stack.unit.has_ability(UnitAbilityTag::LastCasualty))
    {
        return Err(NextPhaseError::TransportBeforeWarship);
    }
    Ok(())
}

/// Validate attacker-side casualties against the given hits (AAA, attacker first-strike, decision).
pub fn validate_attacker(
    stacks: &[UnitStack<'_>],
    current_power: PowerDef<'_>,
    hits: &CombatHits,
    casualties: &[UnitStack<'_>],
) -> Result<(), NextPhaseError> {
    validate_attacker_casualties(stacks, current_power, hits, casualties)?;
    let eligible: Vec<_> = eligible_casualties(stacks, current_power, BattleSide::Attacker)
        .iter()
        .cloned()
        .collect();
    validate_last_casualties_last(&eligible, casualties)
}

/// Validate defender-side casualties against the given hits (defender first-strike, general).
pub fn validate_defender(
    stacks: &[UnitStack<'_>],
    current_power: PowerDef<'_>,
    hits: &CombatHits,
    casualties: &[UnitStack<'_>],
) -> Result<(), NextPhaseError> {
    validate_defender_casualties(stacks, current_power, hits, casualties)?;
    let eligible: Vec<_> = eligible_casualties(stacks, current_power, BattleSide::Defender)
        .iter()
        .cloned()
        .collect();
    validate_last_casualties_last(&eligible, casualties)
}

/// Remove validated casualties and clear the corresponding hit bucket.
pub(crate) fn remove_casualties<'a>(
    state: &mut GameState<'a>,
    casualties: &[UnitStack<'a>],
    clear_defender_hits: bool,
) -> Result<(), NextPhaseError> {
    for stack in casualties {
        state.remove_matching_in_active_battle(stack)?;
    }
    if let Some(battle) = state.active_battle.as_mut() {
        if clear_defender_hits {
            battle.defender_hits.clear();
        } else {
            battle.attacker_hits.clear();
        }
    }
    Ok(())
}

/// Validate and remove attacker casualties; clear defender hit bucket.
pub fn apply_attacker<'a>(
    state: &mut GameState<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &[UnitStack<'a>],
) -> Result<(), NextPhaseError> {
    let hits = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?
        .defender_hits
        .clone();
    validate_attacker(battle_stacks, state.current_power(), &hits, casualties)?;
    remove_casualties(state, casualties, true)
}

/// Validate and remove defender casualties; clear attacker hit bucket.
pub fn apply_defender<'a>(
    state: &mut GameState<'a>,
    battle_stacks: &[UnitStack<'a>],
    casualties: &[UnitStack<'a>],
) -> Result<(), NextPhaseError> {
    let hits = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?
        .attacker_hits
        .clone();
    validate_defender(battle_stacks, state.current_power(), &hits, casualties)?;
    remove_casualties(state, casualties, false)
}

/// Roll AAA opening fire if eligible. Returns `true` when the attacker must select casualties.
pub fn roll_aaa(
    state: &mut GameState<'_>,
    battle_stacks: &[UnitStack<'_>],
) -> Result<bool, NextPhaseError> {
    let round = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?
        .round;
    let attacker = state.current_power();
    if !aaa_can_fire(battle_stacks, attacker, round) {
        return Ok(false);
    }
    let hits = combat_roll_aaa(battle_stacks, &mut state.rng_seed, attacker);
    let has_hits = !hits.is_empty();
    state
        .active_battle
        .as_mut()
        .ok_or(NextPhaseError::NoActiveBattle)?
        .defender_hits = hits;
    Ok(has_hits)
}

/// Roll attacker and defender hits for stacks matching `include`, storing results on the active battle.
pub fn roll_and_store_hits(
    state: &mut GameState<'_>,
    battle_stacks: &[UnitStack<'_>],
    include: impl Fn(&UnitStack<'_>) -> bool,
) -> Result<(), NextPhaseError> {
    let rolling: Vec<_> = battle_stacks
        .iter()
        .cloned()
        .filter(|s| include(s))
        .collect();
    let current_power = state.current_power();
    let attacker_has_asw = BattleSide::Attacker
        .stacks_for_side(battle_stacks, current_power)
        .any(|s| with_ability(UnitAbilityTag::AntiSubmarine)(s));
    let defender_has_asw = BattleSide::Defender
        .stacks_for_side(battle_stacks, current_power)
        .any(|s| with_ability(UnitAbilityTag::AntiSubmarine)(s));
    let attacker_hits = roll_side(
        &rolling,
        &mut state.rng_seed,
        current_power,
        BattleSide::Attacker,
        attacker_has_asw,
    );
    let defender_hits = roll_side(
        &rolling,
        &mut state.rng_seed,
        current_power,
        BattleSide::Defender,
        defender_has_asw,
    );
    let battle = state
        .active_battle
        .as_mut()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    battle.attacker_hits = attacker_hits;
    battle.defender_hits = defender_hits;
    Ok(())
}
