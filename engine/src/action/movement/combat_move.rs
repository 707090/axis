use std::collections::BTreeSet;

use crate::domain::catalog::Territory;
use crate::domain::stack::{UnitMoves, UnitStack};

/// Ships selected to bombard `land` from `sea` during amphibious Conduct Combat.
///
/// Targeting is not announced during Combat Move. This type is the body of
/// [`crate::action::PhaseAction::SelectBombardment`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BombardSelection {
    pub sea: Territory,
    pub land: Territory,
    pub stack: UnitStack,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CombatMoveOrders {
    /// Assault and strategic-bombing paths; distinguished by each move's `destination_layer`.
    pub moves: UnitMoves,
    /// Territories opted out of Passive-only combat this Combat Move (default engage).
    pub disengaged_territories: BTreeSet<Territory>,
}

impl CombatMoveOrders {
    pub fn new(moves: UnitMoves, disengaged_territories: BTreeSet<Territory>) -> Self {
        Self { moves, disengaged_territories }
    }
}
