use std::collections::{BTreeMap, BTreeSet};

use super::catalog::{PowerDef, TerritoryDef, TerritoryId};
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::stack::{MoveAction, UnitMove};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnHistory<'a> {
    control_at_turn_start: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    /// Sea zone → hostile land unloaded during combat move (amphibious assault classification).
    combat_unloads: Vec<(TerritoryId, TerritoryId)>,
    /// Battle territory → territories attackers entered from during combat move.
    combat_attack_sources: BTreeMap<TerritoryId, BTreeSet<TerritoryId>>,
}

impl<'a> TurnHistory<'a> {
    pub fn begin_turn(control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>) -> Self {
        Self {
            control_at_turn_start: control.clone(),
            combat_unloads: Vec::new(),
            combat_attack_sources: BTreeMap::new(),
        }
    }

    pub fn from_parts(
        control_at_turn_start: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
        combat_unloads: Vec<(TerritoryId, TerritoryId)>,
        combat_attack_sources: BTreeMap<TerritoryId, BTreeSet<TerritoryId>>,
    ) -> Self {
        Self {
            control_at_turn_start,
            combat_unloads,
            combat_attack_sources,
        }
    }

    pub fn control_at_turn_start(&self) -> &BTreeMap<TerritoryDef<'a>, PowerDef<'a>> {
        &self.control_at_turn_start
    }

    pub fn combat_unloads(&self) -> &[(TerritoryId, TerritoryId)] {
        &self.combat_unloads
    }

    pub fn combat_attack_sources(&self) -> &BTreeMap<TerritoryId, BTreeSet<TerritoryId>> {
        &self.combat_attack_sources
    }

    pub fn record_combat_unit_move(&mut self, unit_move: &UnitMove<'a>) {
        // Air origins are not legal retreat destinations — only land/sea attack sources count.
        if unit_move.stack.unit.domain == UnitDomain::Air {
            return;
        }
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

    pub fn controlled_at_turn_start(&self, territory: TerritoryId, power: PowerDef<'a>) -> bool {
        self.control_at_turn_start.get(&territory) == Some(&power)
    }

    /// Whether `territory` was controlled by `power`'s alliance at the start of this turn.
    pub fn alliance_controlled_at_turn_start(&self, territory: TerritoryId, power: PowerDef<'a>) -> bool {
        self.control_at_turn_start.get(&territory).is_some_and(|start_owner| start_owner.alliance == power.alliance)
    }

    pub fn alliance_controlled_land_at_turn_start(&self, territory: TerritoryDef<'a>, power: PowerDef<'a>) -> bool {
        if territory.kind != TerritoryKind::Land {
            return false;
        }
        self.control_at_turn_start.get(&territory.id).is_some_and(|start_owner| start_owner.alliance == power.alliance)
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
    use crate::domain::catalog::{CatalogResolved, PowerId};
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

        assert!(state.turn_history.controlled_at_turn_start(TerritoryId::new(EASTLAND), PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)))));
        assert!(state.turn_history.combat_unloads.is_empty());
        assert!(state.turn_history.combat_attack_sources.is_empty());
    }

    #[test]
    fn controlled_at_turn_start_reads_snapshot_only() {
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
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let east = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let west = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(WESTLAND)));

        assert!(state.turn_history.controlled_at_turn_start(east.id, red));
        assert!(!state.turn_history.controlled_at_turn_start(west.id, red));

        let mut flipped = state.clone();
        flipped.control.insert(west, red);
        assert!(!flipped.turn_history.controlled_at_turn_start(west.id, red));
    }

    #[test]
    fn record_combat_unit_move_tracks_multihop_attack_source() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let state = GameState::from_loaded(catalogs, ruleset);
        let east = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let west = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(WESTLAND)));
        let stack = state.board.stacks_in(east.id)[0].clone();
        let unit_move = UnitMove::new(east, vec![MoveAction::Travel(west)], stack).expect("move");

        let mut history = TurnHistory::begin_turn(&state.control);
        history.record_combat_unit_move(&unit_move);

        assert!(history.valid_retreat_destination(west.id, east.id));
        assert!(!history.valid_retreat_destination(west.id, TerritoryId::new(NARROW_SEA)));
    }
}
