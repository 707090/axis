use std::collections::{BTreeMap, BTreeSet};

use super::catalog::{PowerDef, TerritoryDef, TerritoryId};
use crate::domain::api::openapi_gen::TerritoryKind;
use crate::domain::api::openapi_gen::UnitDomain;
use crate::domain::stack::{MoveAction, UnitMove};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnHistory<'a> {
    control_at_turn_start: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    /// Sea zone → hostile land unload events during combat move, with unit count: amphibious
    /// assault classification (edge presence) and shore-bombardment ship caps (edge count).
    /// Multiple entries for the same (sea, land) pair accumulate rather than merge — sum matching
    /// entries to get the total unloaded from a given sea zone into a given land this turn.
    combat_unloads: Vec<(TerritoryId, TerritoryId, u16)>,
    /// Battle territory → territories attackers entered from during combat move.
    combat_attack_sources: BTreeMap<TerritoryId, BTreeSet<TerritoryId>>,
    /// Sea zones that were contested (had a naval battle to fight) when combat move ended.
    ///
    /// Snapshotted once, before any battle resolves this turn — see
    /// [`GameState::attempt_combat_move`](crate::domain::state::GameState). A sea zone that
    /// unloaded into a land territory but is *not* in this set had a peaceful (uncontested)
    /// landing, so its ships remain eligible to bombard; one that is in this set forfeits
    /// bombard for all its ships regardless of the sea battle's outcome or survivors.
    sea_zones_with_battle: BTreeSet<TerritoryId>,
    /// Shore-bombardment commitments declared during Combat Move: `(sea, land, unit, count)`.
    /// Validated and recorded by
    /// [`commit_bombard_commitments`](crate::action::movement::commit_bombard_commitments) —
    /// each ship is claimed by exactly one commitment, so a sea zone's ships can support only one
    /// assault this turn even if it feeds multiple land battles. Multiple entries for the same
    /// `(sea, land, unit)` accumulate rather than merge, same as `combat_unloads`.
    bombard_commitments: Vec<(TerritoryId, TerritoryId, super::catalog::UnitId, u16)>,
}

impl<'a> TurnHistory<'a> {
    pub fn begin_turn(control: &BTreeMap<TerritoryDef<'a>, PowerDef<'a>>) -> Self {
        Self {
            control_at_turn_start: control.clone(),
            combat_unloads: Vec::new(),
            combat_attack_sources: BTreeMap::new(),
            sea_zones_with_battle: BTreeSet::new(),
            bombard_commitments: Vec::new(),
        }
    }

    pub fn from_parts(
        control_at_turn_start: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
        combat_unloads: Vec<(TerritoryId, TerritoryId, u16)>,
        combat_attack_sources: BTreeMap<TerritoryId, BTreeSet<TerritoryId>>,
        sea_zones_with_battle: BTreeSet<TerritoryId>,
        bombard_commitments: Vec<(TerritoryId, TerritoryId, super::catalog::UnitId, u16)>,
    ) -> Self {
        Self {
            control_at_turn_start,
            combat_unloads,
            combat_attack_sources,
            sea_zones_with_battle,
            bombard_commitments,
        }
    }

    pub fn control_at_turn_start(&self) -> &BTreeMap<TerritoryDef<'a>, PowerDef<'a>> {
        &self.control_at_turn_start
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

    /// All shore-bombardment commitments recorded this turn, as `(sea, land, unit, count)`.
    pub fn bombard_commitments(&self) -> &[(TerritoryId, TerritoryId, super::catalog::UnitId, u16)] {
        &self.bombard_commitments
    }

    /// Committed `(unit, count)` shore-bombardment pairs targeting `land`, grouped by the sea zone
    /// each was committed from. Used by [`bombard_eligible_ships`](crate::domain::combat::bombard_eligible_ships)
    /// in place of inferring eligibility from live board state.
    pub fn bombard_commitments_for(&self, land: TerritoryId) -> impl Iterator<Item = (TerritoryId, super::catalog::UnitId, u16)> + '_ {
        self.bombard_commitments.iter().filter(move |&&(_, l, _, _)| l == land).map(|&(sea, _, unit, count)| (sea, unit, count))
    }

    /// Whether any shore-bombardment commitment targets `land` (drives [`bombard_can_fire`](crate::domain::combat::bombard_can_fire)).
    pub fn has_bombard_commitment_for(&self, land: TerritoryId) -> bool {
        self.bombard_commitments.iter().any(|&(_, l, _, _)| l == land)
    }

    pub(crate) fn record_bombard_commitment(&mut self, sea: TerritoryId, land: TerritoryId, unit: super::catalog::UnitId, count: u16) {
        self.bombard_commitments.push((sea, land, unit, count));
    }

    pub fn combat_attack_sources(&self) -> &BTreeMap<TerritoryId, BTreeSet<TerritoryId>> {
        &self.combat_attack_sources
    }

    pub fn sea_zones_with_battle(&self) -> &BTreeSet<TerritoryId> {
        &self.sea_zones_with_battle
    }

    /// Whether `sea` was contested (hosted a naval battle) when combat move ended this turn.
    pub fn sea_zone_had_battle(&self, sea: TerritoryId) -> bool {
        self.sea_zones_with_battle.contains(&sea)
    }

    pub(crate) fn set_sea_zones_with_battle(&mut self, zones: BTreeSet<TerritoryId>) {
        self.sea_zones_with_battle = zones;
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
        let stack = state.stacks_in(east.id)[0].clone();
        let unit_move = UnitMove::new(east, vec![MoveAction::Travel(west)], stack).expect("move");

        let mut history = TurnHistory::begin_turn(&state.control);
        history.record_combat_unit_move(&unit_move);

        assert!(history.valid_retreat_destination(west.id, east.id));
        assert!(!history.valid_retreat_destination(west.id, TerritoryId::new(NARROW_SEA)));
    }
}
