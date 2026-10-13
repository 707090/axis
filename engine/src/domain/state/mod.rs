use crate::domain::catalog::Resolve;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::active_battle::ActiveBattle;
use super::board::BoardTopology;
use super::catalog::{AllianceId, Catalogs, Power, PowerId, TechId, Territory, TerritoryId};
use super::ruleset::Ruleset;
use super::stack::{BattleSide, BoardLayer, BoardPlacements, UnitStack, UnitStackSlice, empty_board_placements};
use super::structure::{PlacedStructures, StructureStack};
use super::territory_status;
use super::turn_history::TurnHistory;
use crate::domain::api::openapi_gen::{TerritoryKind, TerritoryTrait, UnitAbilityTag};
use crate::domain::combat::BattleKind;
use crate::domain::combat::CombatError;
use crate::domain::phase::TurnPhase;
use crate::domain::purchases::Purchases;
use crate::domain::tech::{owned_techs, war_bonds_bonus_ipc};
use crate::random::GameRng;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState {
    /// Catalogs this state was built from -- ambient access for business logic that only has
    /// `&GameState`/`&self` in scope, so it doesn't need `&Catalogs` threaded through its own
    /// signature. Cheap to hold and clone (an `Arc`, not a deep copy).
    pub catalogs: Arc<Catalogs>,
    pub control: BTreeMap<TerritoryId, PowerId>,
    /// Unit placements by [`BoardLayer`]. Overlay layers flatten into Default on combat phase exit only.
    pub board: BoardPlacements,
    pub structures: PlacedStructures,
    pub ipc: BTreeMap<PowerId, u16>,
    pub(crate) current_power: PowerId,
    pub phase: TurnPhase,
    pub pending_purchases: Purchases,
    /// Technologies owned by each power (keyed by power catalog id).
    pub techs: BTreeMap<PowerId, BTreeSet<TechId>>,
    pub active_battle: Option<ActiveBattle>,
    pub turn_history: TurnHistory,
}

impl<'a> GameState {
    pub fn from_game_config(catalogs: &Catalogs, ruleset: &Ruleset) -> Self {
        let mut control = BTreeMap::new();
        for territory_id in catalogs.iter_territories() {
            let territory = territory_id.resolve(&catalogs);
            if let Some(owner) = territory.original_owner {
                control.insert(territory_id, owner.id);
            }
        }
        let ipc: BTreeMap<PowerId, u16> = {
            let mut ipc = BTreeMap::new();
            for power_id in catalogs.iter_powers() {
                let power = power_id.resolve(&catalogs);
                ipc.insert(power.id, power.starting_ipc);
            }
            ipc
        };

        let mut board = empty_board_placements();
        board[BoardLayer::Default] = ruleset.unit_setup.clone();
        let structures = ruleset.structure_setup.clone();

        let current_power = catalogs.iter_powers().next().expect("catalogs validate non-empty powers");
        let turn_history = TurnHistory::begin_turn(
            &control,
            &board,
            *current_power.resolve(&catalogs),
            catalogs.iter_territories().map(|id| *id.resolve(&catalogs)),
            catalogs,
        );

        Self {
            catalogs: Arc::new(catalogs.clone()),
            control,
            board,
            structures,
            ipc,
            current_power,
            phase: TurnPhase::Purchase,
            pending_purchases: Purchases::new(),
            techs: BTreeMap::new(),
            active_battle: None,
            turn_history,
        }
    }

    /// Rebuild live state from catalog-resolved components (OpenAPI wire decode).
    pub fn from_parts(
        catalogs: &Catalogs,
        control: BTreeMap<TerritoryId, PowerId>,
        board: BoardPlacements,
        structures: PlacedStructures,
        ipc: BTreeMap<PowerId, u16>,
        current_power: PowerId,
        phase: TurnPhase,
        pending_purchases: Purchases,
        techs: BTreeMap<PowerId, BTreeSet<TechId>>,
        active_battle: Option<ActiveBattle>,
        turn_history: TurnHistory,
    ) -> Self {
        Self {
            catalogs: Arc::new(catalogs.clone()),
            control,
            board,
            structures,
            ipc,
            current_power,
            phase,
            pending_purchases,
            techs,
            active_battle,
            turn_history,
        }
    }

    pub fn owner(&self, territory: TerritoryId) -> Option<Power> {
        territory_status::owner(&self.control, territory).map(|id| *id.resolve(&self.catalogs))
    }

    /// Whether `territory` is currently controlled by `power` (exact power, not merely same alliance).
    pub fn is_territory_owned_by(&self, territory: TerritoryId, power: PowerId) -> bool {
        territory_status::is_territory_owned_by(&self.control, territory, power)
    }

    /// Whether `territory` is hostile to `to_power`.
    ///
    /// On land, hostile means controlled by a power outside `to_power`'s alliance.
    /// On sea, hostile means the zone contains non-[`Passive`](crate::domain::api::openapi_gen::UnitAbilityTag::Passive) enemy units.
    pub fn is_territory_hostile(&self, territory: Territory, to_power: Power) -> bool {
        territory_status::is_territory_hostile(&self.control, &self.board, territory, to_power, &self.catalogs)
    }

    /// Whether `territory` is friendly to `to_power`.
    ///
    /// On land, friendly means controlled by a power in `to_power`'s alliance.
    /// On sea, friendly is the complement of [`is_territory_hostile`](Self::is_territory_hostile):
    /// the zone contains no non-[`Passive`](crate::domain::api::openapi_gen::UnitAbilityTag::Passive) enemy units.
    pub fn is_territory_friendly(&self, territory: Territory, to_power: Power) -> bool {
        territory_status::is_territory_friendly(&self.control, &self.board, territory, to_power, &self.catalogs)
    }

    /// Whether `territory` contains enemy units that `to_power` may attack.
    ///
    /// Unlike [`is_territory_hostile`](Self::is_territory_hostile), this only
    /// considers units present in the territory, including
    /// [`Passive`](crate::domain::api::openapi_gen::UnitAbilityTag::Passive) enemy units.
    pub fn is_territory_attackable(&self, territory: Territory, to_power: PowerId) -> bool {
        territory_status::is_territory_attackable(&self.board, territory, to_power, &self.catalogs)
    }

    /// Active power for this turn. Always a valid catalog power with an IPC wallet.
    pub fn current_power(&self) -> Power {
        *self.current_power.resolve(&self.catalogs)
    }

    /// Land territory with [`TerritoryTrait::Capital`] whose [`TerritoryDef::original_owner`] is `power`.
    pub fn capital_of(&self, power: PowerId) -> Option<Territory> {
        self.control
            .keys()
            .map(|&id| id.resolve(&self.catalogs))
            .find(|territory| territory.has_trait(TerritoryTrait::Capital) && territory.original_owner.is_some_and(|owner| owner.id == power))
            .copied()
    }

    /// Whether `power`'s capital is controlled by that power (or no capital exists).
    pub fn capital_controlled_by_original_owner(&self, power: Power) -> bool {
        let Some(capital) = self.capital_of(power.id) else {
            return true;
        };
        self.owner(capital.id) == Some(power)
    }

    /// Seat entitled to submit the next phase action (for auth / client signing).
    ///
    /// Defender-controlled combat phases use [`ActiveBattle::defender_actor`];
    /// [`TurnPhase::CommitInterceptors`] and [`TurnPhase::StrandedAircraftLanding`] use the
    /// power embedded in the phase; all other phases use [`Self::current_power`].
    pub fn acting_power(&self) -> Power {
        use crate::domain::phase::{CombatStep, SbrRaidStep, TurnPhase};
        use crate::domain::stack::BattleSide;
        match self.phase {
            TurnPhase::Combat {
                step: CombatStep::Submerge {
                    battleside: BattleSide::Defender,
                },
            }
            | TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    ..
                },
            }
            | TurnPhase::Combat {
                step: CombatStep::BombardCasualties,
            }
            | TurnPhase::StrategicBombing {
                step: SbrRaidStep::DefenderCasualties,
            } => self.active_battle.as_ref().map(|battle| *battle.defender_actor.resolve(&self.catalogs)).unwrap_or(self.current_power()),
            TurnPhase::CommitInterceptors { power } | TurnPhase::StrandedAircraftLanding { power } => self
                .control
                .values()
                .any(|&id| id == power)
                .then(|| *power.resolve(&self.catalogs))
                .or_else(|| {
                    self.board
                        .stacks()
                        .values()
                        .flat_map(|stacks| stacks.iter().map(|stack| stack.power))
                        .any(|p| p == power)
                        .then(|| *power.resolve(&self.catalogs))
                })
                .unwrap_or(self.current_power()),
            _ => self.current_power(),
        }
    }

    /// Powers that own BomberInterceptor fighters on Default in a pending-SBR territory on the
    /// defending side (enemy of the current attacker). Ordered by lowest [`PowerId`] first.
    ///
    /// Only meaningful when the game has entered [`TurnPhase::CommitInterceptors`] (SBR escorts /
    /// interceptors optional rule on). Combat move skips that phase when the option is off.
    pub fn powers_needing_sbr_interceptor_commit(&self, board: &BoardTopology) -> Vec<Power> {
        let attacker = self.current_power;
        let mut owners = BTreeSet::<Power>::new();
        for battle in self.pending_battles(board) {
            if battle.kind != BattleKind::StrategicBombing {
                continue;
            }
            for stack in
                self.board.stacks_in(battle.territory).filter_units(&self.catalogs, BattleSide::defending(attacker) & UnitAbilityTag::BomberInterceptor)
            {
                owners.insert(*stack.power.resolve(&self.catalogs));
            }
        }
        owners.into_iter().collect()
    }

    pub fn active_battle_stacks(&self) -> Option<&[UnitStack]> {
        let battle = self.active_battle.as_ref()?;
        Some(if battle.kind == BattleKind::StrategicBombing {
            self.board.stacks_in_airspace(battle.territory)
        } else {
            // Prefer owned merge via active_battle_stacks_owned for Default∪Beaches.
            // Borrowed view is Default-only; callers that need beaches must use owned.
            self.board.stacks_in(battle.territory)
        })
    }

    pub(crate) fn active_battle_stacks_owned(&self) -> Result<Vec<UnitStack>, CombatError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        Ok(if battle.kind == BattleKind::StrategicBombing {
            self.board.stacks_in_airspace(battle.territory).to_vec()
        } else {
            self.board.fighting_stacks_at(battle.territory)
        })
    }

    /// Overland (Default-layer) attackers in the active battle territory.
    pub(crate) fn active_battle_default_attacker_stacks(&self) -> impl Iterator<Item = &UnitStack> + '_ {
        let territory = self.active_battle.as_ref().map(|battle| battle.territory);
        territory.into_iter().flat_map(|territory| self.board.stacks_in(territory).filter_units(&self.catalogs, BattleSide::attacking(self.current_power)))
    }

    pub fn structure_at(&self, territory: TerritoryId) -> Option<StructureStack> {
        self.structures.get(&territory).cloned()
    }

    pub fn ipc_of(&self, power: PowerId) -> u16 {
        *self.ipc.get(&power).expect("valid power has IPC wallet")
    }

    pub(crate) fn ipc_mut_of(&mut self, power: PowerId) -> &mut u16 {
        self.ipc.get_mut(&power).expect("valid power has IPC wallet")
    }

    /// Sea zone where the active power has transports that unloaded into hostile adjacent land
    /// a — subsumed into the invaded land's own pending battle rather than listed separately (see `pending_battles`).
    pub(crate) fn is_amphibious_assault_sea_zone(&self, sea: &Territory) -> bool {
        sea.kind == TerritoryKind::Sea && self.turn_history.combat_unloads.iter().any(|(from, _, _)| from == &sea.id)
    }

    /// Sea zones the active power unloaded combat units into `land` from this turn — contested or
    /// not. This is what makes `land` "an amphibious assault target"; whether any of those zones
    /// still needs a sea battle fought is a separate question (see `next_contested_invading_sea`).
    pub(crate) fn invading_sea_zones<'b>(&'b self, land: TerritoryId, board: &'b BoardTopology) -> impl Iterator<Item = TerritoryId> + 'b {
        board.neighbors(land).iter().copied().filter(move |&sea| self.turn_history.combat_unloaded_between(sea, land))
    }

    pub(crate) fn was_amphibious_assault_target(&self, land: TerritoryId, board: &BoardTopology) -> bool {
        self.invading_sea_zones(land, board).next().is_some()
    }

    // TODO: hardcoded to lowest territory id; should let the player choose which
    // contested invading sea zone to resolve first when a land has more than one.
    pub(crate) fn next_contested_invading_sea(&self, land: TerritoryId, board: &BoardTopology) -> Option<Territory> {
        self.invading_sea_zones(land, board).filter(|&sea| self.is_battle_contested(sea)).map(|sea_id| board.territory(sea_id)).next()
    }

    /// The next concrete step to resolve `land`'s amphibious assault: another contested invading
    /// sea zone, or (once those are clear — including immediately, if none were ever contested)
    /// the land battle itself if it's still contested or still needs a trivial capture.
    /// `None` once the whole assault is done.
    pub(crate) fn next_amphibious_step(&self, land: Territory, board: &BoardTopology) -> Option<Territory> {
        if let Some(sea) = self.next_contested_invading_sea(land.id, board) {
            Some(sea)
        } else if self.is_battle_contested(land.id) || self.is_trivial_land_takeover(land) {
            Some(land)
        } else {
            None
        }
    }

    /// Physical co-presence of attackers and defenders (any abilities).
    pub(crate) fn is_contested(&self, territory: TerritoryId) -> bool {
        let attackers_on_default = self.board.stacks_in(territory).filter_units(&self.catalogs, BattleSide::attacking(self.current_power)).has_any();
        let attackers_on_beaches = self.board.stacks_in_beaches(territory).filter_units(&self.catalogs, BattleSide::attacking(self.current_power)).has_any();
        let defenders = self.board.stacks_in(territory).filter_units(&self.catalogs, BattleSide::defending(self.current_power)).has_any();
        (attackers_on_default || attackers_on_beaches) && defenders
    }

    /// Whether `territory` should open a pending battle.
    ///
    /// Same as [`Self::is_contested`] except Passive-only defender contests are suppressed when
    /// the territory is listed in [`TurnHistory::disengaged_territories`].
    pub(crate) fn is_battle_contested(&self, territory: TerritoryId) -> bool {
        let all_passive =
            !self.board.stacks_in(territory).filter_units(&self.catalogs, BattleSide::defending(self.current_power) & !UnitAbilityTag::Passive).has_any();
        self.is_contested(territory) && (!all_passive || !self.turn_history.is_disengaged(territory))
    }

    pub(crate) fn remove_matching_in_active_battle(&mut self, stack: &UnitStack) -> Result<(), CombatError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        // SBR → StructureAirspace; else Default (beaches wiring is later plan).
        let layer = if battle.kind == BattleKind::StrategicBombing {
            BoardLayer::StructureAirspace
        } else {
            BoardLayer::Default
        };
        self.remove_matching_in_active_battle_at_layer(layer, stack)
    }

    pub(crate) fn remove_matching_in_active_battle_at_layer(&mut self, layer: BoardLayer, stack: &UnitStack) -> Result<(), CombatError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        let territory = battle.territory;
        self.board.remove_matching_in_layer(layer, territory, stack).map_err(|_| CombatError::BadCasualties)
    }

    pub(crate) fn collect_income(&mut self, rng: &mut dyn GameRng) {
        // 1942 2e p.21: capital-held powers skip this phase entirely via turn routing.
        debug_assert!(
            self.capital_controlled_by_original_owner(self.current_power()),
            "collect_income must not run while the active power's capital is enemy-held"
        );
        let mut income = 0u16;
        for (&territory, &owner) in &self.control {
            if owner == self.current_power {
                income += territory.resolve(&self.catalogs).ipc_value;
            }
        }
        let owned = owned_techs(&self.techs, self.current_power).clone();
        income = income.saturating_add(war_bonds_bonus_ipc(&owned, rng));
        let wallet = self.ipc_mut_of(self.current_power);
        *wallet = wallet.saturating_add(income);
    }

    /// Alliance that meets its own VictoryCity threshold after a round wraps, if any.
    ///
    /// Candidates are alliances with `tally >= thresholds[alliance]`. No candidates → none.
    /// One candidate → that alliance. Multiple → highest VC count, then lowest catalog alliance id.
    pub(crate) fn concluding_victor(&self, thresholds: &BTreeMap<AllianceId, u16>) -> Option<AllianceId> {
        let mut tallies = BTreeMap::<AllianceId, u16>::new();
        for (&territory, &owner) in &self.control {
            if territory.resolve(&self.catalogs).has_trait(TerritoryTrait::VictoryCity) {
                *tallies.entry(owner.resolve(&self.catalogs).alliance).or_insert(0) += 1;
            }
        }
        let mut best: Option<(AllianceId, u16)> = None;
        for (&alliance, &threshold) in thresholds {
            let count = tallies.get(&alliance).copied().unwrap_or(0);
            if count < threshold {
                continue;
            }
            best = Some(match best {
                Some((best_alliance, best_count)) if best_count > count || (best_count == count && best_alliance < alliance) => (best_alliance, best_count),
                _ => (alliance, count),
            });
        }
        best.map(|(alliance, _)| alliance)
    }
}

#[cfg(test)]
mod tests {

    use crate::domain::api::openapi_gen::GameConfigOptionalRules;
    use crate::domain::catalog::Resolve;
    use crate::domain::ruleset::test::GameConfigBuilder;

    use super::super::catalog::{PowerId, TerritoryId, UnitId};
    use super::super::stack::UnitStack;
    use super::*;
    use crate::action::NextPhaseError;
    use crate::domain::api::convert::test::empty_combat_move;
    use crate::domain::api::convert::test::{wire_stack_carrier, wire_stack_new};
    use crate::domain::api::openapi_gen::GameConfig;
    use crate::domain::api::openapi_gen::{CombatStats, HitConstraint, Territory as ApiTerritory, Unit, UnitAbility, UnitAbilityTag, UnitDomain};
    use crate::domain::catalog::test::*;
    use crate::domain::phase::TurnPhase;
    use crate::random::test::TestGameRng;

    #[test]
    fn from_example_tiny() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let state = GameState::from_game_config(&catalogs, &ruleset);

        assert_eq!(state.owner(TerritoryId::new(EASTLAND)).unwrap().id, PowerId::new(RED));
        assert_eq!(state.owner(TerritoryId::new(WESTLAND)).unwrap().id, PowerId::new(BLUE));
        assert_eq!(state.owner(TerritoryId::new(NARROW_SEA)), None);

        let east = state.board.stacks_in(TerritoryId::new(EASTLAND));
        assert_eq!(east.len(), 2);
        assert!(east.iter().any(|s| { s.power == PowerId::new(RED) && s.unit == UnitId::new(INFANTRY) && s.count == 3 }));
        assert!(east.iter().any(|s| { s.power == PowerId::new(RED) && s.unit == UnitId::new(FIGHTER) && s.count == 1 }));

        let west = state.board.stacks_in(TerritoryId::new(WESTLAND));
        assert_eq!(west.len(), 1);
        assert_eq!(west[0].power, PowerId::new(BLUE));
        assert_eq!(west[0].unit, UnitId::new(INFANTRY));
        assert_eq!(west[0].count, 2);
        assert!(west[0].abilities(&catalogs).fuel().is_none());

        let sea = state.board.stacks_in(TerritoryId::new(NARROW_SEA));
        assert_eq!(sea.len(), 1);
        assert_eq!(sea[0].power, PowerId::new(BLUE));
        assert_eq!(sea[0].unit, UnitId::new(TRANSPORT));
        assert_eq!(sea[0].count, 1);

        assert_eq!(state.ipc_of(PowerId::new(RED)), 20);
        assert_eq!(state.ipc_of(PowerId::new(BLUE)), 18);
        assert_eq!(state.current_power().id, PowerId::new(RED));
        assert_eq!(state.phase, TurnPhase::Purchase);
        assert!(state.pending_purchases.is_empty());
    }

    #[test]
    fn is_territory_hostile_land_by_control_and_sea_by_enemy_units() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let eastland = TerritoryId::new(EASTLAND).resolve(&catalogs).clone();
        let westland = TerritoryId::new(WESTLAND).resolve(&catalogs).clone();
        let narrow_sea = TerritoryId::new(NARROW_SEA).resolve(&catalogs).clone();

        assert!(!state.is_territory_hostile(eastland, red));
        assert!(state.is_territory_hostile(westland, red));
        assert!(!state.is_territory_hostile(narrow_sea, red));

        assert!(state.is_territory_hostile(eastland, blue));
        assert!(!state.is_territory_hostile(westland, blue));
        assert!(!state.is_territory_hostile(narrow_sea, blue));

        let destroyer = UnitId::new(DESTROYER).resolve(&catalogs);
        state.board.add_stack(&catalogs, narrow_sea, UnitStack::new(blue, destroyer.clone(), 1)).unwrap();
        assert!(state.is_territory_hostile(narrow_sea, red));
        assert!(state.is_territory_attackable(narrow_sea, red.id));
        assert!(!state.is_territory_attackable(eastland, red.id));
        assert!(state.is_territory_attackable(westland, red.id));
    }

    #[test]
    fn is_territory_friendly_land_by_alliance_and_sea_without_enemy_surface_warships() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);
        let eastland = TerritoryId::new(EASTLAND).resolve(&catalogs).clone();
        let westland = TerritoryId::new(WESTLAND).resolve(&catalogs).clone();
        let narrow_sea = TerritoryId::new(NARROW_SEA).resolve(&catalogs).clone();

        assert!(state.is_territory_friendly(eastland, red));
        assert!(!state.is_territory_friendly(westland, red));
        // Blue's starting transport is Passive, so the sea zone is still friendly to red.
        assert!(state.is_territory_friendly(narrow_sea, red));
        assert!(state.is_territory_friendly(narrow_sea, blue));

        assert!(!state.is_territory_friendly(eastland, blue));
        assert!(state.is_territory_friendly(westland, blue));

        state.board.stacks_mut().remove(&narrow_sea.id);
        assert!(state.is_territory_friendly(narrow_sea, red));
        assert!(state.is_territory_friendly(narrow_sea, blue));

        let destroyer = UnitId::new(DESTROYER).resolve(&catalogs);
        state.board.add_stack(&catalogs, narrow_sea, UnitStack::new(blue, destroyer.clone(), 1)).unwrap();
        assert!(!state.is_territory_friendly(narrow_sea, red));
        assert!(state.is_territory_friendly(narrow_sea, blue));
    }

    #[test]
    fn is_territory_owned_by_requires_exact_power() {
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let state = GameState::from_game_config(&catalogs, &game_config.ruleset());
        let red = *PowerId::new(RED).resolve(&catalogs);
        let blue = *PowerId::new(BLUE).resolve(&catalogs);

        assert!(state.is_territory_owned_by(TerritoryId::new(EASTLAND), red.id));
        assert!(!state.is_territory_owned_by(TerritoryId::new(EASTLAND), blue.id));
        assert!(!state.is_territory_owned_by(TerritoryId::new(WESTLAND), red.id));
        assert!(state.is_territory_owned_by(TerritoryId::new(WESTLAND), blue.id));
        assert!(!state.is_territory_owned_by(TerritoryId::new(NARROW_SEA), red.id));
    }

    #[test]
    fn is_territory_attackable_counts_passive_enemy_units() {
        const SUBMARINE_UNIT: u16 = 0;
        let game_config = GameConfigBuilder::new("passive-enemy-attackable")
            .alliances(alliances_axis_allies())
            .powers(powers_red_blue())
            .units(vec![Unit::new(
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [UnitAbility::named(UnitAbilityTag::Submersible), UnitAbility::named(UnitAbilityTag::Passive)],
            )])
            .catalog_territories(vec![ApiTerritory::sea()])
            .stacks([(0u16, wire_stack_new(BLUE, SUBMARINE_UNIT, 1))])
            .expect_build("passive-enemy-attackable ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let state = GameState::from_game_config(&catalogs, &game_config.ruleset());
        let red = *PowerId::new(RED).resolve(&catalogs);
        let sea = TerritoryId::new(0).resolve(&catalogs).clone();

        assert!(!state.is_territory_hostile(sea, red));
        assert!(state.is_territory_friendly(sea, red));
        assert!(state.is_territory_attackable(sea, red.id));
    }

    #[test]
    fn wrong_phase_action_is_rejected() {
        let mut rng = TestGameRng::new();
        let game_config = GameConfig::example_tiny();
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();
        let mut state = GameState::from_game_config(&catalogs, &ruleset);
        let err = state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &empty_combat_move(), &mut rng).unwrap_err();
        assert_eq!(err, NextPhaseError::WrongPhase { expected: TurnPhase::Purchase });
    }

    #[test]
    fn keeps_generic_and_carrier_stacks_distinct() {
        let game_config = GameConfigBuilder::new("special")
            .alliances(alliances_axis())
            .powers(BTreeMap::from([(PowerId::new(0), power_red(10))]))
            .units([&UNIT_INFANTRY, &UNIT_TRANSPORT])
            .catalog_territories(vec![ApiTerritory::land(1, RED), ApiTerritory::sea()])
            .edges([(0u16, 1u16)])
            .stacks([
                (0u16, wire_stack_new(RED, INFANTRY, 2)),
                (1u16, wire_stack_carrier(RED, CARGO_SHIP, Vec::new())),
            ])
            .expect_build("carrier cargo stacks are distinct from generic stacks");
        let catalogs = game_config.try_catalogs().expect("validated");
        let ruleset = game_config.ruleset();

        let state = GameState::from_game_config(&catalogs, &ruleset);
        assert_eq!(state.board.stacks_in(TerritoryId::new(0)).len(), 1);
        assert_eq!(state.board.stacks_in(TerritoryId::new(1)).len(), 1);
        assert!(state.board.stacks_in(TerritoryId::new(0))[0].abilities(&catalogs).fuel().is_none());
        assert!(state.board.stacks_in(TerritoryId::new(1))[0].abilities(&catalogs).cargo().is_some());
    }

    #[test]
    fn repair_sustained_damage_clears_damaged_battleships_and_merges() {
        let game_config = GameConfigBuilder::new("repair-bb")
            .alliances(alliances_axis())
            .powers(powers_red())
            .units([&UNIT_BATTLESHIP])
            .catalog_territories(vec![ApiTerritory::sea()])
            .stacks([(0u16, wire_stack_new(RED, 0u16, 1))])
            .expect_build("repair-bb ruleset");
        let catalogs = game_config.try_catalogs().expect("validated");
        let mut state = GameState::from_game_config(&catalogs, &game_config.ruleset());
        let red = *PowerId::new(RED).resolve(&catalogs);
        let battleship = UnitId::new(0).resolve(&catalogs);
        let sea = TerritoryId::new(0).resolve(&catalogs).clone();

        // Leave one undamaged and one damaged of the same identity after repair merge.
        let mut damaged_battleship = UnitStack::new(red, battleship.clone(), 1);
        *damaged_battleship.abilities_mut(&catalogs).sustain_damage_mut().expect("battleship sustains damage") = true;
        state.board.add_stack(&catalogs, sea, damaged_battleship).unwrap();
        assert_eq!(state.board.stacks_in(TerritoryId::new(0)).len(), 2);

        state.board.repair_sustained_damage(&catalogs);

        let stacks = state.board.stacks_in(TerritoryId::new(0));
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count, 2);
        assert_eq!(stacks[0].abilities(&catalogs).sustain_damage(), Some(false));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
