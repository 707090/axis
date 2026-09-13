use crate::domain::catalog::TerritoryDef;
use crate::domain::stack::{UnitMoves, UnitStack};

/// A shore-bombardment commitment, declared during Combat Move alongside the amphibious assault
/// it supports: `stack`'s ships (present in `sea`) will bombard `land` if `sea` ends up
/// uncontested this turn. Each ship is claimed by exactly one commitment, so it can support only
/// one assault — see `crate::action::movement::commit_bombard_commitments`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BombardCommitment<'a> {
    pub sea: TerritoryDef<'a>,
    pub land: TerritoryDef<'a>,
    pub stack: UnitStack<'a>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CombatMoveOrders<'a> {
    pub assault: UnitMoves<'a>,
    pub strategic_bombing: UnitMoves<'a>,
    pub bombard: Vec<BombardCommitment<'a>>,
}

impl<'a> CombatMoveOrders<'a> {
    pub fn new(assault: UnitMoves<'a>, strategic_bombing: UnitMoves<'a>, bombard: Vec<BombardCommitment<'a>>) -> Self {
        Self {
            assault,
            strategic_bombing,
            bombard,
        }
    }
}
