use super::board::BoardTopology;
use super::catalog::{TerritoryDef, TerritoryId};
use super::state::GameState;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::stack::{BattleSide, BoardLayer, UnitStackSlice};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PendingBattle {
    pub territory: TerritoryId,
    pub kind: BattleKind,
    /// No dice / casualty UI — empty or AAA-only land takeover, transport-only sea, or
    /// amphibious with clear seas and trivial land. Engine auto-resolves when resolvable.
    pub trivial: bool,
}

impl PartialOrd for PendingBattle {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PendingBattle {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Ordering is kind-then-territory only; `trivial` does not affect battle order.
        self.kind.cmp(&other.kind).then(self.territory.cmp(&other.territory))
    }
}

impl PendingBattle {
    pub fn new(territory: impl Into<TerritoryId>, kind: BattleKind) -> Self {
        Self {
            territory: territory.into(),
            kind,
            trivial: false,
        }
    }

    pub fn trivial(territory: impl Into<TerritoryId>, kind: BattleKind) -> Self {
        Self {
            territory: territory.into(),
            kind,
            trivial: true,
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
    ///
    /// Includes trivial takeovers/sinks (empty or AAA-only land, transport-only seas)
    /// so Conduct Combat still captures/sinks even when no dice are rolled.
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
                seen_land_or_sea.insert(territory.id);
            }
        }
        // Announced unload lands may be empty on the board until beaches materialize.
        seen_land_or_sea.extend(self.turn_history.combat_unload_lands());
        for territory_id in seen_land_or_sea {
            let territory = board.territory(territory_id);
            // Skip sea zones that are part of an amphibious assault (they'll be resolved as part of the land battle).
            if territory.kind == TerritoryKind::Sea && self.is_amphibious_assault_sea_zone(&territory) {
                continue;
            }
            if territory.kind == TerritoryKind::Land && self.was_amphibious_assault_target(&territory, board) {
                if self.next_amphibious_step(territory, board).is_some() {
                    let trivial = self.is_trivial_amphibious(territory, board);
                    battles.push(if trivial {
                        PendingBattle::trivial(territory.id, BattleKind::Amphibious)
                    } else {
                        PendingBattle::new(territory.id, BattleKind::Amphibious)
                    });
                }
            } else if self.is_battle_contested(territory.id) {
                let trivial = self.is_trivial_regular(territory);
                battles.push(if trivial {
                    PendingBattle::trivial(territory.id, BattleKind::Regular)
                } else {
                    PendingBattle::new(territory.id, BattleKind::Regular)
                });
            } else if self.is_trivial_land_takeover(territory) {
                battles.push(PendingBattle::trivial(territory.id, BattleKind::Regular));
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

    /// Hostile land with attacking land units and no real fight (empty or AAA-only, no air).
    pub(crate) fn is_trivial_land_takeover(&self, territory: TerritoryDef<'a>) -> bool {
        territory.kind == TerritoryKind::Land && self.is_territory_hostile(territory, self.current_power) && self.land_step_is_trivial(territory.id)
    }

    /// Regular pending battle with no dice: trivial land takeover, or transport-only sea sink.
    pub(crate) fn is_trivial_regular(&self, territory: TerritoryDef<'a>) -> bool {
        match territory.kind {
            TerritoryKind::Land => self.is_trivial_land_takeover(territory),
            TerritoryKind::Sea => self.is_trivial_transport_only_sea(territory.id),
        }
    }

    /// Amphibious is trivial only when no sea combat remains and the land step is trivial
    /// (including when attacking land is still deferred cargo that would beach into empty/AAA-only).
    pub(crate) fn is_trivial_amphibious(&self, land: TerritoryDef<'a>, board: &BoardTopology<'a>) -> bool {
        self.next_contested_invading_sea(&land, board).is_none() && (self.land_step_is_trivial(land.id) || self.deferred_land_step_would_be_trivial(land.id))
    }

    /// Attacking land present, and defenders empty or AAA-only that cannot fire.
    fn land_step_is_trivial(&self, territory: TerritoryId) -> bool {
        let stacks = self.board.fighting_stacks_at(territory);
        let attacker = self.current_power;
        if !stacks.filter_units(BattleSide::attacking(attacker) & UnitDomain::Land).has_any() {
            return false;
        }
        self.defenders_are_trivial_for_land_step(&stacks)
    }

    /// Deferred unload cargo would supply attacking land into an otherwise trivial land step.
    fn deferred_land_step_would_be_trivial(&self, territory: TerritoryId) -> bool {
        if !self.has_deferred_amphibious_unload(territory) {
            return false;
        }
        let stacks = self.board.fighting_stacks_at(territory);
        self.defenders_are_trivial_for_land_step(&stacks)
    }

    fn defenders_are_trivial_for_land_step(&self, stacks: &[crate::domain::stack::UnitStack<'a>]) -> bool {
        let attacker = self.current_power;
        let defenders: Vec<_> = stacks.filter_units(BattleSide::defending(attacker)).cloned().collect();
        if defenders.is_empty() {
            return true;
        }
        // Identifying AAA-only defenders via UnitAbilityTag::AntiAircraft (and "cannot fire" as
        // no attacking air) is 1942 rules overfitting — prefer an edition-generic model later.
        let all_aaa = defenders.iter().all(|s| s.unit.has_ability(UnitAbilityTag::AntiAircraft));
        all_aaa && !stacks.filter_units(attacker & UnitDomain::Air).has_any()
    }

    /// Warships present against defenders that are all transports (Passive + cargo).
    fn is_trivial_transport_only_sea(&self, territory: TerritoryId) -> bool {
        let stacks = self.board.stacks_in(territory);
        let attacker = self.current_power;
        if !stacks.filter_units(BattleSide::attacking(attacker)).has_any() {
            return false;
        }
        let defenders: Vec<_> = stacks.filter_units(BattleSide::defending(attacker)).cloned().collect();
        if defenders.is_empty() {
            return false;
        }
        let all_transports = defenders.iter().all(|s| s.unit.is_1942_transport());
        if !all_transports {
            return false;
        }
        // Transport-only vs transport-only coexist; only warships (non-transports) sink them.
        stacks.filter_units(BattleSide::attacking(attacker)).any(|s| !s.unit.is_1942_transport())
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
    use crate::action::NextPhaseError;
    use crate::domain::catalog::TerritoryId;
    use crate::domain::combat::BattleKind;
    use crate::domain::combat::CombatError;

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
