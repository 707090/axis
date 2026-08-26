//! Noncombat-move phase: payload is [`UnitMovement`]; shared with combat via [`super::movement`].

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
    movement::validate(state, ruleset, movement)
}

pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    movement: &UnitMovement<'a>,
) -> Result<(), NextPhaseError> {
    movement::apply(state, ruleset, movement)
}
