use crate::domain::stack::UnitMoves;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CombatMoveOrders<'a> {
    pub assault: UnitMoves<'a>,
    pub strategic_bombing: UnitMoves<'a>,
}

impl<'a> CombatMoveOrders<'a> {
    pub fn new(assault: UnitMoves<'a>, strategic_bombing: UnitMoves<'a>) -> Self {
        Self {
            assault,
            strategic_bombing,
        }
    }
}
