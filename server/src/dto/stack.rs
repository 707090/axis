use crate::catalog::TerritoryId;
use crate::openapi_gen;

/// Wire/history form of a single unit move.
///
/// The path includes origin and destination and must have at least two territories before
/// [`UnitMove::resolve`](crate::stack::UnitMove::resolve).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UnitMoveIds {
    /// Full route including origin and destination: `[start, …, end]`.
    pub path: Vec<TerritoryId>,
    pub stack: openapi_gen::UnitStack,
}

impl UnitMoveIds {
    pub fn new(
        path: impl IntoIterator<Item = impl Into<TerritoryId>>,
        stack: openapi_gen::UnitStack,
    ) -> Self {
        Self {
            path: path.into_iter().map(Into::into).collect(),
            stack,
        }
    }
}

/// Wire/history form of a movement phase payload.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UnitMovesIds {
    pub moves: Vec<UnitMoveIds>,
}

impl UnitMovesIds {
    pub fn new(moves: Vec<UnitMoveIds>) -> Self {
        Self { moves }
    }
}
