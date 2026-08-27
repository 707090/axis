//! Noncombat-move phase: payload is [`UnitMoves`]; shared with combat via [`super::movement`].

use crate::ruleset::Ruleset;
use crate::stack::UnitMoves;
use crate::state::GameState;

use super::error::NextPhaseError;
use super::movement;

pub fn validate(
    state: &GameState<'_>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'_>,
) -> Result<(), NextPhaseError> {
    movement::validate(state, ruleset, movement)
}

pub fn apply<'a>(
    state: &mut GameState<'a>,
    ruleset: &Ruleset,
    movement: &UnitMoves<'a>,
) -> Result<(), NextPhaseError> {
    movement::apply(state, ruleset, movement)
}
