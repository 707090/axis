//! Combat-move phase: payload is [`UnitMovement`]; shared with noncombat via [`super::movement`].

use crate::ruleset::Ruleset;
use crate::stack::UnitMovement;
use crate::state::GameState;

use super::error::NextPhaseError;
use super::movement;

pub fn validate(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    movement: &UnitMovement<'_>,
) -> Result<(), NextPhaseError> {
    // TODO: this should also validate that each movement is valid for combat move. Combat moves are only valid if the units are moving into a newly contested territory or if a submarine is escaping a zone that would cause a battle if it stayed. AAA guns are also not allowed to move in combat move, only noncombat.
    movement::validate(state, ruleset, movement)
}

pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    movement: &UnitMovement<'a>,
) -> Result<(), NextPhaseError> {
    movement::apply(state, ruleset, movement)
}
