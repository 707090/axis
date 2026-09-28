use crate::domain::PendingBattle;
use crate::domain::catalog::TerritoryId;
use crate::domain::combat::BattleKind;

/// Build a [`PendingBattle`] for test assertions (wire encoding stays id-based).
pub fn pending_battle(territory: impl Into<TerritoryId>, kind: BattleKind) -> PendingBattle {
    PendingBattle::new(territory, kind)
}

/// Trivial pending battle for test assertions.
pub fn trivial_pending_battle(territory: impl Into<TerritoryId>, kind: BattleKind) -> PendingBattle {
    PendingBattle::trivial(territory, kind)
}
