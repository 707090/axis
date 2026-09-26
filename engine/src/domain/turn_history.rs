use std::collections::{BTreeMap, BTreeSet};

use super::catalog::{PowerDef, PowerId, TerritoryDef, TerritoryId};
use super::stack::{BoardPlacements, MoveAction, UnitMove};
use super::territory_status::is_territory_friendly;
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::api::openapi_gen::UnitDomain;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnHistory<'a> {
    control_at_turn_start: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    /// Sea zones friendly to the active power at turn start (no enemy surface warships).
    sea_friendly_at_turn_start: BTreeSet<TerritoryId>,
    /// Sea zone → hostile land unload events during combat move, with unit count: amphibious
    /// assault classification (edge presence) and shore-bombardment ship caps (edge count).
    /// Multiple entries for the same (sea, land) pair accumulate rather than merge — sum matching
    /// entries to get the total unloaded from a given sea zone into a given land this turn.
    combat_unloads: Vec<(TerritoryId, TerritoryId, u16)>,
    /// Battle territory → territories attackers entered from during combat move.
    combat_attack_sources: BTreeMap<TerritoryId, BTreeSet<TerritoryId>>,
    /// Territories where Conduct Combat has been fought this turn. Shore bombardment is
    /// ineligible from seas in this set even after the zone is cleared.
    concluded_combats: BTreeSet<TerritoryId>,
    /// Territories the attacker opted out of Passive-only combat during Combat Move.
    disengaged_territories: BTreeSet<TerritoryId>,
    /// Defending powers that have submitted CommitInterceptors this turn (including empty).
    sbr_interceptor_commit_done: BTreeSet<PowerId>,
}

impl<'a> TurnHistory<'a> {
    /// Snapshot start-of-turn land control and sea friendliness for `power`, clearing combat logs.
    pub fn begin_turn(
        control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
        placements: &BoardPlacements<'a>,
        power: PowerDef<'a>,
        territories: impl IntoIterator<Item = TerritoryDef<'a>>,
    ) -> Self {
        let sea_friendly_at_turn_start = territories
            .into_iter()
            .filter(|territory| territory.kind == TerritoryKind::Sea)
            .filter(|territory| is_territory_friendly(control, placements, *territory, power))
            .map(|territory| territory.id)
            .collect();
        Self {
            control_at_turn_start: control.clone(),
            sea_friendly_at_turn_start,
            combat_unloads: Vec::new(),
            combat_attack_sources: BTreeMap::new(),
            concluded_combats: BTreeSet::new(),
            disengaged_territories: BTreeSet::new(),
            sbr_interceptor_commit_done: BTreeSet::new(),
        }
    }

    pub fn from_parts(
        control_at_turn_start: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
        sea_friendly_at_turn_start: BTreeSet<TerritoryId>,
        combat_unloads: Vec<(TerritoryId, TerritoryId, u16)>,
        combat_attack_sources: BTreeMap<TerritoryId, BTreeSet<TerritoryId>>,
        concluded_combats: BTreeSet<TerritoryId>,
        disengaged_territories: BTreeSet<TerritoryId>,
        sbr_interceptor_commit_done: BTreeSet<PowerId>,
    ) -> Self {
        Self {
            control_at_turn_start,
            sea_friendly_at_turn_start,
            combat_unloads,
            combat_attack_sources,
            concluded_combats,
            disengaged_territories,
            sbr_interceptor_commit_done,
        }
    }

    pub fn control_at_turn_start(&self) -> &BTreeMap<TerritoryDef<'a>, PowerDef<'a>> {
        &self.control_at_turn_start
    }

    pub fn sea_friendly_at_turn_start(&self) -> &BTreeSet<TerritoryId> {
        &self.sea_friendly_at_turn_start
    }

    /// Whether `sea` was friendly to the active power at the start of this turn.
    pub fn sea_was_friendly_at_turn_start(&self, sea: TerritoryId) -> bool {
        self.sea_friendly_at_turn_start.contains(&sea)
    }

    pub fn combat_unloads(&self) -> &[(TerritoryId, TerritoryId, u16)] {
        &self.combat_unloads
    }

    /// Total units unloaded from `sea` into `land` this turn (0 if no such edge exists).
    ///
    /// Sums every recorded unload event for this exact pair — used to cap shore-bombardment
    /// ships per sea zone, not by the land territory's total beached units (which would blur
    /// together unloads from multiple sea zones targeting the same land).
    pub fn combat_unload_count(&self, sea: TerritoryId, land: TerritoryId) -> u16 {
        self.combat_unloads.iter().filter(|&&(s, l, _)| s == sea && l == land).map(|&(_, _, count)| count).sum()
    }

    pub fn combat_attack_sources(&self) -> &BTreeMap<TerritoryId, BTreeSet<TerritoryId>> {
        &self.combat_attack_sources
    }

    pub fn concluded_combats(&self) -> &BTreeSet<TerritoryId> {
        &self.concluded_combats
    }

    pub fn has_combat_concluded(&self, territory: TerritoryId) -> bool {
        self.concluded_combats.contains(&territory)
    }

    pub fn record_concluded_combat(&mut self, territory: TerritoryId) {
        self.concluded_combats.insert(territory);
    }

    pub fn disengaged_territories(&self) -> &BTreeSet<TerritoryId> {
        &self.disengaged_territories
    }

    pub fn is_disengaged(&self, territory: TerritoryId) -> bool {
        self.disengaged_territories.contains(&territory)
    }

    pub fn set_disengaged_territories(&mut self, territories: BTreeSet<TerritoryId>) {
        self.disengaged_territories = territories;
    }

    pub fn sbr_interceptor_commit_done(&self) -> &BTreeSet<PowerId> {
        &self.sbr_interceptor_commit_done
    }

    pub fn mark_sbr_interceptor_commit_done(&mut self, power: PowerId) {
        self.sbr_interceptor_commit_done.insert(power);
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
                    self.record_combat_unload(current.id, land.id, unit_move.stack.count);
                    self.record_attack_source(land.id, current.id);
                }
                MoveAction::Load { .. } => {}
            }
        }
    }

    fn record_combat_unload(&mut self, sea: TerritoryId, land: TerritoryId, count: u16) {
        self.combat_unloads.push((sea, land, count));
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
        self.combat_unloads.iter().any(|&(s, l, _)| s == sea && l == land)
    }

    pub fn valid_retreat_destination(&self, battle_territory: TerritoryId, destination: TerritoryId) -> bool {
        self.combat_attack_sources.get(&battle_territory).is_some_and(|sources| sources.contains(&destination))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::loaded::LoadedRuleset;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::{CatalogResolved, PowerId};
    use crate::domain::stack::UnitMove;
    use crate::domain::state::GameState;
    use crate::test_support::ids::*;
    use crate::test_support::{UNIT_INFANTRY, alliances_axis_allies, powers_red_blue};

    #[test]
    fn begin_turn_snapshots_control_and_clears_combat_log() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let mut state = GameState::from_loaded(catalogs, &ruleset);
        state.turn_history.record_attack_source(TerritoryId::new(WESTLAND), TerritoryId::new(EASTLAND));

        state.turn_history = TurnHistory::begin_turn(&state.control, &state.board, state.current_power(), catalogs.iter_territories());

        assert!(state.turn_history.controlled_at_turn_start(TerritoryId::new(EASTLAND), PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)))));
        assert!(state.turn_history.combat_unloads.is_empty());
        assert!(state.turn_history.combat_attack_sources.is_empty());
        // example_tiny's Narrow Sea has only a Blue transport (Passive) → friendly to Red.
        assert!(state.turn_history.sea_was_friendly_at_turn_start(TerritoryId::new(NARROW_SEA)));
    }

    #[test]
    fn controlled_at_turn_start_reads_snapshot_only() {
        let loaded = LoadedRuleset::from_parts(
            "turn-history-control",
            alliances_axis_allies(),
            powers_red_blue(),
            vec![UNIT_INFANTRY.clone()],
            vec![Territory::land("East", 1, RED), Territory::land("West", 1, BLUE)],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![],
            Vec::<(u16, u16)>::new(),
        )
        .expect("ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = loaded.ruleset();
        let state = GameState::from_loaded(catalogs, &ruleset);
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
        let ruleset = loaded.ruleset();
        let state = GameState::from_loaded(catalogs, &ruleset);
        let east = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let west = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(WESTLAND)));
        let stack = state.board.stacks_in(east.id)[0].clone();
        let unit_move = UnitMove::new(east, vec![MoveAction::Travel(west)], stack).expect("move");

        let mut history = TurnHistory::begin_turn(&state.control, &state.board, state.current_power(), catalogs.iter_territories());
        history.record_combat_unit_move(&unit_move);

        assert!(history.valid_retreat_destination(west.id, east.id));
        assert!(!history.valid_retreat_destination(west.id, TerritoryId::new(NARROW_SEA)));
    }
}
