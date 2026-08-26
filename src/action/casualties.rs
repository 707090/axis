use crate::combat::{
    validate_attacker_casualties, validate_defender_casualties, CombatHits,
};
use crate::ruleset::Ruleset;
use crate::stack::UnitStack;
use crate::state::GameState;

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
    state.remove_casualties(ruleset, casualties, true)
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
    state.remove_casualties(ruleset, casualties, false)
}
