use super::catalog::{Territory, TerritoryId};
use super::state::GameState;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::Resolve;
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::stack::{BattleSide, BoardLayer, MoveAction, UnitStackSlice};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PendingBattle {
    pub territory: TerritoryId,
    pub kind: BattleKind,
    /// No dice / casualty UI — empty or AAA-only land takeover, transport-only sea, or
    /// amphibious with clear-or-transport-only seas and trivial land. Engine auto-resolves
    /// when resolvable.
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

impl GameState {
    /// Pending battles for the current power, ordered by [`BattleKind`] resolve priority
    /// (then territory id).
    ///
    /// An amphibious assault is exposed as a single `PendingBattle` keyed by the
    /// **land** territory, not the invading sea zone(s) — selecting it resolves the
    /// whole sequence (see `attempt_resolve_combat`/`end_battle`). A sea zone that's
    /// invading some land is subsumed into that land's entry rather than listed on
    /// its own. Trivial amphibious resolution also sinks any transport-only invading
    /// seas and records them in `TurnHistory::concluded_combats`.
    ///
    /// Includes trivial takeovers/sinks (empty or AAA-only land, transport-only seas,
    /// amphibious with clear-or-transport-only seas and trivial land) so Conduct Combat
    /// still captures/sinks even when no dice are rolled.
    pub fn pending_battles(&self) -> Vec<PendingBattle> {
        let mut battles = Vec::new();
        for (territory, stacks) in self.board.layer(BoardLayer::StructureAirspace).iter() {
            if stacks.filter_units(&self.rules, BattleSide::attacking(self.current_power)).has_any() {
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
                if territory.kind == TerritoryKind::Land && self.was_amphibious_assault_target(territory.id) {
                    if self.next_amphibious_step(*territory).is_some() {
                        let trivial = self.is_trivial_amphibious(territory.id);
                        battles.push(if trivial {
                            PendingBattle::trivial(territory.id, BattleKind::Amphibious)
                        } else {
                            PendingBattle::new(territory.id, BattleKind::Amphibious)
                        });
                    }
                } else if self.is_battle_contested(territory.id) {
                    let trivial = self.is_trivial_regular(*territory);
                    battles.push(if trivial {
                        PendingBattle::trivial(territory.id, BattleKind::Regular)
                    } else {
                        PendingBattle::new(territory.id, BattleKind::Regular)
                    });
                } else if self.is_trivial_land_takeover(*territory) {
                    battles.push(PendingBattle::trivial(territory.id, BattleKind::Regular));
                }
            }
        }
        // An amphibious target with nothing ashore yet (its cargo is still deferred, aboard a
        // carrier in an invading sea) has no stack on *any* layer, so the loop above never visits
        // it -- but its invading sea *does* have a stack and got skipped just above on the
        // assumption the land's own entry covers it. Without this pass, a wholly-undefended
        // target land with all its seas still unfought would show up as neither.
        let announced_lands: Vec<TerritoryId> = self
            .turn_history
            .combat_unloads
            .moves
            .iter()
            .filter_map(|mv| match mv.path().first() {
                Some(MoveAction::Unload(land)) => Some(*land),
                _ => None,
            })
            .collect();
        for land_id in announced_lands {
            if !seen_land_or_sea.insert(land_id) {
                continue;
            }
            let territory = *self.rules.board.expect_territory(land_id);
            if self.next_amphibious_step(territory).is_some() {
                let trivial = self.is_trivial_amphibious(land_id);
                battles.push(if trivial {
                    PendingBattle::trivial(land_id, BattleKind::Amphibious)
                } else {
                    PendingBattle::new(land_id, BattleKind::Amphibious)
                });
            }
        }
        battles.sort();
        battles
    }

    /// Pending battles that may be resolved now (same membership set action validation uses).
    pub fn resolvable_battles(&self) -> Vec<PendingBattle> {
        let pending = self.pending_battles();
        let Some(current_kind) = pending.iter().min().map(|battle| battle.kind) else {
            return Vec::new();
        };
        pending.iter().copied().filter(|battle| battle.kind == current_kind).collect()
    }

    /// Hostile land with attacking land units and no real fight (empty or AAA-only, no air).
    pub(crate) fn is_trivial_land_takeover(&self, territory: Territory) -> bool {
        territory.kind == TerritoryKind::Land && self.is_territory_hostile(territory, self.current_power()) && self.land_step_is_trivial(territory.id)
    }

    /// Regular pending battle with no dice: trivial land takeover, or transport-only sea sink.
    pub(crate) fn is_trivial_regular(&self, territory: Territory) -> bool {
        match territory.kind {
            TerritoryKind::Land => self.is_trivial_land_takeover(territory),
            TerritoryKind::Sea => self.is_trivial_transport_only_sea(territory.id),
        }
    }

    /// Amphibious is trivial when every invading sea is clear or a transport-only sink, and the
    /// land step is trivial (empty / AAA-only).
    pub(crate) fn is_trivial_amphibious(&self, land: TerritoryId) -> bool {
        let seas_ok = self.invading_sea_zones(land).all(|sea| !self.is_battle_contested(sea) || self.is_trivial_transport_only_sea(sea));
        seas_ok && self.land_step_is_trivial(land)
    }

    /// Attacking land present, and defenders empty or AAA-only that cannot fire.
    fn land_step_is_trivial(&self, territory: TerritoryId) -> bool {
        let stacks = self.board.fighting_stacks_at(territory);
        let attacker = self.current_power;
        // Amphibious cargo stays deferred (aboard its carrier) until the invading sea(s) clear, so
        // it won't show up in `fighting_stacks_at` yet -- but `combat_unloads` already records that
        // an attack is inbound, deterministically (no dice), so it stands in for physical presence.
        let attacker_has_land_units =
            stacks.filter_units(&self.rules, BattleSide::attacking(attacker) & UnitDomain::Land).has_any() || self.was_amphibious_assault_target(territory);
        if !attacker_has_land_units {
            return false;
        }
        let defenders: Vec<_> = stacks.filter_units(&self.rules, BattleSide::defending(attacker)).cloned().collect();
        if defenders.is_empty() {
            return true;
        }
        // Identifying AAA-only defenders via UnitAbilityTag::AntiAircraft (and "cannot fire" as
        // no attacking air) is 1942 rules overfitting — prefer an edition-generic model later.
        let all_aaa = defenders.iter().all(|s| s.unit.resolve(&self.rules).has_ability(UnitAbilityTag::AntiAircraft));
        all_aaa && !stacks.filter_units(&self.rules, attacker & UnitDomain::Air).has_any()
    }

    /// Warships present against defenders that are all transports (Passive + cargo).
    pub(crate) fn is_trivial_transport_only_sea(&self, territory: TerritoryId) -> bool {
        let stacks = self.board.stacks_in(territory);
        let attacker = self.current_power;
        if !stacks.filter_units(&self.rules, BattleSide::attacking(attacker)).has_any() {
            return false;
        }
        let defenders: Vec<_> = stacks.filter_units(&self.rules, BattleSide::defending(attacker)).cloned().collect();
        if defenders.is_empty() {
            return false;
        }
        let all_transports = defenders.iter().all(|s| s.unit.resolve(&self.rules).is_1942_transport());
        if !all_transports {
            return false;
        }
        // Transport-only vs transport-only coexist; only warships (non-transports) sink them.
        stacks.filter_units(&self.rules, BattleSide::attacking(attacker)).any(|s| !s.unit.resolve(&self.rules).is_1942_transport())
    }
}

pub fn validate_battle_order(pending: &[PendingBattle], chosen: &PendingBattle) -> Result<(), CombatError> {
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
        assert!(validate_battle_order(&pending, &pending[2]).is_ok());
        assert_eq!(
            validate_battle_order(&pending, &pending[1]).unwrap_err(),
            CombatError::MustResolveFirst {
                territory: TerritoryId::new(1),
                kind: BattleKind::Amphibious,
                required: BattleKind::StrategicBombing,
            }
        );
        assert_eq!(
            validate_battle_order(&pending, &pending[0]).unwrap_err(),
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
        assert!(validate_battle_order(&pending, &pending[0]).is_ok());
        assert_eq!(
            validate_battle_order(&pending, &pending[1]).unwrap_err(),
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
        assert!(validate_battle_order(&pending, &pending[0]).is_ok());
    }

    #[test]
    fn maps_to_next_phase_error() {
        let err = NextPhaseError::from(CombatError::NotContested(TerritoryId::new(0)));
        assert!(matches!(err, NextPhaseError::Combat(CombatError::NotContested(_))));
    }
}
