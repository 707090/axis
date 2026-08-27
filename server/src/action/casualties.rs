use crate::combat::{
    BattleSide, CombatHits, aaa_can_fire, roll_aaa as combat_roll_aaa, roll_side,
    validate_attacker_casualties, validate_defender_casualties,
};
use crate::ruleset::Ruleset;
use crate::stack::{UnitStack, with_ability};
use crate::state::GameState;
use crate::unit::UnitAbilityName;

use super::error::NextPhaseError;

/// Validate attacker-side casualties against the given hits (AAA, attacker first-strike, decision).
pub fn validate_attacker(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    hits: &CombatHits,
    casualties: &[UnitStack<'_>],
) -> Result<(), NextPhaseError> {
    let battle = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    validate_attacker_casualties(
        ruleset,
        state.stacks_in(battle.territory),
        state.current_power,
        hits,
        casualties,
    )
}

/// Validate defender-side casualties against the given hits (defender first-strike, general).
pub fn validate_defender(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    hits: &CombatHits,
    casualties: &[UnitStack<'_>],
) -> Result<(), NextPhaseError> {
    let battle = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    validate_defender_casualties(
        ruleset,
        state.stacks_in(battle.territory),
        state.current_power,
        hits,
        casualties,
    )
}

/// Remove validated casualties and clear the corresponding hit bucket.
pub(crate) fn remove_casualties<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    casualties: &[UnitStack<'a>],
    clear_defender_hits: bool,
) -> Result<(), NextPhaseError> {
    let battle = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?;
    let territory = battle.territory;
    for stack in casualties {
        state.remove_matching(ruleset, territory, stack)?;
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
    ruleset: &Ruleset,
    casualties: &[UnitStack<'a>],
) -> Result<(), NextPhaseError> {
    let hits = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?
        .defender_hits
        .clone();
    validate_attacker(state, ruleset, &hits, casualties)?;
    remove_casualties(state, ruleset, casualties, true)
}

/// Validate and remove defender casualties; clear attacker hit bucket.
pub fn apply_defender<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    casualties: &[UnitStack<'a>],
) -> Result<(), NextPhaseError> {
    let hits = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?
        .attacker_hits
        .clone();
    validate_defender(state, ruleset, &hits, casualties)?;
    remove_casualties(state, ruleset, casualties, false)
}

/// Roll AAA opening fire if eligible. Returns `true` when the attacker must select casualties.
pub fn roll_aaa(state: &mut GameState<'_>) -> Result<bool, NextPhaseError> {
    let (territory, round) = {
        let battle = state
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        (battle.territory, battle.round)
    };
    let attacker = state.current_power;
    let empty: &[UnitStack<'_>] = &[];
    let stacks = state
        .stacks
        .get(&territory)
        .map(|s| s.as_slice())
        .unwrap_or(empty);
    if !aaa_can_fire(stacks, attacker, round) {
        return Ok(false);
    }
    let hits = combat_roll_aaa(stacks, &mut state.rng_seed, attacker);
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
    include: impl Fn(&UnitStack<'_>) -> bool,
) -> Result<(), NextPhaseError> {
    let territory = state
        .active_battle
        .as_ref()
        .ok_or(NextPhaseError::NoActiveBattle)?
        .territory;
    let rolling: Vec<_> = state
        .stacks_in(territory)
        .iter()
        .cloned()
        .filter(|s| include(s))
        .collect();
    let attacker_has_asw = state
        .stacks_in_side(territory, BattleSide::Attacker, state.current_power)
        .any(|s| with_ability(UnitAbilityName::AntiSubmarine)(s));
    let defender_has_asw = state
        .stacks_in_side(territory, BattleSide::Defender, state.current_power)
        .any(|s| with_ability(UnitAbilityName::AntiSubmarine)(s));
    let attacker_hits = roll_side(
        &rolling,
        &mut state.rng_seed,
        state.current_power,
        BattleSide::Attacker,
        attacker_has_asw,
    );
    let defender_hits = roll_side(
        &rolling,
        &mut state.rng_seed,
        state.current_power,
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
