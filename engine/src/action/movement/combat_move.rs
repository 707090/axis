use crate::domain::catalog::TerritoryDef;
use crate::domain::stack::{UnitMoves, UnitStack};

/// Ships selected to bombard `land` from `sea` during amphibious Conduct Combat.
///
/// Targeting is not announced during Combat Move. This type is the body of
/// [`crate::action::PhaseAction::SelectBombardment`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BombardSelection<'a> {
    pub sea: TerritoryDef<'a>,
    pub land: TerritoryDef<'a>,
    pub stack: UnitStack<'a>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CombatMoveOrders<'a> {
    pub assault: UnitMoves<'a>,
    pub strategic_bombing: UnitMoves<'a>,
    /// Territories opted out of Passive-only combat this Combat Move (default engage).
    pub disengaged_territories: Vec<TerritoryDef<'a>>,
}

impl<'a> CombatMoveOrders<'a> {
    pub fn new(assault: UnitMoves<'a>, strategic_bombing: UnitMoves<'a>) -> Self {
        Self {
            assault,
            strategic_bombing,
            disengaged_territories: Vec::new(),
        }
    }

    pub fn with_disengaged(mut self, disengaged_territories: Vec<TerritoryDef<'a>>) -> Self {
        self.disengaged_territories = disengaged_territories;
        self
    }
}
