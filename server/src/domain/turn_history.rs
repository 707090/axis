use std::collections::{BTreeMap, BTreeSet};

use super::catalog::{Catalogs, PowerDef, PowerId, TerritoryDef, TerritoryId};
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::stack::{MoveAction, UnitMove};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TurnHistory {
    control_at_turn_start: BTreeMap<TerritoryId, PowerId>,
    /// Sea zone → hostile land unloaded during combat move (amphibious assault classification).
    combat_unloads: Vec<(TerritoryId, TerritoryId)>,
    /// Battle territory → territories attackers entered from during combat move.
    combat_attack_sources: BTreeMap<TerritoryId, BTreeSet<TerritoryId>>,
}

impl TurnHistory {
    pub fn begin_turn(control: &BTreeMap<TerritoryDef<'_>, PowerDef<'_>>) -> Self {
        let control_at_turn_start = control.iter().map(|(territory, power)| (territory.id, power.id)).collect();
        Self {
            control_at_turn_start,
            combat_unloads: Vec::new(),
            combat_attack_sources: BTreeMap::new(),
        }
    }

    pub fn record_combat_unit_move(&mut self, unit_move: &UnitMove<'_>) {
        let mut current = unit_move.origin;
        for step in unit_move.path() {
            match step {
                MoveAction::Travel(dest) => {
                    self.record_attack_source(dest.id, current.id);
                    current = *dest;
                }
                MoveAction::Unload(land) => {
                    self.record_combat_unload(current.id, land.id);
                    self.record_attack_source(land.id, current.id);
                }
                MoveAction::Load { .. } => {}
            }
        }
    }

    fn record_combat_unload(&mut self, sea: TerritoryId, land: TerritoryId) {
        self.combat_unloads.push((sea, land));
    }

    pub fn record_attack_source(&mut self, battle_territory: TerritoryId, from_territory: TerritoryId) {
        self.combat_attack_sources.entry(battle_territory).or_default().insert(from_territory);
    }

    pub fn controlled_since_turn_start(&self, current_owner: Option<PowerDef<'_>>, territory: TerritoryId, power: PowerDef<'_>) -> bool {
        self.control_at_turn_start.get(&territory) == Some(&power.id) && current_owner == Some(power)
    }

    pub fn alliance_controlled_land_since_turn_start(
        &self,
        catalogs: &Catalogs,
        current_owner: Option<PowerDef<'_>>,
        territory: TerritoryDef<'_>,
        power: PowerDef<'_>,
    ) -> bool {
        if territory.kind != TerritoryKind::Land {
            return false;
        }
        let Some(start_owner_id) = self.control_at_turn_start.get(&territory.id) else {
            return false;
        };
        let start_owner = catalogs.power_at(*start_owner_id);
        let Some(current) = current_owner else {
            return false;
        };
        start_owner.alliance == power.alliance && current.alliance == power.alliance
    }

    pub fn combat_unloaded_between(&self, sea: TerritoryId, land: TerritoryId) -> bool {
        self.combat_unloads.iter().any(|&(s, l)| s == sea && l == land)
    }

    pub fn valid_retreat_destination(&self, battle_territory: TerritoryId, destination: TerritoryId) -> bool {
        self.combat_attack_sources.get(&battle_territory).is_some_and(|sources| sources.contains(&destination))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitDomain};
    use crate::domain::catalog::PowerId;
    use crate::domain::loaded::LoadedRuleset;
    use crate::domain::stack::UnitMove;
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;

    #[test]
    fn begin_turn_snapshots_control_and_clears_combat_log() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.turn_history.record_attack_source(TerritoryId::new(WESTLAND), TerritoryId::new(EASTLAND));

        state.turn_history = TurnHistory::begin_turn(&state.control);

        assert!(state.controlled_since_turn_start(TerritoryId::new(EASTLAND), catalogs.power_at(PowerId::new(RED))));
        assert!(state.turn_history.combat_unloads.is_empty());
        assert!(state.turn_history.combat_attack_sources.is_empty());
    }

    #[test]
    fn controlled_since_turn_start_requires_stable_owner() {
        let loaded = LoadedRuleset::from_parts(
            "turn-history-control",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])],
            vec![Territory::land("East", 1, RED), Territory::land("West", 1, BLUE)],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![],
            Vec::<(u16, u16)>::new(),
        )
        .expect("ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let state = GameState::from_loaded(catalogs, ruleset);
        let red = catalogs.power_at(PowerId::new(RED));
        let east = catalogs.territory_at(TerritoryId::new(EASTLAND));

        assert!(state.controlled_since_turn_start(east.id, red));

        let mut flipped = state.clone();
        let west = catalogs.territory_at(TerritoryId::new(WESTLAND));
        flipped.control.insert(west, red);
        assert!(!flipped.controlled_since_turn_start(west.id, red));
    }

    #[test]
    fn record_combat_unit_move_tracks_multihop_attack_source() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let state = GameState::from_loaded(catalogs, ruleset);
        let east = catalogs.territory_at(TerritoryId::new(EASTLAND));
        let west = catalogs.territory_at(TerritoryId::new(WESTLAND));
        let stack = state.stacks_in(east.id)[0].clone();
        let unit_move = UnitMove::new(east, vec![MoveAction::Travel(west)], stack).expect("move");

        let mut history = TurnHistory::default();
        history.record_combat_unit_move(&unit_move);

        assert!(history.valid_retreat_destination(west.id, east.id));
        assert!(!history.valid_retreat_destination(west.id, TerritoryId::new(NARROW_SEA)));
    }
}
