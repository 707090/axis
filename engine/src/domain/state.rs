use std::collections::BTreeMap;

use super::board::BoardTopology;
use super::board_layer::{BoardLayer, BoardPlacements, empty_board_placements};
use super::catalog::{CatalogResolved, Catalogs, PowerDef, PowerId, StructureDef, TerritoryDef, TerritoryId};
use super::combat::ActiveBattle;
use super::ruleset::Ruleset;
use super::stack::{BattleSide, UnitPred, UnitStack, UnitStackSlice, UnitStacks};
use super::structure::{PlacedStructures, StructurePlacement};
use super::turn_history::TurnHistory;
use crate::action::{BattleKind, CombatError, PendingBattle, TurnPhase};
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::purchases::Purchases;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState<'a> {
    pub control: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    /// Unit placements by [`BoardLayer`]. Overlay layers flatten into Default on combat phase exit only.
    pub board: BoardPlacements<'a>,
    pub structures: PlacedStructures<'a>,
    pub ipc: Vec<u16>,
    pub(crate) current_power: PowerDef<'a>,
    pub phase: TurnPhase,
    pub pending_purchases: Purchases<'a>,
    pub rng_seed: u64,
    pub active_battle: Option<ActiveBattle<'a>>,
    pub turn_history: TurnHistory<'a>,
}

impl<'a> GameState<'a> {
    pub fn from_loaded(catalogs: &'a Catalogs, ruleset: &'a Ruleset) -> Self {
        Self::from_loaded_with_seed(catalogs, ruleset, 0)
    }

    pub fn from_loaded_with_seed(catalogs: &'a Catalogs, ruleset: &'a Ruleset, rng_seed: u64) -> Self {
        let mut control = BTreeMap::new();
        for territory in catalogs.iter_territories() {
            if let Some(owner) = territory.original_owner {
                control.insert(territory, owner);
            }
        }
        let ipc: Vec<u16> = catalogs.iter_powers().map(|power| power.starting_ipc).collect();

        let mut board = empty_board_placements();
        for (territory_id, territory_stacks) in &ruleset.unit_setup {
            let territory = TerritoryDef::expect_from_wire(&catalogs, &(*territory_id));
            let resolved = UnitStacks::from_wire(&catalogs, territory_stacks).expect("validated setup");
            for stack in resolved {
                board[BoardLayer::Default].merge(territory, stack).expect("validated setup");
            }
        }

        let mut structures = PlacedStructures::new();
        for (territory_id, structure_id) in &ruleset.structure_setup {
            let territory = TerritoryDef::expect_from_wire(&catalogs, &(*territory_id));
            let structure = StructureDef::expect_from_wire(&catalogs, &(*structure_id));
            structures.insert(territory, StructurePlacement { structure, damage: 0 });
        }

        let turn_history = TurnHistory::begin_turn(&control);

        Self {
            control,
            board,
            structures,
            ipc,
            current_power: PowerDef::expect_from_wire(&catalogs, &(PowerId::from_index(0))),
            phase: TurnPhase::Purchase,
            pending_purchases: Purchases::new(),
            rng_seed,
            active_battle: None,
            turn_history,
        }
    }

    /// Rebuild live state from catalog-resolved components (OpenAPI wire decode).
    pub fn from_parts(
        control: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
        board: BoardPlacements<'a>,
        structures: PlacedStructures<'a>,
        ipc: Vec<u16>,
        current_power: PowerDef<'a>,
        phase: TurnPhase,
        pending_purchases: Purchases<'a>,
        rng_seed: u64,
        active_battle: Option<ActiveBattle<'a>>,
        turn_history: TurnHistory<'a>,
    ) -> Self {
        Self {
            control,
            board,
            structures,
            ipc,
            current_power,
            phase,
            pending_purchases,
            rng_seed,
            active_battle,
            turn_history,
        }
    }

    pub fn owner(&self, territory: TerritoryId) -> Option<PowerDef<'a>> {
        self.control.get(&territory).copied()
    }

    /// Whether `territory` is currently controlled by `power` (exact power, not merely same alliance).
    pub fn is_territory_owned_by(&self, territory: TerritoryId, power: PowerDef<'a>) -> bool {
        self.owner(territory).is_some_and(|owner| owner.id == power.id)
    }

    /// Whether `territory` is hostile to `to_power`.
    ///
    /// On land, hostile means controlled by a power outside `to_power`'s alliance.
    /// On sea, hostile means the zone contains non-[`Passive`](UnitAbilityTag::Passive) enemy units.
    pub fn is_territory_hostile(&self, territory: TerritoryDef<'a>, to_power: PowerDef<'a>) -> bool {
        match territory.kind {
            TerritoryKind::Land => self.owner(territory.id).is_some_and(|owner| owner.alliance != to_power.alliance),
            TerritoryKind::Sea => self.board.stacks_in(territory.id).filter_units(BattleSide::defending(to_power)).any(|s| !UnitAbilityTag::Passive.matches(s)),
        }
    }

    /// Whether `territory` is friendly to `to_power`.
    ///
    /// On land, friendly means controlled by a power in `to_power`'s alliance.
    /// On sea, friendly means the zone contains no enemy units (including
    /// [`Passive`](UnitAbilityTag::Passive) ones).
    pub fn is_territory_friendly(&self, territory: TerritoryDef<'a>, to_power: PowerDef<'a>) -> bool {
        match territory.kind {
            TerritoryKind::Land => self.owner(territory.id).is_some_and(|owner| owner.alliance == to_power.alliance),
            TerritoryKind::Sea => self.board.stacks_in(territory.id).filter_units(BattleSide::defending(to_power)).next().is_none(),
        }
    }

    /// Whether `territory` contains enemy units that `to_power` may attack.
    ///
    /// Unlike [`is_territory_hostile`](Self::is_territory_hostile), this only
    /// considers units present in the territory, including
    /// [`Passive`](UnitAbilityTag::Passive) enemy units.
    pub fn is_territory_attackable(&self, territory: TerritoryDef<'a>, to_power: PowerDef<'a>) -> bool {
        self.board.stacks_in(territory.id).filter_units(BattleSide::defending(to_power)).next().is_some()
    }

    /// Active power for this turn. Always a valid catalog power with an IPC wallet.
    pub fn current_power(&self) -> PowerDef<'a> {
        self.current_power
    }

    /// Seat entitled to submit the next phase action (for auth / client signing).
    ///
    /// Defender-controlled combat phases use [`ActiveBattle::defender_actor`]; all other
    /// phases use [`Self::current_power`].
    pub fn acting_power(&self) -> PowerDef<'a> {
        use crate::action::TurnPhase;
        match self.phase {
            TurnPhase::CombatDefenderSubmerge
            | TurnPhase::CombatDefenderFirstStrikeCasualties
            | TurnPhase::CombatDefenderCasualties
            | TurnPhase::CombatBombardCasualties => self.active_battle.as_ref().map(|battle| battle.defender_actor).unwrap_or(self.current_power),
            _ => self.current_power,
        }
    }

    pub fn active_battle_stacks(&self) -> Option<&[UnitStack<'a>]> {
        let battle = self.active_battle.as_ref()?;
        Some(if battle.kind == BattleKind::StrategicBombing {
            self.board.stacks_in_airspace(battle.territory.id)
        } else {
            // Prefer owned merge via active_battle_stacks_owned for Default∪Beaches.
            // Borrowed view is Default-only; callers that need beaches must use owned.
            self.board.stacks_in(battle.territory.id)
        })
    }

    pub(crate) fn active_battle_stacks_owned(&self) -> Result<Vec<UnitStack<'a>>, CombatError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        Ok(if battle.kind == BattleKind::StrategicBombing {
            self.board.stacks_in_airspace(battle.territory.id).to_vec()
        } else {
            self.board.fighting_stacks_at(battle.territory.id)
        })
    }

    /// Overland (Default-layer) attackers in the active battle territory.
    pub(crate) fn active_battle_default_attacker_stacks(&self) -> impl Iterator<Item = &UnitStack<'a>> + '_ {
        let territory = self.active_battle.as_ref().map(|battle| battle.territory.id);
        territory.into_iter().flat_map(|territory| self.board.stacks_in(territory).filter_units(BattleSide::attacking(self.current_power)))
    }

    pub fn structure_at(&self, territory: TerritoryId) -> Option<StructurePlacement<'a>> {
        self.structures.get(&territory).copied()
    }

    pub fn ipc_of(&self, power: PowerDef<'a>) -> u16 {
        *self.ipc.get(power.id.as_usize()).expect("valid power has IPC wallet")
    }

    pub(crate) fn ipc_mut_of(&mut self, power: PowerDef<'a>) -> &mut u16 {
        self.ipc.get_mut(power.id.as_usize()).expect("valid power has IPC wallet")
    }

    /// Pending battles for the current power.
    ///
    /// An amphibious assault is exposed as a single `PendingBattle` keyed by the
    /// **land** territory, not the invading sea zone(s) — selecting it resolves the
    /// whole sequence (see `attempt_resolve_combat`/`end_battle`). A sea zone that's
    /// invading some land is subsumed into that land's entry rather than listed on
    /// its own.
    ///
    /// Includes trivial takeovers/sinks (empty or AAA-only land, transport-only seas)
    /// so Conduct Combat still captures/sinks even when no dice are rolled.
    pub fn pending_battles(&self, board: &BoardTopology) -> Vec<PendingBattle<'a>> {
        let mut battles = Vec::new();
        for (territory, stacks) in self.board.layer(BoardLayer::StructureAirspace).iter() {
            if stacks.filter_units(BattleSide::attacking(self.current_power)).has_any() {
                battles.push(PendingBattle::new(*territory, BattleKind::StrategicBombing));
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
                        let trivial = self.is_trivial_amphibious(*territory, board);
                        battles.push(if trivial {
                            PendingBattle::trivial(*territory, BattleKind::Amphibious)
                        } else {
                            PendingBattle::new(*territory, BattleKind::Amphibious)
                        });
                    }
                } else if self.is_contested(territory.id) {
                    let trivial = self.is_trivial_regular(*territory);
                    battles.push(if trivial {
                        PendingBattle::trivial(*territory, BattleKind::Regular)
                    } else {
                        PendingBattle::new(*territory, BattleKind::Regular)
                    });
                } else if self.is_trivial_land_takeover(*territory) {
                    battles.push(PendingBattle::trivial(*territory, BattleKind::Regular));
                }
            }
        }
        battles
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

    /// Amphibious is trivial only when no sea combat remains and the land step is trivial.
    pub(crate) fn is_trivial_amphibious(&self, land: TerritoryDef<'a>, board: &BoardTopology) -> bool {
        self.next_contested_invading_sea(&land, board).is_none() && self.land_step_is_trivial(land.id)
    }

    /// Attacking land present, and defenders empty or AAA-only that cannot fire.
    fn land_step_is_trivial(&self, territory: TerritoryId) -> bool {
        let stacks = self.board.fighting_stacks_at(territory);
        let attacker = self.current_power;
        if !stacks.filter_units(BattleSide::attacking(attacker) & UnitDomain::Land).has_any() {
            return false;
        }
        let defenders: Vec<_> = stacks.filter_units(BattleSide::defending(attacker)).cloned().collect();
        if defenders.is_empty() {
            return true;
        }
        // TODO(docs/backlog/backend/trivial-pending-battles.md): identifying AAA-only defenders via
        // UnitAbilityTag::AntiAircraft (and "cannot fire" as no attacking air) is 1942 rules
        // overfitting — prefer an edition-generic "can this side fight?" model.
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
        // TODO(docs/backlog/backend/trivial-pending-battles.md): identifying transports via
        // UnitAbilityTag::Passive + cargo carrier is 1942 rules overfitting — prefer an
        // edition-generic combat-role model.
        let all_transports = defenders.iter().all(Self::is_transport_unit);
        if !all_transports {
            return false;
        }
        // Transport-only vs transport-only coexist; only warships (non-transports) sink them.
        stacks.filter_units(BattleSide::attacking(attacker)).any(|s| !Self::is_transport_unit(s))
    }

    fn is_transport_unit(stack: &UnitStack<'_>) -> bool {
        stack.unit.has_ability(UnitAbilityTag::Passive) && stack.unit.cargo_profile().is_some()
    }

    /// Sea zone where the active power has transports that unloaded into hostile adjacent land
    /// a — subsumed into the invaded land's own pending battle rather than listed separately (see `pending_battles`).
    fn is_amphibious_assault_sea_zone(&self, sea: &TerritoryDef<'a>) -> bool {
        sea.kind == TerritoryKind::Sea && self.turn_history.combat_unloads().iter().any(|(from, _, _)| from == &sea.id)
    }

    /// Sea zones the active power unloaded combat units into `land` from this turn — contested or
    /// not. This is what makes `land` "an amphibious assault target"; whether any of those zones
    /// still needs a sea battle fought is a separate question (see `next_contested_invading_sea`).
    fn invading_sea_zones<'b>(&'b self, land: &'b TerritoryDef<'a>, board: &'b BoardTopology) -> impl Iterator<Item = TerritoryId> + 'b {
        board.neighbors(land.id).iter().filter_map(move |&sea_id| self.turn_history.combat_unloaded_between(sea_id, land.id).then_some(sea_id))
    }

    pub(crate) fn was_amphibious_assault_target(&self, land: &TerritoryDef<'a>, board: &BoardTopology) -> bool {
        self.invading_sea_zones(land, board).next().is_some()
    }

    // TODO: hardcoded to lowest territory id; should let the player choose which
    // contested invading sea zone to resolve first when a land has more than one.
    pub(crate) fn next_contested_invading_sea(&self, land: &TerritoryDef<'a>, board: &BoardTopology) -> Option<TerritoryDef<'a>> {
        self.invading_sea_zones(land, board)
            .filter(|sea| self.is_contested(*sea))
            .map(|sea_id| self.territory_def_on_map(sea_id))
            .find(Option::is_some)
            .flatten()
    }

    /// The next concrete step to resolve `land`'s amphibious assault: another contested invading
    /// sea zone, or (once those are clear — including immediately, if none were ever contested)
    /// the land battle itself if it's still contested or still needs a trivial capture.
    /// `None` once the whole assault is done.
    pub(crate) fn next_amphibious_step(&self, land: TerritoryDef<'a>, board: &BoardTopology) -> Option<TerritoryDef<'a>> {
        if let Some(sea) = self.next_contested_invading_sea(&land, board) {
            Some(sea)
        } else if self.is_contested(land.id) || self.is_trivial_land_takeover(land) {
            Some(land)
        } else {
            None
        }
    }

    fn territory_def_on_map(&self, id: TerritoryId) -> Option<TerritoryDef<'a>> {
        for layer in [BoardLayer::Default, BoardLayer::Beaches] {
            if let Some((territory, _)) = self.board.layer(layer).iter().find(|(territory, _)| territory.id == id) {
                return Some(*territory);
            }
        }
        None
    }

    pub(crate) fn is_contested(&self, territory: TerritoryId) -> bool {
        let attackers_on_default = self.board.stacks_in(territory).filter_units(BattleSide::attacking(self.current_power)).has_any();
        let attackers_on_beaches = self.board.stacks_in_beaches(territory).filter_units(BattleSide::attacking(self.current_power)).has_any();
        let defenders = self.board.stacks_in(territory).filter_units(BattleSide::defending(self.current_power)).has_any();
        (attackers_on_default || attackers_on_beaches) && defenders
    }

    pub(crate) fn remove_matching_in_active_battle(&mut self, stack: &UnitStack<'a>) -> Result<(), CombatError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        // SBR → StructureAirspace; else Default (beaches wiring is later plan).
        let layer = if battle.kind == BattleKind::StrategicBombing {
            BoardLayer::StructureAirspace
        } else {
            BoardLayer::Default
        };
        self.remove_matching_in_active_battle_at_layer(layer, stack)
    }

    pub(crate) fn remove_matching_in_active_battle_at_layer(&mut self, layer: BoardLayer, stack: &UnitStack<'a>) -> Result<(), CombatError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        let territory = battle.territory.id;
        self.board.remove_matching_in_layer(layer, territory, stack).map_err(|_| CombatError::BadCasualties)
    }

    /// Apply one casualty stack in the active battle: damage sustain units or destroy.
    ///
    /// - `sustain_damage: false` → flip undamaged ships to damaged (stay on board).
    /// - `sustain_damage: true` → destroy damaged ships, or undamaged ships at 2-hit cost (already validated).
    /// - no sustain → remove matching unit identity.
    pub(crate) fn apply_casualty_in_active_battle_at_layer(&mut self, layer: BoardLayer, casualty: &UnitStack<'a>) -> Result<(), CombatError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        let territory = battle.territory;
        let territory_id = territory.id;
        let Some(stacks) = self.board.layer_mut(layer).get_mut(&territory_id) else {
            return Err(CombatError::BadCasualties);
        };

        if casualty.is_sustain_damage_intent() {
            let taken = stacks.take_unit(casualty).map_err(|_| CombatError::BadCasualties)?;
            stacks.merge(taken.with_sustain_damage(true));
        } else if casualty.abilities.sustain_damage == Some(true) {
            match stacks.take_unit(casualty) {
                Ok(_) => {}
                Err(_) => {
                    let undamaged = casualty.with_sustain_damage(false);
                    stacks.take_unit(&undamaged).map_err(|_| CombatError::BadCasualties)?;
                }
            }
        } else {
            stacks.take_unit(casualty).map_err(|_| CombatError::BadCasualties)?;
        }

        let empty = stacks.is_empty();
        if empty {
            self.board.layer_mut(layer).remove(&territory_id);
        }
        Ok(())
    }

    pub(crate) fn collect_income(&mut self) {
        let mut income = 0u16;
        for (territory, owner) in &self.control {
            if owner.id == self.current_power.id {
                income += territory.ipc_value;
            }
        }
        let power = self.current_power;
        let wallet = self.ipc_mut_of(power);
        *wallet = wallet.saturating_add(income);
    }
}

#[cfg(test)]
mod tests {
    use super::super::catalog::{PowerId, TerritoryId, UnitId};
    use super::super::stack::UnitStack;
    use super::*;
    use crate::action::{NextPhaseError, TurnPhase};
    use crate::domain::UnitDef;
    use crate::domain::api::convert::{wire_stack_carrier, wire_stack_new};
    use crate::domain::api::openapi_gen::{Alliance, CombatStats, HitConstraint, Power, Territory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::loaded::LoadedRuleset;
    use crate::test_support::ids::*;
    use crate::test_support::{empty_combat_move, transport};

    #[test]
    fn from_example_tiny() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let state = GameState::from_loaded(catalogs, ruleset);

        assert_eq!(state.owner(TerritoryId::new(EASTLAND)).unwrap().id, PowerId::new(RED));
        assert_eq!(state.owner(TerritoryId::new(WESTLAND)).unwrap().id, PowerId::new(BLUE));
        assert_eq!(state.owner(TerritoryId::new(NARROW_SEA)), None);

        let east = state.board.stacks_in(TerritoryId::new(EASTLAND));
        assert_eq!(east.len(), 2);
        assert!(east.iter().any(|s| { s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(INFANTRY) && s.count == 3 }));
        assert!(east.iter().any(|s| { s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(FIGHTER) && s.count == 1 }));

        let west = state.board.stacks_in(TerritoryId::new(WESTLAND));
        assert_eq!(west.len(), 1);
        assert_eq!(west[0].power.id, PowerId::new(BLUE));
        assert_eq!(west[0].unit.id, UnitId::new(INFANTRY));
        assert_eq!(west[0].count, 2);
        assert!(west[0].abilities.fuel.is_none());

        let sea = state.board.stacks_in(TerritoryId::new(NARROW_SEA));
        assert_eq!(sea.len(), 1);
        assert_eq!(sea[0].power.id, PowerId::new(BLUE));
        assert_eq!(sea[0].unit.id, UnitId::new(TRANSPORT));
        assert_eq!(sea[0].count, 1);

        assert_eq!(state.ipc_of(PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)))), 20);
        assert_eq!(state.ipc_of(PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)))), 18);
        assert_eq!(state.current_power().id, PowerId::new(RED));
        assert_eq!(state.phase, TurnPhase::Purchase);
        assert!(state.pending_purchases.is_empty());
    }

    #[test]
    fn is_territory_hostile_land_by_control_and_sea_by_enemy_units() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let mut state = GameState::from_loaded(catalogs, &loaded.ruleset);
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let eastland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let westland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(WESTLAND)));
        let narrow_sea = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(NARROW_SEA)));

        assert!(!state.is_territory_hostile(eastland, red));
        assert!(state.is_territory_hostile(westland, red));
        assert!(!state.is_territory_hostile(narrow_sea, red));

        assert!(state.is_territory_hostile(eastland, blue));
        assert!(!state.is_territory_hostile(westland, blue));
        assert!(!state.is_territory_hostile(narrow_sea, blue));

        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        state.board.add_stack(narrow_sea, UnitStack::new(blue, destroyer, 1)).unwrap();
        assert!(state.is_territory_hostile(narrow_sea, red));
        assert!(state.is_territory_attackable(narrow_sea, red));
        assert!(!state.is_territory_attackable(eastland, red));
        assert!(state.is_territory_attackable(westland, red));
    }

    #[test]
    fn is_territory_friendly_land_by_alliance_and_sea_by_no_enemy_units() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let mut state = GameState::from_loaded(catalogs, &loaded.ruleset);
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let eastland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(EASTLAND)));
        let westland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(WESTLAND)));
        let narrow_sea = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(NARROW_SEA)));

        assert!(state.is_territory_friendly(eastland, red));
        assert!(!state.is_territory_friendly(westland, red));
        // Blue's starting transport is Passive (not hostile to red) but still an enemy unit.
        assert!(!state.is_territory_friendly(narrow_sea, red));
        assert!(state.is_territory_friendly(narrow_sea, blue));

        assert!(!state.is_territory_friendly(eastland, blue));
        assert!(state.is_territory_friendly(westland, blue));

        state.board.stacks_mut().remove(&narrow_sea.id);
        assert!(state.is_territory_friendly(narrow_sea, red));
        assert!(state.is_territory_friendly(narrow_sea, blue));

        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        state.board.add_stack(narrow_sea, UnitStack::new(blue, destroyer, 1)).unwrap();
        assert!(!state.is_territory_friendly(narrow_sea, red));
        assert!(state.is_territory_friendly(narrow_sea, blue));
    }

    #[test]
    fn is_territory_owned_by_requires_exact_power() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let state = GameState::from_loaded(catalogs, &loaded.ruleset);
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));

        assert!(state.is_territory_owned_by(TerritoryId::new(EASTLAND), red));
        assert!(!state.is_territory_owned_by(TerritoryId::new(EASTLAND), blue));
        assert!(!state.is_territory_owned_by(TerritoryId::new(WESTLAND), red));
        assert!(state.is_territory_owned_by(TerritoryId::new(WESTLAND), blue));
        assert!(!state.is_territory_owned_by(TerritoryId::new(NARROW_SEA), red));
    }

    #[test]
    fn is_territory_attackable_counts_passive_enemy_units() {
        const SUBMARINE_UNIT: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "passive-enemy-attackable",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Submarine",
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Submersible), UnitAbility::named(UnitAbilityTag::Passive)],
            )],
            vec![Territory::sea("Sea A")],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![(0u16, wire_stack_new(BLUE, SUBMARINE_UNIT, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("passive-enemy-attackable ruleset");
        let catalogs = &loaded.catalogs;
        let state = GameState::from_loaded(catalogs, &loaded.ruleset);
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let sea = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(0)));

        assert!(!state.is_territory_hostile(sea, red));
        assert!(!state.is_territory_friendly(sea, red));
        assert!(state.is_territory_attackable(sea, red));
    }

    #[test]
    fn wrong_phase_action_is_rejected() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let err = state.play_wire(catalogs, ruleset, &empty_combat_move()).unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::Purchase,
                got: TurnPhase::CombatMove,
            }
        );
    }

    #[test]
    fn keeps_generic_and_carrier_stacks_distinct() {
        let loaded = LoadedRuleset::from_parts(
            "special",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 10)],
            vec![
                Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
                transport(),
            ],
            vec![Territory::land("Home", 1, RED), Territory::sea("Coast")],
            vec![],
            vec![(0u16, 1u16)],
            vec![
                (0u16, wire_stack_new(RED, INFANTRY, 2)),
                (1u16, wire_stack_carrier(RED, CARGO_SHIP, Vec::new())),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("carrier cargo stacks are distinct from generic stacks");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;

        let state = GameState::from_loaded(catalogs, ruleset);
        assert_eq!(state.board.stacks_in(TerritoryId::new(0)).len(), 1);
        assert_eq!(state.board.stacks_in(TerritoryId::new(1)).len(), 1);
        assert!(state.board.stacks_in(TerritoryId::new(0))[0].abilities.fuel.is_none());
        assert!(state.board.stacks_in(TerritoryId::new(1))[0].abilities.cargo.is_some());
    }

    #[test]
    fn repair_sustained_damage_clears_damaged_battleships_and_merges() {
        let loaded = LoadedRuleset::from_parts(
            "repair-bb",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![Unit::new(
                "Battleship",
                UnitDomain::Sea,
                CombatStats::new(4, 4, 2, 20),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::SustainDamage)],
            )],
            vec![Territory::sea("Sea Zone")],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![(0u16, wire_stack_new(RED, 0u16, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("repair-bb ruleset");
        let catalogs = &loaded.catalogs;
        let mut state = GameState::from_loaded(catalogs, &loaded.ruleset);
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let sea = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(0)));

        // Leave one undamaged and one damaged of the same identity after repair merge.
        state.board.add_stack(sea, UnitStack::new(red, battleship, 1).with_sustain_damage(true)).unwrap();
        assert_eq!(state.board.stacks_in(TerritoryId::new(0)).len(), 2);

        state.board.repair_sustained_damage();

        let stacks = state.board.stacks_in(TerritoryId::new(0));
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count, 2);
        assert_eq!(stacks[0].abilities.sustain_damage, Some(false));
    }
}
