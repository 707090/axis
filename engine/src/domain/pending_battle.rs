use super::board::BoardTopology;
use super::state::GameState;
use crate::action::BattleKind;
use crate::action::CombatError;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::catalog::TerritoryId;
use crate::domain::stack::{BattleSide, BoardLayer, UnitStackSlice};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PendingBattle {
    pub territory: TerritoryId,
    pub kind: BattleKind,
}

impl PartialOrd for PendingBattle {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PendingBattle {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.kind.cmp(&other.kind).then(self.territory.cmp(&other.territory))
    }
}

impl PendingBattle {
    pub fn new(territory: impl Into<TerritoryId>, kind: BattleKind) -> Self {
        Self {
            territory: territory.into(),
            kind,
        }
    }
}

impl<'a> GameState<'a> {
    /// Pending battles for the current power, ordered by [`BattleKind`] resolve priority
    /// (then territory id).
    ///
    /// An amphibious assault is exposed as a single `PendingBattle` keyed by the
    /// **land** territory, not the invading sea zone(s) — selecting it resolves the
    /// whole sequence (see `attempt_resolve_combat`/`end_battle`). A sea zone that's
    /// invading some land is subsumed into that land's entry rather than listed on
    /// its own.
    pub fn pending_battles(&self, board: &BoardTopology<'a>) -> Vec<PendingBattle> {
        let mut battles = Vec::new();
        for (territory, stacks) in self.board.layer(BoardLayer::StructureAirspace).iter() {
            if stacks.filter_units(BattleSide::attacking(self.current_power)).has_any() {
                battles.push(PendingBattle::new(territory.id, BattleKind::StrategicBombing));
            }
        }
        let mut seen_land_or_sea = std::collections::BTreeSet::new();
        for layer in [BoardLayer::Default, BoardLayer::Beaches] {
            for (territory, _) in self.board.layer(layer).iter() {
                if !seen_land_or_sea.insert(territory.id) {
                    continue;
                }
                // Skip sea zones that are part of an amphibious assault (they'll be resolved as part of the land battle).
                if territory.kind == TerritoryKind::Sea && self.is_amphibious_assault_sea_zone(&territory) {
                    continue;
                }
                if territory.kind == TerritoryKind::Land && self.was_amphibious_assault_target(&territory, board) {
                    if self.next_amphibious_step(*territory, board).is_some() {
                        battles.push(PendingBattle::new(territory.id, BattleKind::Amphibious));
                    }
                } else if self.is_contested(territory.id) {
                    battles.push(PendingBattle::new(territory.id, BattleKind::Regular));
                }
            }
        }
        battles.sort();
        battles
    }

    /// Pending battles that may be resolved now (same membership set action validation uses).
    pub fn resolvable_battles(&self, board: &BoardTopology<'a>) -> Vec<PendingBattle> {
        let pending = self.pending_battles(board);
        let Some(current_kind) = pending.iter().min().map(|battle| battle.kind) else {
            return Vec::new();
        };
        pending.iter().copied().filter(|battle| battle.kind == current_kind).collect()
    }
}

pub fn check_battle_order(pending: &[PendingBattle], chosen: &PendingBattle) -> Result<(), CombatError> {
    let Some(required) = pending.iter().min().map(|battle| battle.kind) else {
        return Ok(());
    };
    if chosen.kind == required {
        return Ok(());
    }
    Err(CombatError::MustResolveFirst {
        territory: chosen.territory,
        kind: chosen.kind,
        required,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{BattleKind, CombatError, NextPhaseError};
    use crate::domain::catalog::TerritoryId;

    #[test]
    fn pending_battle_ord_is_kind_then_territory() {
        let mut battles = vec![
            PendingBattle::new(1u16, BattleKind::Regular),
            PendingBattle::new(0u16, BattleKind::Regular),
            PendingBattle::new(2u16, BattleKind::Amphibious),
            PendingBattle::new(1u16, BattleKind::StrategicBombing),
        ];
        battles.sort();
        assert_eq!(
            battles,
            vec![
                PendingBattle::new(1u16, BattleKind::StrategicBombing),
                PendingBattle::new(2u16, BattleKind::Amphibious),
                PendingBattle::new(0u16, BattleKind::Regular),
                PendingBattle::new(1u16, BattleKind::Regular),
            ]
        );
    }

    #[test]
    fn sbr_must_resolve_before_amphibious_and_regular() {
        let pending = vec![
            PendingBattle::new(2u16, BattleKind::Regular),
            PendingBattle::new(1u16, BattleKind::Amphibious),
            PendingBattle::new(0u16, BattleKind::StrategicBombing),
        ];
        assert!(check_battle_order(&pending, &pending[2]).is_ok());
        assert_eq!(
            check_battle_order(&pending, &pending[1]).unwrap_err(),
            CombatError::MustResolveFirst {
                territory: TerritoryId::new(1),
                kind: BattleKind::Amphibious,
                required: BattleKind::StrategicBombing,
            }
        );
        assert_eq!(
            check_battle_order(&pending, &pending[0]).unwrap_err(),
            CombatError::MustResolveFirst {
                territory: TerritoryId::new(2),
                kind: BattleKind::Regular,
                required: BattleKind::StrategicBombing,
            }
        );
    }

    #[test]
    fn amphibious_must_resolve_before_regular_when_no_sbr_pending() {
        let pending = vec![PendingBattle::new(1u16, BattleKind::Amphibious), PendingBattle::new(2u16, BattleKind::Regular)];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
        assert_eq!(
            check_battle_order(&pending, &pending[1]).unwrap_err(),
            CombatError::MustResolveFirst {
                territory: TerritoryId::new(2),
                kind: BattleKind::Regular,
                required: BattleKind::Amphibious,
            }
        );
    }

    #[test]
    fn regular_allowed_when_no_sbr_or_amphibious_pending() {
        let pending = vec![PendingBattle::new(1u16, BattleKind::Regular)];
        assert!(check_battle_order(&pending, &pending[0]).is_ok());
    }

    #[test]
    fn maps_to_next_phase_error() {
        let err = NextPhaseError::from(CombatError::NotContested(TerritoryId::new(0)));
        assert!(matches!(err, NextPhaseError::Combat(CombatError::NotContested(_))));
    }
}
