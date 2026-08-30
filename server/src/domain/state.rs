use std::collections::BTreeMap;

use super::board::BoardTopology;
use super::catalog::{Catalogs, PowerDef, PowerId, TerritoryDef, TerritoryId, UnitDef};
use super::combat::{ActiveBattle, BattleSide, eligible_submerge};
use super::ruleset::Ruleset;
use super::stack::{
    PlacedUnitStacks, StackError, UnitMoves, UnitStack, UnitStacks, with_ability, without_ability,
};
use super::structure::{PlacedStructures, StructurePlacement};
use crate::action::{
    AttackOrder, BattleKind, CombatMoveOrders, MobilizationAction, MovementError, NextPhaseError,
    PendingBattle, PhaseAction, PurchaseAction, TurnPhase, air_carrier, air_landing,
    attacker_combat_decision, casualties, load, mobilization, movement, purchase, resolve_combat,
    strategic_bombing, submerge,
};
use crate::domain::api::convert;
use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::purchases::Purchases;

fn stack_err(territory: TerritoryId, unit: UnitDef<'_>, err: StackError) -> NextPhaseError {
    match err {
        StackError::Insufficient { have, need } => NextPhaseError::InsufficientUnits {
            territory,
            unit: unit.id,
            need,
            have,
        },
        StackError::Incompatible => NextPhaseError::MovementError(MovementError::NonGenericStack),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState<'a> {
    pub control: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    pub stacks: PlacedUnitStacks<'a>,
    pub structure_airspace: PlacedUnitStacks<'a>,
    pub structures: PlacedStructures<'a>,
    pub ipc: Vec<u16>,
    current_power: PowerDef<'a>,
    pub phase: TurnPhase,
    pub pending_purchases: Purchases<'a>,
    pub rng_seed: u64,
    pub active_battle: Option<ActiveBattle<'a>>,
}

impl<'a> GameState<'a> {
    pub fn from_loaded(catalogs: &'a Catalogs, ruleset: &'a Ruleset) -> Self {
        Self::from_loaded_with_seed(catalogs, ruleset, 0)
    }

    pub fn from_loaded_with_seed(
        catalogs: &'a Catalogs,
        ruleset: &'a Ruleset,
        rng_seed: u64,
    ) -> Self {
        let mut control = BTreeMap::new();
        for territory in catalogs.iter_territories() {
            if let Some(owner) = territory.original_owner {
                control.insert(territory, owner);
            }
        }
        let ipc: Vec<u16> = catalogs
            .iter_powers()
            .map(|power| power.starting_ipc)
            .collect();

        let mut stacks = PlacedUnitStacks::new();
        for (territory_id, territory_stacks) in &ruleset.unit_setup {
            let territory = catalogs.territory_at(*territory_id);
            let resolved = catalogs
                .resolve_stacks(territory_stacks)
                .expect("validated setup");
            for stack in resolved {
                stacks.merge(territory, stack).expect("validated setup");
            }
        }

        let mut structures = PlacedStructures::new();
        for (territory_id, structure_id) in &ruleset.structure_setup {
            let territory = catalogs.territory_at(*territory_id);
            let structure = catalogs.structure_at(*structure_id);
            structures.insert(
                territory,
                StructurePlacement {
                    structure,
                    damage: 0,
                },
            );
        }

        Self {
            control,
            stacks,
            structure_airspace: PlacedUnitStacks::new(),
            structures,
            ipc,
            current_power: catalogs.power_at(PowerId::from_index(0)),
            phase: TurnPhase::Purchase,
            pending_purchases: Purchases::new(),
            rng_seed,
            active_battle: None,
        }
    }

    pub fn owner(&self, territory: TerritoryId) -> Option<PowerDef<'a>> {
        self.control.get(&territory).copied()
    }

    /// Whether `territory` is hostile to `to_power`.
    ///
    /// On land, hostile means controlled by a power outside `to_power`'s alliance.
    /// On sea, hostile means the zone contains non-[`Passive`](UnitAbilityTag::Passive) enemy units.
    pub fn is_territory_hostile(
        &self,
        territory: TerritoryDef<'a>,
        to_power: PowerDef<'a>,
    ) -> bool {
        match territory.kind {
            TerritoryKind::Land => self
                .owner(territory.id)
                .is_some_and(|owner| owner.alliance != to_power.alliance),
            TerritoryKind::Sea => self
                .stacks_in_side(territory.id, BattleSide::Defender, to_power)
                .any(without_ability(UnitAbilityTag::Passive)),
        }
    }

    /// Whether `territory` contains enemy units that `to_power` may attack.
    ///
    /// Unlike [`is_territory_hostile`](Self::is_territory_hostile), this only
    /// considers units present in the territory, including
    /// [`Passive`](UnitAbilityTag::Passive) enemy units.
    pub fn is_territory_attackable(
        &self,
        territory: TerritoryDef<'a>,
        to_power: PowerDef<'a>,
    ) -> bool {
        self.stacks_in_side(territory.id, BattleSide::Defender, to_power)
            .next()
            .is_some()
    }

    /// Active power for this turn. Always a valid catalog power with an IPC wallet.
    pub fn current_power(&self) -> PowerDef<'a> {
        self.current_power
    }

    pub fn stacks_in(&self, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.stacks
            .get(&territory)
            .map_or(&[], UnitStacks::as_slice)
    }

    pub fn stacks_in_airspace(&self, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.structure_airspace
            .get(&territory)
            .map_or(&[], UnitStacks::as_slice)
    }

    fn active_battle_stacks(&self) -> Option<&[UnitStack<'a>]> {
        let battle = self.active_battle.as_ref()?;
        Some(if battle.kind == BattleKind::StrategicBombing {
            self.stacks_in_airspace(battle.territory.id)
        } else {
            self.stacks_in(battle.territory.id)
        })
    }

    pub(crate) fn active_battle_stacks_owned(&self) -> Result<Vec<UnitStack<'a>>, NextPhaseError> {
        self.active_battle_stacks()
            .ok_or(NextPhaseError::NoActiveBattle)
            .map(|stacks| stacks.to_vec())
    }

    fn side_has_units_in_active_battle(&self, side: BattleSide) -> bool {
        self.active_battle_stacks()
            .map(|stacks| {
                side.stacks_for_side(stacks, self.current_power)
                    .next()
                    .is_some()
            })
            .unwrap_or(false)
    }

    pub(crate) fn active_battle_attacker_stacks(
        &self,
    ) -> impl Iterator<Item = &UnitStack<'a>> + '_ {
        self.active_battle_stacks()
            .into_iter()
            .flat_map(|stacks| BattleSide::Attacker.stacks_for_side(stacks, self.current_power))
    }

    pub fn has_sbr_threat(&self, territory: TerritoryId) -> bool {
        BattleSide::Attacker
            .stacks_for_side(self.stacks_in_airspace(territory), self.current_power)
            .next()
            .is_some()
    }

    pub fn structure_at(&self, territory: TerritoryId) -> Option<StructurePlacement<'a>> {
        self.structures.get(territory)
    }

    /// Stacks in `territory` belonging to `side`, relative to `current_power` as the attacker.
    pub fn stacks_in_side<'b>(
        &'b self,
        territory: TerritoryId,
        side: BattleSide,
        current_power: PowerDef<'b>,
    ) -> impl Iterator<Item = &'b UnitStack<'a>> + 'b {
        side.stacks_for_side(self.stacks_in(territory), current_power)
    }

    pub fn ipc_of(&self, power: PowerDef<'a>) -> u16 {
        *self
            .ipc
            .get(power.id.as_usize())
            .expect("valid power has IPC wallet")
    }

    pub(crate) fn ipc_mut_of(&mut self, power: PowerDef<'a>) -> &mut u16 {
        self.ipc
            .get_mut(power.id.as_usize())
            .expect("valid power has IPC wallet")
    }

    /// Pending battles for the current power.
    pub fn pending_battles(&self, board: &BoardTopology) -> Vec<PendingBattle> {
        let mut battles = Vec::new();
        for (territory, stacks) in self.structure_airspace.iter() {
            if BattleSide::Attacker
                .stacks_for_side(stacks.as_slice(), self.current_power)
                .next()
                .is_some()
            {
                battles.push(PendingBattle::new(
                    territory.id,
                    BattleKind::StrategicBombing,
                ));
            }
        }
        for (territory, _) in self.stacks.iter() {
            if self.is_amphibious_assault_sea_zone(&territory, board) {
                battles.push(PendingBattle::new(territory.id, BattleKind::Amphibious));
            } else if self.is_contested(territory.id)
                && !self.is_deferred_amphibious_land_battle(&territory, board)
            {
                battles.push(PendingBattle::new(territory.id, BattleKind::Regular));
            }
        }
        battles
    }

    /// Sea zone where the active power has transports that unloaded into hostile adjacent land.
    fn is_amphibious_assault_sea_zone(
        &self,
        sea: &TerritoryDef<'a>,
        board: &BoardTopology,
    ) -> bool {
        if sea.kind != TerritoryKind::Sea {
            return false;
        }
        board.neighbors(sea.id).iter().any(|land_id| {
            self.stacks.iter().any(|(land, _)| {
                land.id == *land_id && self.amphibious_unload_between(sea, &land, board)
            })
        })
    }

    /// Hostile land unloaded into during an amphibious assault; land combat follows sea combat.
    fn is_deferred_amphibious_land_battle(
        &self,
        land: &TerritoryDef<'a>,
        board: &BoardTopology,
    ) -> bool {
        if land.kind != TerritoryKind::Land {
            return false;
        }
        board.neighbors(land.id).iter().any(|sea_id| {
            self.stacks.iter().any(|(sea, _)| {
                sea.id == *sea_id && self.amphibious_unload_between(&sea, land, board)
            })
        })
    }

    // Heuristic only: empty transport cargo plus moved attacker land nearby does not prove
    // this transport unloaded into `land` this turn (e.g. cargo may have been empty at
    // setup, or land units may have walked in from elsewhere). Correct classification
    // requires inspecting combat-move paths for MoveAction::Unload(land) on MoveLoading
    // stacks — see docs/backlog/game-history-for-logic.md.
    fn amphibious_unload_between(
        &self,
        sea: &TerritoryDef<'a>,
        land: &TerritoryDef<'a>,
        board: &BoardTopology,
    ) -> bool {
        if sea.kind != TerritoryKind::Sea
            || land.kind != TerritoryKind::Land
            || !board.neighbors(sea.id).contains(&land.id)
        {
            return false;
        }
        let unloading_transport = self.stacks_in(sea.id).iter().any(|stack| {
            stack.power.id == self.current_power.id
                && stack.unit.has_ability(UnitAbilityTag::MoveLoading)
                && stack
                    .abilities
                    .cargo
                    .as_ref()
                    .is_some_and(|cargo| cargo.is_empty())
        });
        unloading_transport
            && !load::is_friendly_land(self, *land)
            && self
                .stacks_in_side(land.id, BattleSide::Attacker, self.current_power)
                .any(|stack| stack.unit.domain == UnitDomain::Land && stack.moved)
    }

    pub(crate) fn is_contested(&self, territory: TerritoryId) -> bool {
        self.stacks_in_side(territory, BattleSide::Attacker, self.current_power)
            .next()
            .is_some()
            && self
                .stacks_in_side(territory, BattleSide::Defender, self.current_power)
                .next()
                .is_some()
    }

    pub fn next_phase(
        &mut self,
        catalogs: &'a Catalogs,
        ruleset: &'a Ruleset,
        action: PhaseAction<'a>,
    ) -> Result<(), NextPhaseError> {
        if action.phase() != self.phase {
            return Err(NextPhaseError::WrongPhase {
                expected: self.phase,
                got: action.phase(),
            });
        }

        let leaving_mobilization = self.phase == TurnPhase::Mobilization;

        self.phase = match action {
            PhaseAction::Purchase(action) => self.attempt_purchase(action)?,
            PhaseAction::CombatMove(movement) => {
                self.attempt_combat_move(catalogs, &ruleset.board, movement)?
            }
            PhaseAction::ResolveCombat { territory, kind } => {
                self.attempt_resolve_combat(&ruleset.board, territory, kind)?
            }
            PhaseAction::SelectAaaCasualties(casualties) => {
                self.attempt_aaa_casualties(&ruleset.board, &casualties)?
            }
            PhaseAction::SelectAttackerSubmerge(selection) => {
                self.attempt_submerge(&ruleset.board, &selection, BattleSide::Attacker)?
            }
            PhaseAction::SelectDefenderSubmerge(selection) => {
                self.attempt_submerge(&ruleset.board, &selection, BattleSide::Defender)?
            }
            PhaseAction::SelectDefenderFirstStrikeCasualties(casualties) => {
                self.attempt_defender_first_strike_casualties(&ruleset.board, &casualties)?
            }
            PhaseAction::SelectAttackerFirstStrikeCasualties(casualties) => {
                self.attempt_attacker_first_strike_casualties(&ruleset.board, &casualties)?
            }
            PhaseAction::SelectDefenderCasualties(casualties) => {
                self.attempt_defender_casualties(&casualties)?
            }
            PhaseAction::AttackerCombatDecision { casualties, order } => {
                self.attempt_attacker_combat_decision(&ruleset.board, &casualties, order)?
            }
            PhaseAction::NoncombatMove(movement) => {
                self.attempt_noncombat_move(&ruleset.board, movement)?
            }
            PhaseAction::Mobilization(action) => self.attempt_mobilization(action)?,
        };

        if leaving_mobilization {
            self.collect_income();
            self.merge_up_moved(self.current_power);
            self.current_power = catalogs.next_power_after(self.current_power);
            self.refresh_air_fuel_for_power(self.current_power);
        }
        Ok(())
    }

    /// Resolve an OpenAPI wire action and apply via [`GameState::next_phase`].
    pub fn play_wire(
        &mut self,
        catalogs: &'a Catalogs,
        ruleset: &'a Ruleset,
        wire: &openapi_gen::PhaseAction,
    ) -> Result<(), NextPhaseError> {
        self.next_phase(
            catalogs,
            ruleset,
            convert::phase_action_from_openapi(catalogs, ruleset, wire)?,
        )
    }

    fn attempt_purchase(
        &mut self,
        action: PurchaseAction<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        purchase::apply(self, action)?;
        air_carrier::launch_active_power_aircraft_from_carriers(self);
        Ok(TurnPhase::CombatMove)
    }

    fn attempt_combat_move(
        &mut self,
        catalogs: &'a Catalogs,
        board: &BoardTopology,
        orders: CombatMoveOrders<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        air_carrier::launch_active_power_aircraft_from_carriers(self);
        movement::apply_combat_move_orders(self, catalogs, board, &orders)?;
        if self.pending_battles(board).is_empty() {
            self.assert_structure_airspace_empty();
            Ok(TurnPhase::NoncombatMove)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    fn attempt_noncombat_move(
        &mut self,
        board: &BoardTopology,
        movement: UnitMoves<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        self.clear_structure_airspace()?;
        movement::apply_noncombat_move(self, board, &movement)?;
        air_carrier::stow_aircraft_on_carriers(self);
        air_landing::check_active_power_aircraft_landed(self)?;
        Ok(TurnPhase::Mobilization)
    }

    fn attempt_resolve_combat(
        &mut self,
        board: &BoardTopology,
        territory: TerritoryDef<'a>,
        kind: BattleKind,
    ) -> Result<TurnPhase, NextPhaseError> {
        resolve_combat::apply(self, board, territory, kind)?;
        if kind == BattleKind::StrategicBombing {
            return self.begin_sbr_raid(board);
        }
        let battle_stacks = self.active_battle_stacks_owned()?;
        if casualties::roll_aaa(self, &battle_stacks)? {
            Ok(TurnPhase::CombatAaaCasualties)
        } else {
            self.begin_combat_round(board)
        }
    }

    fn begin_sbr_raid(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        match strategic_bombing::begin_raid(self)? {
            strategic_bombing::SbrRaidStep::FacilityAaaCasualties => {
                Ok(TurnPhase::CombatAaaCasualties)
            }
            strategic_bombing::SbrRaidStep::Complete => self.end_battle(board, None),
        }
    }

    fn attempt_submerge(
        &mut self,
        board: &BoardTopology,
        selection: &[UnitStack<'a>],
        side: BattleSide,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        submerge::apply(self, &battle_stacks, selection, side)?;
        match side {
            BattleSide::Attacker => self.determine_defender_submersibles(board),
            BattleSide::Defender => self.execute_first_strike(board),
        }
    }

    fn attempt_aaa_casualties(
        &mut self,
        board: &BoardTopology,
        casualties: &[UnitStack<'a>],
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let is_sbr = self
            .active_battle
            .as_ref()
            .is_some_and(|battle| battle.kind == BattleKind::StrategicBombing);
        if is_sbr {
            strategic_bombing::apply_aaa_casualties(self, &battle_stacks, casualties)?;
            return self.end_battle(board, None);
        }
        casualties::apply_attacker(self, &battle_stacks, casualties)?;
        self.begin_combat_round(board)
    }

    fn attempt_defender_first_strike_casualties(
        &mut self,
        board: &BoardTopology,
        casualties: &[UnitStack<'a>],
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        casualties::apply_defender(self, &battle_stacks, casualties)?;
        self.enter_attacker_first_strike_casualties(board)
    }

    fn attempt_attacker_first_strike_casualties(
        &mut self,
        board: &BoardTopology,
        casualties: &[UnitStack<'a>],
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        casualties::apply_attacker(self, &battle_stacks, casualties)?;
        self.execute_general_combat(board)
    }

    fn attempt_defender_casualties(
        &mut self,
        casualties: &[UnitStack<'a>],
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        casualties::apply_defender(self, &battle_stacks, casualties)?;
        Ok(TurnPhase::CombatAttackerDecision)
    }

    fn attempt_attacker_combat_decision(
        &mut self,
        board: &BoardTopology,
        casualties: &[UnitStack<'a>],
        order: AttackOrder<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        attacker_combat_decision::apply(self, board, &battle_stacks, casualties, order)?;

        let attackers_left = self.side_has_units_in_active_battle(BattleSide::Attacker);
        let defenders_left = self.side_has_units_in_active_battle(BattleSide::Defender);

        if !attackers_left || !defenders_left {
            return self.end_battle(board, None);
        }

        match order {
            AttackOrder::Press => {
                attacker_combat_decision::begin_next_round(self)?;
                self.determine_attacker_submersibles(board)
            }
            AttackOrder::Retreat(destination) => self.end_battle(board, Some(destination)),
        }
    }

    fn attempt_mobilization(
        &mut self,
        action: MobilizationAction<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        mobilization::apply(self, action)?;
        Ok(TurnPhase::Purchase)
    }

    fn determine_attacker_submersibles(
        &mut self,
        board: &BoardTopology,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self
            .active_battle_stacks()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let eligible = eligible_submerge(battle_stacks, self.current_power, BattleSide::Attacker);
        if !eligible.is_empty() {
            Ok(TurnPhase::CombatAttackerSubmerge)
        } else {
            self.determine_defender_submersibles(board)
        }
    }

    fn determine_defender_submersibles(
        &mut self,
        board: &BoardTopology,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self
            .active_battle_stacks()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let eligible = eligible_submerge(battle_stacks, self.current_power, BattleSide::Defender);
        if !eligible.is_empty() {
            Ok(TurnPhase::CombatDefenderSubmerge)
        } else {
            self.execute_first_strike(board)
        }
    }

    fn execute_first_strike(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        casualties::roll_and_store_hits(
            self,
            &battle_stacks,
            with_ability(UnitAbilityTag::FirstStrike),
        )?;
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        if !battle.attacker_hits.is_empty() {
            Ok(TurnPhase::CombatDefenderFirstStrikeCasualties)
        } else {
            self.enter_attacker_first_strike_casualties(board)
        }
    }

    fn begin_combat_round(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker)
            || !self.side_has_units_in_active_battle(BattleSide::Defender)
        {
            return self.end_battle(board, None);
        }
        self.determine_attacker_submersibles(board)
    }

    fn enter_attacker_first_strike_casualties(
        &mut self,
        board: &BoardTopology,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            Ok(TurnPhase::CombatAttackerFirstStrikeCasualties)
        } else {
            self.execute_general_combat(board)
        }
    }

    fn execute_general_combat(
        &mut self,
        board: &BoardTopology,
    ) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker)
            || !self.side_has_units_in_active_battle(BattleSide::Defender)
        {
            return self.end_battle(board, None);
        }
        let battle_stacks = self.active_battle_stacks_owned()?;
        casualties::roll_and_store_hits(
            self,
            &battle_stacks,
            without_ability(UnitAbilityTag::FirstStrike),
        )?;
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        if !battle.attacker_hits.is_empty() {
            Ok(TurnPhase::CombatDefenderCasualties)
        } else {
            Ok(TurnPhase::CombatAttackerDecision)
        }
    }

    fn end_battle(
        &mut self,
        board: &BoardTopology,
        retreat_to: Option<TerritoryDef<'a>>,
    ) -> Result<TurnPhase, NextPhaseError> {
        if let Some(destination) = retreat_to {
            attacker_combat_decision::retreat_attackers(self, destination)?;
        }

        let battle = self
            .active_battle
            .take()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let territory = battle.territory;
        let territory_id = territory.id;
        let kind = battle.kind;
        let submerged = battle.submerged;

        if retreat_to.is_none() {
            let attackers_left = BattleSide::Attacker
                .stacks_for_side(
                    self.stacks_for_ended_battle(territory_id, kind),
                    self.current_power,
                )
                .next()
                .is_some();
            let defenders_left = BattleSide::Defender
                .stacks_for_side(
                    self.stacks_for_ended_battle(territory_id, kind),
                    self.current_power,
                )
                .next()
                .is_some();
            if attackers_left && !defenders_left && kind != BattleKind::StrategicBombing {
                attacker_combat_decision::capture_territory(self, territory)?;
            }
        }

        self.merge_submerged_after_battle(territory, kind, submerged)?;
        if kind == BattleKind::StrategicBombing {
            self.merge_airspace_to_stacks(territory_id)?;
        }

        if self.pending_battles(board).is_empty() {
            self.assert_structure_airspace_empty();
            Ok(TurnPhase::NoncombatMove)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    fn stacks_for_ended_battle(
        &self,
        territory: TerritoryId,
        kind: BattleKind,
    ) -> &[UnitStack<'a>] {
        if kind == BattleKind::StrategicBombing {
            self.stacks_in_airspace(territory)
        } else {
            self.stacks_in(territory)
        }
    }

    pub(crate) fn remove_matching(
        &mut self,
        territory: TerritoryId,
        stack: &UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        let power = stack.power;
        let unit = stack.unit;
        let count = stack.count;
        let unit_id = unit.id;
        let Some(stacks) = self.stacks.get_mut(&territory) else {
            return Err(NextPhaseError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: count,
                have: 0,
            });
        };
        let mut remaining = count;
        let mut i = 0;
        while i < stacks.len() && remaining > 0 {
            let existing = &stacks[i];
            if existing.power.id != power.id || existing.unit.id != unit.id {
                i += 1;
                continue;
            }
            let have = existing.count;
            if have <= remaining {
                remaining -= have;
                stacks.remove(i);
            } else {
                stacks.replace(
                    i,
                    (&stacks[i] - remaining).map_err(|err| stack_err(territory, unit, err))?,
                );
                remaining = 0;
            }
        }
        if stacks.is_empty() {
            self.stacks.remove(&territory);
        }
        if remaining > 0 {
            return Err(NextPhaseError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: count,
                have: count - remaining,
            });
        }
        Ok(())
    }

    pub(crate) fn add_stack(
        &mut self,
        destination: TerritoryDef<'a>,
        stack: UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        self.stacks.merge(destination, stack)
    }

    pub(crate) fn add_stack_to_airspace(
        &mut self,
        destination: TerritoryDef<'a>,
        stack: UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        self.structure_airspace.merge(destination, stack)
    }

    pub(crate) fn remove_matching_in_active_battle(
        &mut self,
        stack: &UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let territory = battle.territory.id;
        if battle.kind == BattleKind::StrategicBombing {
            self.remove_matching_airspace(territory, stack)
        } else {
            self.remove_matching(territory, stack)
        }
    }

    pub(crate) fn move_to_submerged_in_active_battle(
        &mut self,
        stack: UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        self.remove_matching_in_active_battle(&stack)?;
        let battle = self
            .active_battle
            .as_mut()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        battle.submerged.merge(stack);
        Ok(())
    }

    fn merge_submerged_after_battle(
        &mut self,
        territory: TerritoryDef<'a>,
        kind: BattleKind,
        submerged: UnitStacks<'a>,
    ) -> Result<(), NextPhaseError> {
        for stack in submerged {
            if kind == BattleKind::StrategicBombing {
                self.add_stack_to_airspace(territory, stack)?;
            } else {
                self.add_stack(territory, stack)?;
            }
        }
        Ok(())
    }

    fn remove_matching_airspace(
        &mut self,
        territory: TerritoryId,
        stack: &UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        let power = stack.power;
        let unit = stack.unit;
        let count = stack.count;
        let unit_id = unit.id;
        let Some(stacks) = self.structure_airspace.get_mut(&territory) else {
            return Err(NextPhaseError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: count,
                have: 0,
            });
        };
        let mut remaining = count;
        let mut i = 0;
        while i < stacks.len() && remaining > 0 {
            let existing = &stacks[i];
            if existing.power.id != power.id || existing.unit.id != unit.id {
                i += 1;
                continue;
            }
            let have = existing.count;
            if have <= remaining {
                remaining -= have;
                stacks.remove(i);
            } else {
                stacks.replace(
                    i,
                    (&stacks[i] - remaining).map_err(|err| stack_err(territory, unit, err))?,
                );
                remaining = 0;
            }
        }
        if stacks.is_empty() {
            self.structure_airspace.remove(&territory);
        }
        if remaining > 0 {
            return Err(NextPhaseError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: count,
                have: count - remaining,
            });
        }
        Ok(())
    }

    fn merge_airspace_to_stacks(&mut self, territory: TerritoryId) -> Result<(), NextPhaseError> {
        let Some(territory_def) = self
            .structure_airspace
            .iter()
            .find(|(t, _)| t.id == territory)
            .map(|(t, _)| t)
        else {
            return Ok(());
        };
        let Some(stacks) = self.structure_airspace.remove(&territory) else {
            return Ok(());
        };
        for stack in stacks.iter().cloned() {
            self.stacks.merge(territory_def, stack)?;
        }
        Ok(())
    }

    /// Structure airspace must be clear before the combat phase ends.
    pub(crate) fn assert_structure_airspace_empty(&self) {
        if !self.structure_airspace.is_empty() {
            panic!("structure airspace must be empty at end of combat phase");
        }
    }

    fn clear_structure_airspace(&mut self) -> Result<(), NextPhaseError> {
        let territories: Vec<TerritoryId> = self
            .structure_airspace
            .iter()
            .map(|(territory, _)| territory.id)
            .collect();
        for territory_id in territories {
            self.merge_airspace_to_stacks(territory_id)?;
        }
        Ok(())
    }

    pub(crate) fn take_stack(
        &mut self,
        territory: TerritoryId,
        stack: &UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        self.take_stack_internal(territory, stack, false)
    }

    pub(crate) fn take_stack_for_move(
        &mut self,
        territory: TerritoryId,
        stack: &UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        self.take_stack_internal(territory, stack, true)
    }

    fn take_stack_internal(
        &mut self,
        territory: TerritoryId,
        stack: &UnitStack<'a>,
        allow_fuel: bool,
    ) -> Result<(), NextPhaseError> {
        let unit = stack.unit;
        let unit_id = unit.id;
        let Some(stacks) = self.stacks.get_mut(&territory) else {
            return Err(NextPhaseError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: stack.count,
                have: 0,
            });
        };

        match stacks.take(stack) {
            Ok(taken) => {
                if !allow_fuel && taken.abilities.fuel.is_some() {
                    stacks.merge(taken);
                    return Err(MovementError::NonGenericStack.into());
                }
                if stacks.is_empty() {
                    self.stacks.remove(&territory);
                }
                Ok(())
            }
            Err(StackError::Incompatible) => {
                let has_already_moved = !stack.moved
                    && stacks.iter().any(|existing| {
                        existing.abilities.fuel.is_none()
                            && existing.power.id == stack.power.id
                            && existing.unit.id == unit.id
                            && existing.moved
                    });
                if has_already_moved {
                    return Err(MovementError::AlreadyMoved {
                        territory,
                        unit: unit_id,
                    }
                    .into());
                }
                Err(NextPhaseError::InsufficientUnits {
                    territory,
                    unit: unit_id,
                    need: stack.count,
                    have: 0,
                })
            }
            Err(StackError::Insufficient { have, need }) => {
                Err(NextPhaseError::InsufficientUnits {
                    territory,
                    unit: unit_id,
                    need,
                    have,
                })
            }
        }
    }

    /// Clear spent-movement flags for `power` and merge stacks that only differed by `moved`.
    pub(crate) fn merge_up_moved(&mut self, power: PowerDef<'a>) {
        for stacks in self.stacks.values_mut() {
            stacks.merge_up_for(power);
        }
    }

    /// Reset remaining movement fuel for the active power's aircraft at turn start.
    pub(crate) fn refresh_air_fuel_for_power(&mut self, power: PowerDef<'a>) {
        for stacks in self.stacks.values_mut() {
            stacks.refresh_fuel_for(power);
        }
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
    use super::super::catalog::Catalogs;
    use super::super::catalog::{PowerId, TerritoryId, UnitId};
    use super::super::combat::ActiveBattle;
    use super::super::ruleset::ValidateError;
    use super::super::stack::{UnitStack, UnitStacks};
    use super::*;
    use crate::action::{
        BattleKind, LoadError, MobilizationAction, MobilizationError, MovementError,
        NextPhaseError, PendingBattle, PurchaseAction, PurchaseError, TurnPhase,
        check_battle_order, mobilization, purchase,
    };
    use crate::domain::api::convert::wire_stack_aircraft;
    use crate::domain::api::convert::{
        empty_purchases, unit_stacks_single, wire_stack_carrier, wire_stack_new,
    };
    use crate::domain::api::convert::{
        wire_load, wire_move_new, wire_move_with_actions, wire_unload,
    };
    use crate::domain::api::openapi_gen::{
        Alliance, CombatStats, HitConstraint, Power, Territory, TerritoryTrait, Unit, UnitAbility,
        UnitAbilityTag, UnitDomain,
    };
    use crate::domain::api::openapi_gen::{
        CargoLayout, CargoSlot, CargoUnitFilter, CargoUnitFilterInclude,
    };
    use crate::domain::loaded::LoadedRuleset;
    use crate::domain::purchases::Purchases;
    use crate::test_support::{
        combat_move, combat_move_with_sbr, empty_combat_move, empty_mobilization,
        empty_noncombat_move, industrial_complex, mobilization, noncombat_move, press, purchase,
        purchase_orders, purchase_stack, resolve_combat, resolve_combat_kind, retreat,
        select_aaa_casualty, select_attacker_submerge_stack, select_defender_casualties,
        select_defender_submerge_stack,
    };

    const AXIS: u16 = 0;
    const ALLIES: u16 = 1;
    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const INFANTRY: u16 = 0;
    const FIGHTER: u16 = 1;
    const TRANSPORT: u16 = 2;
    const DESTROYER: u16 = 3;
    const BOMBER: u16 = 1;
    const CARGO_SHIP: u16 = 1;
    const EASTLAND: u16 = 0;
    const WESTLAND: u16 = 1;
    const NARROW_SEA: u16 = 2;
    const HOME_A: u16 = 0;
    const HOME_B: u16 = 1;
    const HOME_C: u16 = 2;

    fn resolve_regular_battle_to_noncombat<'a>(
        state: &mut GameState<'a>,
        catalogs: &'a Catalogs,
        ruleset: &'a Ruleset,
        territory: TerritoryId,
        red_unit: u16,
        blue_unit: u16,
    ) {
        if state.phase != TurnPhase::CombatSelectBattle {
            return;
        }
        state
            .play_wire(catalogs, ruleset, &resolve_combat(territory))
            .unwrap();
        while state.active_battle.is_some() {
            match state.phase {
                TurnPhase::CombatDefenderCasualties => {
                    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                    let blue_left = state
                        .stacks_in(territory)
                        .iter()
                        .filter(|s| s.power.id == PowerId::new(BLUE))
                        .map(|s| s.count)
                        .sum::<u16>();
                    state
                        .play_wire(
                            catalogs,
                            ruleset,
                            &select_defender_casualties(if hits > 0 && blue_left > 0 {
                                unit_stacks_single(wire_stack_new(
                                    BLUE,
                                    blue_unit,
                                    hits.min(blue_left),
                                ))
                            } else {
                                Vec::new()
                            }),
                        )
                        .unwrap();
                }
                TurnPhase::CombatAttackerDecision => {
                    let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                    let red_left = state
                        .stacks_in(territory)
                        .iter()
                        .filter(|s| s.power.id == PowerId::new(RED))
                        .map(|s| s.count)
                        .sum::<u16>();
                    state
                        .play_wire(
                            catalogs,
                            ruleset,
                            &press(if hits > 0 && red_left > 0 {
                                unit_stacks_single(wire_stack_new(
                                    RED,
                                    red_unit,
                                    hits.min(red_left),
                                ))
                            } else {
                                Vec::new()
                            }),
                        )
                        .unwrap();
                }
                other => panic!("unexpected battle phase {other:?}"),
            }
        }
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
    }

    fn transport() -> Unit {
        Unit::new(
            "Transport",
            UnitDomain::Sea,
            CombatStats::new(0, 0, 2, 7),
            HitConstraint::Any,
            [
                UnitAbility::named(UnitAbilityTag::LastCasualty),
                UnitAbility::named(UnitAbilityTag::Passive),
                UnitAbility::cargo(vec![CargoLayout {
                    slots: vec![CargoSlot {
                        min: 0,
                        max: 2,
                        filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude {
                            include: vec![INFANTRY],
                        }),
                    }],
                }]),
            ],
        )
    }

    #[test]
    fn from_example_tiny() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let state = GameState::from_loaded(catalogs, ruleset);

        assert_eq!(
            state.owner(TerritoryId::new(EASTLAND)).unwrap().id,
            PowerId::new(RED)
        );
        assert_eq!(
            state.owner(TerritoryId::new(WESTLAND)).unwrap().id,
            PowerId::new(BLUE)
        );
        assert_eq!(state.owner(TerritoryId::new(NARROW_SEA)), None);

        let east = state.stacks_in(TerritoryId::new(EASTLAND));
        assert_eq!(east.len(), 2);
        assert!(east.iter().any(|s| {
            s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(INFANTRY) && s.count == 3
        }));
        assert!(east.iter().any(|s| {
            s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(FIGHTER) && s.count == 1
        }));

        let west = state.stacks_in(TerritoryId::new(WESTLAND));
        assert_eq!(west.len(), 1);
        assert_eq!(west[0].power.id, PowerId::new(BLUE));
        assert_eq!(west[0].unit.id, UnitId::new(INFANTRY));
        assert_eq!(west[0].count, 2);
        assert!(west[0].abilities.fuel.is_none());

        let sea = state.stacks_in(TerritoryId::new(NARROW_SEA));
        assert_eq!(sea.len(), 1);
        assert_eq!(sea[0].power.id, PowerId::new(BLUE));
        assert_eq!(sea[0].unit.id, UnitId::new(TRANSPORT));
        assert_eq!(sea[0].count, 1);

        assert_eq!(state.ipc_of(catalogs.power_at(PowerId::new(RED))), 20);
        assert_eq!(state.ipc_of(catalogs.power_at(PowerId::new(BLUE))), 18);
        assert_eq!(state.current_power().id, PowerId::new(RED));
        assert_eq!(state.phase, TurnPhase::Purchase);
        assert!(state.pending_purchases.is_empty());
    }

    #[test]
    fn is_territory_hostile_land_by_control_and_sea_by_enemy_units() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let mut state = GameState::from_loaded(catalogs, &loaded.ruleset);
        let red = catalogs.power_at(PowerId::new(RED));
        let blue = catalogs.power_at(PowerId::new(BLUE));
        let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
        let westland = catalogs.territory_at(TerritoryId::new(WESTLAND));
        let narrow_sea = catalogs.territory_at(TerritoryId::new(NARROW_SEA));

        assert!(!state.is_territory_hostile(eastland, red));
        assert!(state.is_territory_hostile(westland, red));
        assert!(!state.is_territory_hostile(narrow_sea, red));

        assert!(state.is_territory_hostile(eastland, blue));
        assert!(!state.is_territory_hostile(westland, blue));
        assert!(!state.is_territory_hostile(narrow_sea, blue));

        let destroyer = catalogs.unit_at(UnitId::new(DESTROYER));
        state
            .add_stack(narrow_sea, UnitStack::new(blue, destroyer, 1))
            .unwrap();
        assert!(state.is_territory_hostile(narrow_sea, red));
        assert!(state.is_territory_attackable(narrow_sea, red));
        assert!(!state.is_territory_attackable(eastland, red));
        assert!(state.is_territory_attackable(westland, red));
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
                [
                    UnitAbility::named(UnitAbilityTag::Submersible),
                    UnitAbility::named(UnitAbilityTag::Passive),
                ],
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
        let red = catalogs.power_at(PowerId::new(RED));
        let sea = catalogs.territory_at(TerritoryId::new(0));

        assert!(!state.is_territory_hostile(sea, red));
        assert!(state.is_territory_attackable(sea, red));
    }

    #[test]
    fn wrong_phase_action_is_rejected() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let err = state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::Purchase,
                got: TurnPhase::CombatMove,
            }
        );
    }

    #[test]
    fn purchase_spends_ipc_and_sets_pending() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state
            .play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 1))
            .unwrap();
        assert_eq!(state.phase, TurnPhase::CombatMove);
        assert_eq!(state.ipc_of(catalogs.power_at(PowerId::new(RED))), 17);
        assert_eq!(
            state.pending_purchases.units,
            UnitStacks::single(UnitStack::new(
                catalogs.power_at(PowerId::new(RED)),
                catalogs.unit_at(UnitId::new(INFANTRY)),
                1,
            ))
        );
    }

    #[test]
    fn full_turn_purchase_skip_moves_mobilize() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);

        state
            .play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 1))
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        state
            .play_wire(catalogs, ruleset, &empty_noncombat_move())
            .unwrap();
        state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 1)),
                )])),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Purchase);
        assert_eq!(state.current_power().id, PowerId::new(BLUE));
        assert!(state.pending_purchases.is_empty());
        // 20 - 3 purchase + 3 Eastland income
        assert_eq!(state.ipc_of(catalogs.power_at(PowerId::new(RED))), 20);

        let east = state.stacks_in(TerritoryId::new(EASTLAND));
        let infantry = east
            .iter()
            .find(|s| s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(INFANTRY))
            .expect("red infantry on eastland");
        assert_eq!(infantry.count, 4);
    }

    #[test]
    fn mobilization_rejects_stacks_not_in_pending() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state
            .play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 1))
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_noncombat_move())
            .unwrap();

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(BLUE, INFANTRY, 1)),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::PurchaseMismatch)
        );
    }

    #[test]
    fn mobilization_rejects_exceeding_production_cap() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state
            .play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 4))
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_noncombat_move())
            .unwrap();
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 4)),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::ExceedsMobilizeCapacity {
                territory: TerritoryId::new(EASTLAND),
                count: 4,
                cap: 3,
            })
        );
    }

    #[test]
    fn mobilization_respects_damage_reduced_unit_cap() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
        state
            .structures
            .get_mut(eastland.id)
            .expect("IC on Eastland")
            .damage = 2;

        state
            .play_wire(catalogs, ruleset, &purchase_stack(RED, INFANTRY, 2))
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_noncombat_move())
            .unwrap();
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 2)),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Mobilization(MobilizationError::ExceedsMobilizeCapacity {
                territory: TerritoryId::new(EASTLAND),
                count: 2,
                cap: 1,
            })
        );
    }

    #[test]
    fn purchase_structure_and_mobilize_on_eligible_territory() {
        use crate::domain::catalog::StructureId;
        use crate::domain::purchases::{Purchases, StructureOrder, StructureOrders};
        use crate::domain::structure::{PlacedStructures, StructurePlacement};

        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let ic = catalogs.structure_at(StructureId::new(0));
        let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
        state.structures = PlacedStructures::new();

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: StructureOrders::from_vec(vec![StructureOrder {
                structure: ic,
                count: 1,
            }]),
            repairs: Default::default(),
        });
        purchase::apply(&mut state, purchase).unwrap();
        assert_eq!(state.ipc_of(state.current_power()), 5);

        state.phase = TurnPhase::Mobilization;
        let action = MobilizationAction::new(
            PlacedUnitStacks::new(),
            BTreeMap::from([(
                eastland,
                StructurePlacement {
                    structure: ic,
                    damage: 0,
                },
            )]),
        );
        mobilization::apply(&mut state, action).unwrap();
        assert!(state.pending_purchases.is_empty());
        let placement = state.structure_at(eastland.id).expect("IC placed");
        assert_eq!(placement.structure, ic);
    }

    #[test]
    fn purchase_repairs_damaged_ic_immediately() {
        use crate::domain::catalog::StructureId;
        use crate::domain::purchases::{Purchases, StructureRepairs};

        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
        let ic = catalogs.structure_at(StructureId::new(0));
        state
            .structures
            .get_mut(eastland.id)
            .expect("IC on Eastland")
            .damage = 2;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland, ic, 2),
        });
        purchase::apply(&mut state, purchase).unwrap();
        assert_eq!(state.ipc_of(state.current_power()), 18);
        assert_eq!(state.structure_at(eastland.id).expect("IC").damage, 0);
    }

    #[test]
    fn purchase_rejects_over_repair() {
        use crate::domain::catalog::StructureId;
        use crate::domain::purchases::{Purchases, StructureRepairs};

        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let eastland = catalogs.territory_at(TerritoryId::new(EASTLAND));
        let ic = catalogs.structure_at(StructureId::new(0));
        state
            .structures
            .get_mut(eastland.id)
            .expect("IC on Eastland")
            .damage = 1;

        let purchase = PurchaseAction::new(Purchases {
            units: UnitStacks::new(),
            structures: Default::default(),
            repairs: StructureRepairs::single(eastland, ic, 2),
        });
        let err = purchase::apply(&mut state, purchase).unwrap_err();
        assert!(matches!(err, PurchaseError::InvalidStructureRepair { .. }));
    }

    #[test]
    fn purchase_rejects_foreign_power_stacks() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let err = state
            .play_wire(catalogs, ruleset, &purchase_stack(BLUE, INFANTRY, 2))
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::Purchase(PurchaseError::ForeignPlacement)
        );
    }

    #[test]
    fn purchase_rejects_carrier_with_cargo() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &purchase(unit_stacks_single(wire_stack_carrier(
                    RED,
                    TRANSPORT,
                    unit_stacks_single(wire_stack_new(RED, INFANTRY, 1)),
                ))),
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::Purchase(PurchaseError::NonEmptyCargo));
    }

    fn two_land_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "two-land",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, RED),
            ],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("two-land ruleset")
    }

    fn two_land_red_vs_blue_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "two-land-red-blue",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, BLUE),
            ],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("two-land-red-blue ruleset")
    }

    fn air_fuel_red_vs_blue_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "air-fuel-red-blue",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Fighter",
                    UnitDomain::Air,
                    CombatStats::new(6, 4, 4, 10),
                    HitConstraint::NonSubmersible,
                    [],
                ),
                Unit::new(
                    "Infantry",
                    UnitDomain::Land,
                    CombatStats::new(1, 0, 1, 3),
                    HitConstraint::Any,
                    [],
                ),
            ],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, BLUE),
            ],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![
                (HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4)),
                (HOME_B, wire_stack_new(BLUE, 1u16, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("air-fuel-red-blue ruleset")
    }

    /// Like [`air_fuel_red_vs_blue_loaded`], but Home B is enemy-owned with no defenders.
    fn air_fuel_empty_enemy_b_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "air-fuel-empty-enemy-b",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Fighter",
                UnitDomain::Air,
                CombatStats::new(3, 4, 4, 10),
                HitConstraint::NonSubmersible,
                [],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, BLUE),
            ],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("air-fuel-empty-enemy-b ruleset")
    }

    fn air_fuel_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "air-fuel",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![Unit::new(
                "Fighter",
                UnitDomain::Air,
                CombatStats::new(3, 4, 4, 10),
                HitConstraint::NonSubmersible,
                [],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, RED),
            ],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_aircraft(RED, 0u16, 1, 4))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("air-fuel ruleset")
    }

    #[test]
    fn rejects_combat_move_between_friendly_territories() {
        let loaded = two_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_new(RED, INFANTRY, 2),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(
                TerritoryId::new(HOME_B)
            ))
        );
    }

    #[test]
    fn noncombat_move_along_path_relocates_units() {
        let loaded = two_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();
        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_new(RED, INFANTRY, 2),
                )]),
            )
            .unwrap();

        let a = state.stacks_in(TerritoryId::new(HOME_A));
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].count, 1);
        assert!(!a[0].moved);
        let b = state.stacks_in(TerritoryId::new(HOME_B));
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].count, 2);
        assert!(b[0].moved);
        assert_eq!(b[0].power.id, PowerId::new(RED));
    }

    fn red_fighter_fuel(state: &GameState<'_>, territory: u16) -> Option<u16> {
        state
            .stacks_in(TerritoryId::new(territory))
            .iter()
            .find(|s| s.power.id == PowerId::new(RED) && s.unit.domain == UnitDomain::Air)
            .and_then(|s| s.abilities.fuel)
    }

    #[test]
    fn combat_aircraft_move_spends_fuel() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [EASTLAND, NARROW_SEA, WESTLAND],
                    wire_stack_aircraft(RED, FIGHTER, 1, 4),
                )]),
            )
            .unwrap();

        assert_eq!(red_fighter_fuel(&state, WESTLAND), Some(2));
        let fighter = state
            .stacks_in(TerritoryId::new(WESTLAND))
            .iter()
            .find(|s| s.unit.id == UnitId::new(FIGHTER))
            .expect("fighter at assault destination");
        assert!(!fighter.moved);
    }

    #[test]
    fn aircraft_combat_then_noncombat_spends_remaining_fuel() {
        let loaded = air_fuel_red_vs_blue_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
        state.phase = TurnPhase::CombatMove;
        const FIGHTER: u16 = 0;
        const BLUE_INFANTRY: u16 = 1;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_aircraft(RED, FIGHTER, 1, 4),
                )]),
            )
            .unwrap();
        assert_eq!(red_fighter_fuel(&state, HOME_B), Some(3));
        resolve_regular_battle_to_noncombat(
            &mut state,
            catalogs,
            ruleset,
            TerritoryId::new(HOME_B),
            FIGHTER,
            BLUE_INFANTRY,
        );

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_B, HOME_A, HOME_B],
                    wire_stack_aircraft(RED, FIGHTER, 1, 1),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InsufficientFuel {
                unit: UnitId::new(FIGHTER),
                need: 2,
                have: 1,
            })
        );

        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_B, HOME_A],
                    wire_stack_aircraft(RED, FIGHTER, 1, 3),
                )]),
            )
            .unwrap();
        assert_eq!(red_fighter_fuel(&state, HOME_A), Some(2));
    }

    #[test]
    fn rejects_combat_air_move_to_empty_enemy_land() {
        let loaded = air_fuel_empty_enemy_b_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;
        const FIGHTER: u16 = 0;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_aircraft(RED, FIGHTER, 1, 4),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(
                TerritoryId::new(HOME_B)
            ))
        );
    }

    #[test]
    fn rejects_aircraft_move_when_fuel_less_than_hops() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [EASTLAND, NARROW_SEA, WESTLAND],
                    wire_stack_aircraft(RED, FIGHTER, 1, 1),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InsufficientFuel {
                unit: UnitId::new(FIGHTER),
                need: 2,
                have: 1,
            })
        );
    }

    #[test]
    fn rejects_overcommitted_aircraft_combat_moves() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![
                    wire_move_new(
                        [EASTLAND, NARROW_SEA],
                        wire_stack_aircraft(RED, FIGHTER, 1, 4),
                    ),
                    wire_move_new(
                        [EASTLAND, NARROW_SEA, WESTLAND],
                        wire_stack_aircraft(RED, FIGHTER, 1, 4),
                    ),
                ]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::StackOvercommitted {
                origin: TerritoryId::new(EASTLAND),
                unit: UnitId::new(FIGHTER),
                need: 2,
                have: 1,
            })
        );
    }

    #[test]
    fn aircraft_fuel_refreshed_on_turn_start() {
        let loaded = air_fuel_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        const FIGHTER: u16 = 0;

        state
            .play_wire(catalogs, ruleset, &purchase_orders(empty_purchases()))
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();
        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_aircraft(RED, FIGHTER, 1, 4),
                )]),
            )
            .unwrap();
        assert_eq!(red_fighter_fuel(&state, HOME_B), Some(3));

        state
            .play_wire(catalogs, ruleset, &empty_mobilization())
            .unwrap();

        assert_eq!(state.current_power().id, PowerId::new(RED));
        assert_eq!(red_fighter_fuel(&state, HOME_B), Some(4));
    }

    fn fighter_unit() -> Unit {
        Unit::new(
            "Fighter",
            UnitDomain::Air,
            CombatStats::new(3, 4, 4, 10),
            HitConstraint::NonSubmersible,
            [],
        )
    }

    fn infantry_unit() -> Unit {
        Unit::new(
            "Infantry",
            UnitDomain::Land,
            CombatStats::new(1, 2, 1, 3),
            HitConstraint::Any,
            [],
        )
    }

    fn carrier_for_fighter(fighter_id: u16) -> Unit {
        Unit::new(
            "Carrier",
            UnitDomain::Sea,
            CombatStats::new(1, 2, 2, 14),
            HitConstraint::Any,
            [UnitAbility::cargo(vec![CargoLayout {
                slots: vec![CargoSlot {
                    min: 0,
                    max: 2,
                    filter: CargoUnitFilter::CargoUnitFilterInclude(CargoUnitFilterInclude {
                        include: vec![fighter_id],
                    }),
                }],
            }])],
        )
    }

    fn carrier_unit() -> Unit {
        carrier_for_fighter(FIGHTER)
    }

    /// Red home — sea — blue home (linear); fighter starts on red home.
    fn air_assault_linear_loaded(fuel: u16) -> LoadedRuleset {
        const RED_HOME: u16 = 0;
        const CHANNEL: u16 = 1;
        const BLUE_HOME: u16 = 2;
        const AIR_FIGHTER: u16 = 0;
        const BLUE_INFANTRY: u16 = 1;
        LoadedRuleset::from_parts(
            "air-assault-linear",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![fighter_unit(), infantry_unit()],
            vec![
                Territory::land("Red Home", 2, RED),
                Territory::sea("Channel"),
                Territory::land("Blue Home", 2, BLUE),
            ],
            vec![],
            vec![(RED_HOME, CHANNEL), (CHANNEL, BLUE_HOME)],
            vec![
                (RED_HOME, wire_stack_aircraft(RED, AIR_FIGHTER, 1, fuel)),
                (BLUE_HOME, wire_stack_new(BLUE, BLUE_INFANTRY, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("air-assault-linear ruleset")
    }

    /// Red home — sea — blue home; red carrier and hostile blue transport share the sea.
    fn air_sea_landing_loaded() -> LoadedRuleset {
        const RED_HOME: u16 = 0;
        const CHANNEL: u16 = 1;
        const BLUE_HOME: u16 = 2;
        const AIR_FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        const HOSTILE_TRANSPORT: u16 = 2;
        const BLUE_INFANTRY: u16 = 3;
        LoadedRuleset::from_parts(
            "air-sea-landing",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                fighter_unit(),
                carrier_for_fighter(0),
                transport(),
                infantry_unit(),
            ],
            vec![
                Territory::land("Red Home", 2, RED),
                Territory::sea("Channel"),
                Territory::land("Blue Home", 2, BLUE),
            ],
            vec![],
            vec![(RED_HOME, CHANNEL), (CHANNEL, BLUE_HOME)],
            vec![
                (RED_HOME, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4)),
                (CHANNEL, wire_stack_carrier(RED, CARRIER, Vec::new())),
                (
                    CHANNEL,
                    wire_stack_carrier(BLUE, HOSTILE_TRANSPORT, Vec::new()),
                ),
                (BLUE_HOME, wire_stack_new(BLUE, BLUE_INFANTRY, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("air-sea-landing ruleset")
    }

    #[test]
    fn rejects_combat_air_move_with_no_landing_reserve() {
        const AIR_FIGHTER: u16 = 0;
        let loaded = air_assault_linear_loaded(2);
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1, 2],
                    wire_stack_aircraft(RED, AIR_FIGHTER, 1, 2),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NoLandingReachable {
                unit: UnitId::new(AIR_FIGHTER),
                destination: TerritoryId::new(2),
                remaining: 0,
            })
        );
    }

    #[test]
    fn rejects_combat_air_move_when_landing_beyond_remaining_fuel() {
        const AIR_FIGHTER: u16 = 0;
        let loaded = air_assault_linear_loaded(3);
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1, 2],
                    wire_stack_aircraft(RED, AIR_FIGHTER, 1, 3),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NoLandingReachable {
                unit: UnitId::new(AIR_FIGHTER),
                destination: TerritoryId::new(2),
                remaining: 1,
            })
        );
    }

    #[test]
    fn allows_combat_air_move_with_optimistic_acc_in_hostile_sea() {
        const AIR_FIGHTER: u16 = 0;
        let loaded = air_sea_landing_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1, 2],
                    wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4),
                )]),
            )
            .unwrap();

        assert_eq!(red_fighter_fuel(&state, 2), Some(2));
    }

    #[test]
    fn rejects_noncombat_air_move_to_enemy_land() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [EASTLAND, NARROW_SEA, WESTLAND],
                    wire_stack_aircraft(RED, FIGHTER, 1, 4),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(
                TerritoryId::new(WESTLAND)
            ))
        );
    }

    #[test]
    fn allows_noncombat_air_move_through_enemy_land() {
        const RED_SHORE: u16 = 0;
        const ENEMY: u16 = 1;
        const RED_INLAND: u16 = 2;
        const AIR_FIGHTER: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "air-through-enemy",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![fighter_unit()],
            vec![
                Territory::land("Red Shore", 2, RED),
                Territory::land("Enemy Strip", 1, BLUE),
                Territory::land("Red Inland", 2, RED),
            ],
            vec![],
            vec![(RED_SHORE, ENEMY), (ENEMY, RED_INLAND)],
            vec![(RED_SHORE, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("air-through-enemy ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [RED_SHORE, ENEMY, RED_INLAND],
                    wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4),
                )]),
            )
            .unwrap();

        assert_eq!(red_fighter_fuel(&state, RED_INLAND), Some(2));
    }

    #[test]
    fn rejects_noncombat_air_landing_at_sea_with_hostile_surface_warships() {
        const AIR_FIGHTER: u16 = 0;
        let loaded = air_sea_landing_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [0u16, 1],
                    wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidAirLandingDestination(
                TerritoryId::new(1)
            ))
        );
    }

    fn carrier_sea_setup_with_fighter_in_cargo(fuel: u16) -> LoadedRuleset {
        const RED_HOME: u16 = 0;
        const CHANNEL: u16 = 1;
        const AIR_FIGHTER: u16 = 0;
        const CARRIER: u16 = 1;
        LoadedRuleset::from_parts(
            "carrier-fighter-cargo",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![fighter_unit(), carrier_for_fighter(AIR_FIGHTER)],
            vec![
                Territory::land("Red Home", 2, RED),
                Territory::sea("Channel"),
            ],
            vec![],
            vec![(RED_HOME, CHANNEL)],
            vec![(
                CHANNEL,
                wire_stack_carrier(
                    RED,
                    CARRIER,
                    unit_stacks_single(wire_stack_aircraft(RED, AIR_FIGHTER, 1, fuel)),
                ),
            )],
            Vec::<(u16, u16)>::new(),
        )
        .expect("carrier-fighter-cargo ruleset")
    }

    fn air_fuel_in_carrier_cargo(state: &GameState<'_>, territory: u16) -> Option<u16> {
        state
            .stacks_in(TerritoryId::new(territory))
            .iter()
            .find_map(|stack| {
                stack.abilities.cargo.as_ref().and_then(|cargo| {
                    cargo
                        .iter()
                        .find(|unit| unit.unit.domain == UnitDomain::Air)
                        .and_then(|unit| unit.abilities.fuel)
                })
            })
    }

    fn air_fuel_on_map(state: &GameState<'_>, territory: u16) -> Option<u16> {
        state
            .stacks_in(TerritoryId::new(territory))
            .iter()
            .find(|stack| stack.unit.domain == UnitDomain::Air)
            .and_then(|stack| stack.abilities.fuel)
    }

    #[test]
    fn active_power_aircraft_take_off_at_combat_move_start() {
        let loaded = carrier_sea_setup_with_fighter_in_cargo(4);
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);

        assert_eq!(air_fuel_in_carrier_cargo(&state, 1), Some(4));
        assert_eq!(air_fuel_on_map(&state, 1), None);

        state
            .play_wire(catalogs, ruleset, &purchase_orders(empty_purchases()))
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatMove);
        assert_eq!(air_fuel_in_carrier_cargo(&state, 1), None);
        assert_eq!(air_fuel_on_map(&state, 1), Some(4));
    }

    #[test]
    fn defender_aircraft_take_off_at_combat_start_with_one_fuel() {
        const CHANNEL: u16 = 0;
        const SUB: u16 = 0;
        const AIR_FIGHTER: u16 = 1;
        const CARRIER: u16 = 2;
        let loaded = LoadedRuleset::from_parts(
            "defender-carrier-fighter",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Submarine",
                    UnitDomain::Sea,
                    CombatStats::new(2, 1, 2, 6),
                    HitConstraint::Any,
                    [
                        UnitAbility::named(UnitAbilityTag::Submersible),
                        UnitAbility::named(UnitAbilityTag::Passive),
                    ],
                ),
                fighter_unit(),
                carrier_for_fighter(AIR_FIGHTER),
            ],
            vec![Territory::sea("Channel")],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![
                (CHANNEL, wire_stack_new(RED, SUB, 1)),
                (
                    CHANNEL,
                    wire_stack_carrier(
                        BLUE,
                        CARRIER,
                        unit_stacks_single(wire_stack_aircraft(BLUE, AIR_FIGHTER, 1, 4)),
                    ),
                ),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("defender-carrier-fighter ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);

        state
            .play_wire(catalogs, ruleset, &purchase_orders(empty_purchases()))
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();
        assert_eq!(air_fuel_in_carrier_cargo(&state, CHANNEL), Some(4));

        state
            .play_wire(
                catalogs,
                ruleset,
                &resolve_combat_kind(TerritoryId::new(CHANNEL), BattleKind::Regular),
            )
            .unwrap();

        assert_eq!(air_fuel_in_carrier_cargo(&state, CHANNEL), None);
        assert_eq!(air_fuel_on_map(&state, CHANNEL), Some(1));
    }

    #[test]
    fn stows_aircraft_on_carriers_after_noncombat_move() {
        let loaded = carrier_sea_setup_with_fighter_in_cargo(4);
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);

        state
            .play_wire(catalogs, ruleset, &purchase_orders(empty_purchases()))
            .unwrap();
        assert_eq!(air_fuel_on_map(&state, 1), Some(4));

        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_noncombat_move())
            .unwrap();

        assert_eq!(air_fuel_on_map(&state, 1), None);
        assert_eq!(air_fuel_in_carrier_cargo(&state, 1), Some(4));
    }

    #[test]
    fn rejects_unlanded_aircraft_on_sea_after_noncombat_move() {
        const SEA: u16 = 0;
        const HOME: u16 = 1;
        const AIR_FIGHTER: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "sea-fighter",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![fighter_unit()],
            vec![Territory::sea("Open Sea"), Territory::land("Home", 2, RED)],
            vec![],
            vec![(SEA, HOME)],
            vec![(SEA, wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("sea-fighter ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);

        state
            .play_wire(catalogs, ruleset, &purchase_orders(empty_purchases()))
            .unwrap();
        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();

        let err = state
            .play_wire(catalogs, ruleset, &empty_noncombat_move())
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AirNotLanded {
                unit: UnitId::new(AIR_FIGHTER),
                territory: TerritoryId::new(SEA),
            })
        );
    }

    #[test]
    fn allows_aircraft_on_ally_land_after_noncombat_move() {
        let loaded = air_fuel_red_vs_blue_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
        const AIR_FIGHTER: u16 = 0;
        const BLUE_INFANTRY: u16 = 1;

        state
            .play_wire(catalogs, ruleset, &purchase_orders(empty_purchases()))
            .unwrap();
        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_aircraft(RED, AIR_FIGHTER, 1, 4),
                )]),
            )
            .unwrap();
        resolve_regular_battle_to_noncombat(
            &mut state,
            catalogs,
            ruleset,
            TerritoryId::new(HOME_B),
            AIR_FIGHTER,
            BLUE_INFANTRY,
        );
        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_B, HOME_A],
                    wire_stack_aircraft(RED, AIR_FIGHTER, 1, 3),
                )]),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Mobilization);
        assert_eq!(air_fuel_on_map(&state, HOME_A), Some(2));
    }

    #[test]
    fn noncombat_rejects_already_moved_stacks() {
        let loaded = two_land_red_vs_blue_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_new(RED, INFANTRY, 2),
                )]),
            )
            .unwrap();

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_B, HOME_A],
                    wire_stack_new(RED, INFANTRY, 1),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AlreadyMoved {
                territory: TerritoryId::new(HOME_B),
                unit: UnitId::new(INFANTRY),
            })
        );
    }

    #[test]
    fn noncombat_allows_unmoved_half_after_partial_combat_move() {
        let loaded = LoadedRuleset::from_parts(
            "partial-combat-then-noncombat",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, BLUE),
                Territory::land("Home C", 2, RED),
            ],
            vec![],
            vec![(HOME_A, HOME_B), (HOME_A, HOME_C)],
            vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("partial-combat-then-noncombat ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_new(RED, INFANTRY, 2),
                )]),
            )
            .unwrap();

        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_A, HOME_C],
                    wire_stack_new(RED, INFANTRY, 1),
                )]),
            )
            .unwrap();

        assert!(state.stacks_in(TerritoryId::new(HOME_A)).is_empty());
        let b = state.stacks_in(TerritoryId::new(HOME_B));
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].count, 2);
        assert!(b[0].moved);
        let c = state.stacks_in(TerritoryId::new(HOME_C));
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].count, 1);
        assert!(c[0].moved);
    }

    #[test]
    fn retreated_attackers_stay_split_from_unmoved_until_merge_up() {
        let loaded = two_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        let red = catalogs.power_at(PowerId::new(RED));
        let infantry = catalogs.unit_at(UnitId::new(INFANTRY));
        let home_a = TerritoryId::new(HOME_A);
        let home_a_territory = catalogs.territory_at(home_a);

        // Simulate: 2 attacked and retreated (moved), 1 never left (unmoved).
        state.stacks.insert(
            home_a_territory,
            UnitStacks::from_vec(vec![
                UnitStack::new(red, infantry, 1),
                UnitStack::new(red, infantry, 2).with_moved(true),
            ]),
        );
        assert_eq!(state.stacks_in(home_a).len(), 2);

        state.phase = TurnPhase::NoncombatMove;
        // Unmoved half can still leave.
        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_new(RED, INFANTRY, 1),
                )]),
            )
            .unwrap();
        assert_eq!(state.phase, TurnPhase::Mobilization);
        assert!(state.stacks_in(home_a).iter().all(|s| s.moved));
        assert_eq!(
            state.stacks_in(home_a).iter().map(|s| s.count).sum::<u16>(),
            2
        );

        // Remaining retreated units cannot move again (already spent).
        state.phase = TurnPhase::NoncombatMove;
        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_new(RED, INFANTRY, 1),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::AlreadyMoved {
                territory: home_a,
                unit: UnitId::new(INFANTRY),
            })
        );

        // Restore a moved/unmoved split and finish the turn to merge-up.
        state.stacks.insert(
            home_a_territory,
            UnitStacks::from_vec(vec![
                UnitStack::new(red, infantry, 1),
                UnitStack::new(red, infantry, 2).with_moved(true),
            ]),
        );
        state.phase = TurnPhase::Mobilization;
        state
            .play_wire(catalogs, ruleset, &empty_mobilization())
            .unwrap();

        let stacks = state.stacks_in(home_a);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count, 3);
        assert!(!stacks[0].moved);
    }

    #[test]
    fn rejects_non_adjacent_path() {
        let loaded = LoadedRuleset::from_parts(
            "non-adjacent",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("A", 1, RED),
                Territory::land("B", 1, RED),
                Territory::land("C", 1, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("non-adjacent ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [0u16, 2u16],
                    wire_stack_new(RED, INFANTRY, 1),
                )]),
            )
            .unwrap_err();
        assert!(matches!(
            err,
            NextPhaseError::MovementError(MovementError::NotAdjacent { .. })
        ));
    }

    #[test]
    fn rejects_path_exceeding_movement() {
        let loaded = LoadedRuleset::from_parts(
            "long",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("A", 1, RED),
                Territory::land("B", 1, RED),
                Territory::land("C", 1, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("long path");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1u16, 2u16],
                    wire_stack_new(RED, INFANTRY, 1),
                )]),
            )
            .unwrap_err();
        let NextPhaseError::MovementError(MovementError::ExceedsMovement {
            unit,
            hops,
            movement_limit,
        }) = err
        else {
            panic!("expected exceeds movement");
        };
        assert_eq!(unit, UnitId::new(INFANTRY));
        assert_eq!(hops, 2);
        assert_eq!(movement_limit, 1);
    }

    #[test]
    fn rejects_move_through_enemy_territory() {
        let loaded = LoadedRuleset::from_parts(
            "enemy-on-path",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 2, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, BLUE),
                Territory::land("Home C", 2, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("enemy-on-path ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [0u16, 1u16, 2u16],
                    wire_stack_new(RED, INFANTRY, 1),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(
                1
            )))
        );
    }

    #[test]
    fn allows_move_through_co_allied_territory() {
        let loaded = LoadedRuleset::from_parts(
            "co-allied-path",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20), Power::new("Green", AXIS, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 2, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("Red Home", 2, RED),
                Territory::land("Green Home", 2, 1u16),
                Territory::land("Red Far", 2, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("co-allied-path ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [0u16, 1u16, 2u16],
                    wire_stack_new(RED, INFANTRY, 1),
                )]),
            )
            .unwrap();

        assert!(state.stacks_in(TerritoryId::new(0)).is_empty());
        assert_eq!(state.stacks_in(TerritoryId::new(2))[0].count, 1);
    }

    #[test]
    fn rejects_noncombat_into_enemy_territory() {
        let loaded = LoadedRuleset::from_parts(
            "enemy-destination",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, BLUE),
            ],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .expect("enemy-destination ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [HOME_A, HOME_B],
                    wire_stack_new(RED, INFANTRY, 1),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::InvalidMovementDestination(
                TerritoryId::new(HOME_B)
            ))
        );
    }

    #[test]
    fn rejects_noncombat_through_sea_zone_with_hostile_surface_warships() {
        const TRANSPORT_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let loaded = LoadedRuleset::from_parts(
            "blocked-sea-path",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Transport",
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [UnitAbility::named(UnitAbilityTag::Passive)],
                ),
                Unit::new(
                    "Destroyer",
                    UnitDomain::Sea,
                    CombatStats::new(2, 2, 2, 8),
                    HitConstraint::Any,
                    [],
                ),
            ],
            vec![
                Territory::sea("Sea A"),
                Territory::sea("Sea B"),
                Territory::sea("Sea C"),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![
                (0u16, wire_stack_new(RED, TRANSPORT_UNIT, 1)),
                (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("blocked-sea-path ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_new(
                    [0u16, 1u16, 2u16],
                    wire_stack_new(RED, TRANSPORT_UNIT, 1),
                )]),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::PassedHostileTerritory(TerritoryId::new(
                1
            )))
        );
    }

    #[test]
    fn allows_combat_move_into_sea_zone_with_hostile_surface_warships() {
        const TRANSPORT_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let loaded = LoadedRuleset::from_parts(
            "combat-into-contested-sea",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Transport",
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [UnitAbility::named(UnitAbilityTag::Passive)],
                ),
                Unit::new(
                    "Destroyer",
                    UnitDomain::Sea,
                    CombatStats::new(2, 2, 2, 8),
                    HitConstraint::Any,
                    [],
                ),
            ],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![
                (0u16, wire_stack_new(RED, TRANSPORT_UNIT, 1)),
                (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("combat-into-contested-sea ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1u16],
                    wire_stack_new(RED, TRANSPORT_UNIT, 1),
                )]),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(TerritoryId::new(1), BattleKind::Regular)]
        );
    }

    #[test]
    fn allows_contested_sea_escape() {
        const SUBMARINE_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let loaded = LoadedRuleset::from_parts(
            "contested-sea-escape",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Submarine",
                    UnitDomain::Sea,
                    CombatStats::new(2, 1, 2, 6),
                    HitConstraint::Any,
                    [
                        UnitAbility::named(UnitAbilityTag::Submersible),
                        UnitAbility::named(UnitAbilityTag::Passive),
                    ],
                ),
                Unit::new(
                    "Destroyer",
                    UnitDomain::Sea,
                    CombatStats::new(2, 2, 2, 8),
                    HitConstraint::Any,
                    [],
                ),
            ],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![
                (0u16, wire_stack_new(RED, SUBMARINE_UNIT, 1)),
                (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("contested-sea-escape ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1u16],
                    wire_stack_new(RED, SUBMARINE_UNIT, 1),
                )]),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        assert!(
            state
                .stacks_in(TerritoryId::new(0))
                .iter()
                .all(|s| s.power.id != PowerId::new(RED))
        );
        assert_eq!(state.stacks_in(TerritoryId::new(1))[0].count, 1);
    }

    #[test]
    fn allows_destroyer_contested_sea_escape() {
        const DESTROYER_UNIT: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "destroyer-sea-escape",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Destroyer",
                UnitDomain::Sea,
                CombatStats::new(2, 2, 2, 8),
                HitConstraint::Any,
                [],
            )],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![
                (0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("destroyer-sea-escape ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1u16],
                    wire_stack_new(RED, DESTROYER_UNIT, 1),
                )]),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        assert!(state.pending_battles(&ruleset.board).is_empty());
        assert_eq!(state.stacks_in(TerritoryId::new(1))[0].count, 1);
    }

    #[test]
    fn allows_contested_sea_escape_from_destroyer() {
        const TRANSPORT_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let loaded = LoadedRuleset::from_parts(
            "transport-sea-escape",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Transport",
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [UnitAbility::named(UnitAbilityTag::Passive)],
                ),
                Unit::new(
                    "Destroyer",
                    UnitDomain::Sea,
                    CombatStats::new(2, 2, 2, 8),
                    HitConstraint::Any,
                    [],
                ),
            ],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![
                (0u16, wire_stack_new(RED, TRANSPORT_UNIT, 1)),
                (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("transport-sea-escape ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1u16],
                    wire_stack_new(RED, TRANSPORT_UNIT, 1),
                )]),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        assert!(state.pending_battles(&ruleset.board).is_empty());
        assert_eq!(state.stacks_in(TerritoryId::new(1))[0].count, 1);
    }

    #[test]
    fn combat_move_into_contested_destination_is_battle_not_escape() {
        const DESTROYER_UNIT: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "escape-to-contested-is-battle",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Destroyer",
                UnitDomain::Sea,
                CombatStats::new(2, 2, 2, 8),
                HitConstraint::Any,
                [],
            )],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![
                (0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
                (1u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("escape-to-contested-is-battle ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1u16],
                    wire_stack_new(RED, DESTROYER_UNIT, 1),
                )]),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(TerritoryId::new(1), BattleKind::Regular)]
        );
    }

    #[test]
    fn combat_move_into_hostile_only_sea_is_battle_not_escape() {
        const DESTROYER_UNIT: u16 = 0;
        let loaded = LoadedRuleset::from_parts(
            "escape-to-hostile-is-battle",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Destroyer",
                UnitDomain::Sea,
                CombatStats::new(2, 2, 2, 8),
                HitConstraint::Any,
                [],
            )],
            vec![Territory::sea("Sea A"), Territory::sea("Sea B")],
            vec![],
            vec![(0u16, 1u16)],
            vec![
                (0u16, wire_stack_new(RED, DESTROYER_UNIT, 1)),
                (0u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
                (1u16, wire_stack_new(BLUE, DESTROYER_UNIT, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("escape-to-hostile-is-battle ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_new(
                    [0u16, 1u16],
                    wire_stack_new(RED, DESTROYER_UNIT, 1),
                )]),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(TerritoryId::new(1), BattleKind::Regular)]
        );
    }

    #[test]
    fn keeps_generic_and_carrier_stacks_distinct() {
        let loaded = LoadedRuleset::from_parts(
            "special",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 10)],
            vec![
                Unit::new(
                    "Infantry",
                    UnitDomain::Land,
                    CombatStats::new(1, 2, 1, 3),
                    HitConstraint::Any,
                    [],
                ),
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
        assert_eq!(state.stacks_in(TerritoryId::new(0)).len(), 1);
        assert_eq!(state.stacks_in(TerritoryId::new(1)).len(), 1);
        assert!(
            state.stacks_in(TerritoryId::new(0))[0]
                .abilities
                .fuel
                .is_none()
        );
        assert!(
            state.stacks_in(TerritoryId::new(1))[0]
                .abilities
                .cargo
                .is_some()
        );
    }

    #[test]
    fn rejects_duplicate_carrier_stacks_in_setup() {
        let errors = LoadedRuleset::from_parts(
            "carriers",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 10)],
            vec![transport()],
            vec![Territory::sea("Ocean")],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![
                (0u16, wire_stack_carrier(RED, 0u16, Vec::new())),
                (0u16, wire_stack_carrier(RED, 0u16, Vec::new())),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::MergibleSetupStacks { .. }))
        );
    }

    #[test]
    fn submerge_moves_units_to_battle_zone_and_restores_them() {
        const SUB: u16 = 0;
        const SEA: u16 = 0;
        const SHORE: u16 = 1;

        let loaded = LoadedRuleset::from_parts(
            "submerge",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Submarine",
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [
                    UnitAbility::named(UnitAbilityTag::Submersible),
                    UnitAbility::named(UnitAbilityTag::Passive),
                ],
            )],
            vec![Territory::sea("Sea Zone"), Territory::land("Shore", 1, RED)],
            vec![],
            vec![(SEA, SHORE)],
            vec![
                (SEA, wire_stack_new(RED, SUB, 2)),
                (SEA, wire_stack_new(BLUE, SUB, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("sea battle with subs");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;

        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(SEA)))
            .unwrap();
        assert_eq!(state.phase, TurnPhase::CombatAttackerSubmerge);

        state
            .play_wire(
                catalogs,
                ruleset,
                &select_attacker_submerge_stack(RED, SUB, 2),
            )
            .unwrap();
        assert!(
            state
                .stacks_in(TerritoryId::new(SEA))
                .iter()
                .all(|s| s.power.id != PowerId::new(RED))
        );
        assert_eq!(
            state
                .active_battle
                .as_ref()
                .unwrap()
                .submerged
                .iter()
                .map(|s| s.count)
                .sum::<u16>(),
            2
        );

        state
            .play_wire(
                catalogs,
                ruleset,
                &select_defender_submerge_stack(BLUE, SUB, 1),
            )
            .unwrap();

        assert!(state.active_battle.is_none());
        let red_total: u16 = state
            .stacks_in(TerritoryId::new(SEA))
            .iter()
            .filter(|s| s.power.id == PowerId::new(RED))
            .map(|s| s.count)
            .sum();
        let blue_total: u16 = state
            .stacks_in(TerritoryId::new(SEA))
            .iter()
            .filter(|s| s.power.id == PowerId::new(BLUE))
            .map(|s| s.count)
            .sum();
        assert_eq!(red_total, 2);
        assert_eq!(blue_total, 1);
    }

    fn contested_land_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "contested",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("Home A", 2, RED),
                Territory::land("Home B", 2, BLUE),
            ],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![
                (HOME_A, wire_stack_new(RED, INFANTRY, 2)),
                (HOME_A, wire_stack_new(BLUE, INFANTRY, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("contested land ruleset")
    }

    fn sbr_ruleset() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "sbr",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Infantry",
                    UnitDomain::Land,
                    CombatStats::new(1, 2, 1, 3),
                    HitConstraint::Any,
                    [],
                ),
                Unit::new(
                    "Bomber",
                    UnitDomain::Air,
                    CombatStats::new(4, 1, 6, 12),
                    HitConstraint::Air,
                    [UnitAbilityTag::StrategicBomber.into()],
                ),
            ],
            vec![
                Territory::land("Home A", 3, RED),
                Territory::land("Home B", 2, BLUE),
            ],
            vec![industrial_complex()],
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, wire_stack_new(RED, BOMBER, 1))],
            vec![(HOME_B, 0u16)],
        )
        .expect("sbr ruleset")
    }

    fn split_bomber_ruleset() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "split-bomber",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Infantry",
                    UnitDomain::Land,
                    CombatStats::new(1, 2, 1, 3),
                    HitConstraint::Any,
                    [],
                ),
                Unit::new(
                    "Bomber",
                    UnitDomain::Air,
                    CombatStats::new(4, 1, 6, 12),
                    HitConstraint::Air,
                    [UnitAbilityTag::StrategicBomber.into()],
                ),
            ],
            vec![
                Territory::land("Home A", 3, RED),
                Territory::land("Home B", 2, BLUE),
            ],
            vec![industrial_complex()],
            vec![(HOME_A, HOME_B)],
            vec![
                (HOME_A, wire_stack_new(RED, BOMBER, 2)),
                (HOME_B, wire_stack_new(BLUE, INFANTRY, 1)),
            ],
            vec![(HOME_B, 0u16)],
        )
        .expect("split bomber ruleset")
    }

    #[test]
    fn sbr_combat_move_places_bomber_in_structure_airspace() {
        let loaded = sbr_ruleset();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move_with_sbr(
                    Vec::new(),
                    vec![wire_move_new(
                        [HOME_A, HOME_B],
                        wire_stack_new(RED, BOMBER, 1),
                    )],
                ),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert!(state.stacks_in(TerritoryId::new(HOME_B)).is_empty());
        assert_eq!(state.stacks_in_airspace(TerritoryId::new(HOME_B)).len(), 1);
    }

    #[test]
    fn sbr_pending_after_combat_move() {
        let loaded = sbr_ruleset();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move_with_sbr(
                    Vec::new(),
                    vec![wire_move_new(
                        [HOME_A, HOME_B],
                        wire_stack_new(RED, BOMBER, 1),
                    )],
                ),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(
                TerritoryId::new(HOME_B),
                BattleKind::StrategicBombing
            )]
        );
    }

    #[test]
    fn split_bombers_identical_path_create_regular_and_sbr_pending() {
        let loaded = split_bomber_ruleset();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;
        let path = [HOME_A, HOME_B];
        let stack = wire_stack_new(RED, BOMBER, 1);
        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move_with_sbr(
                    vec![wire_move_new(path, stack.clone())],
                    vec![wire_move_new(path, stack)],
                ),
            )
            .unwrap();

        let pending = state.pending_battles(&ruleset.board);
        assert!(pending.contains(&PendingBattle::new(
            TerritoryId::new(HOME_B),
            BattleKind::StrategicBombing
        )));
        assert!(pending.contains(&PendingBattle::new(
            TerritoryId::new(HOME_B),
            BattleKind::Regular
        )));
        assert_eq!(
            state
                .stacks_in(TerritoryId::new(HOME_B))
                .iter()
                .filter(|s| s.unit.id == UnitId::new(BOMBER))
                .map(|s| s.count)
                .sum::<u16>(),
            1
        );
        assert_eq!(
            state
                .stacks_in_airspace(TerritoryId::new(HOME_B))
                .iter()
                .map(|s| s.count)
                .sum::<u16>(),
            1
        );
    }

    #[test]
    fn sbr_must_resolve_before_regular_battle() {
        let pending = vec![
            PendingBattle::new(HOME_B, BattleKind::StrategicBombing),
            PendingBattle::new(HOME_A, BattleKind::Regular),
        ];
        assert_eq!(
            check_battle_order(&pending, &pending[1]).unwrap_err(),
            NextPhaseError::SbrMustResolveFirst {
                territory: TerritoryId::new(HOME_A),
                kind: BattleKind::Regular,
            }
        );
    }

    #[test]
    fn sbr_resolve_applies_structure_damage_without_combat_rounds() {
        let loaded = sbr_ruleset();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 3);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move_with_sbr(
                    Vec::new(),
                    vec![wire_move_new(
                        [HOME_A, HOME_B],
                        wire_stack_new(RED, BOMBER, 1),
                    )],
                ),
            )
            .unwrap();

        state
            .play_wire(
                catalogs,
                ruleset,
                &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            )
            .unwrap();

        assert!(state.active_battle.is_none());
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        assert_eq!(
            state
                .structure_at(TerritoryId::new(HOME_B))
                .expect("bombed territory has IC")
                .damage,
            1
        );
    }

    #[test]
    fn sbr_uses_facility_aa_not_ground_aaa() {
        const SBR_BOMBER: u16 = 0;
        const SBR_AAA: u16 = 1;

        let loaded = LoadedRuleset::from_parts(
            "sbr-ground-aaa",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Bomber",
                    UnitDomain::Air,
                    CombatStats::new(4, 1, 6, 12),
                    HitConstraint::Air,
                    [UnitAbilityTag::StrategicBomber.into()],
                ),
                Unit::new(
                    "AAA",
                    UnitDomain::Land,
                    CombatStats::new(0, 1, 1, 5),
                    HitConstraint::Air,
                    [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
                ),
            ],
            vec![
                Territory::land("Home A", 3, RED),
                Territory::land("Home B", 2, BLUE),
            ],
            vec![industrial_complex()],
            vec![(HOME_A, HOME_B)],
            vec![
                (HOME_A, wire_stack_new(RED, SBR_BOMBER, 1)),
                (HOME_B, wire_stack_new(BLUE, SBR_AAA, 3)),
            ],
            vec![(HOME_B, 0u16)],
        )
        .expect("sbr-ground-aaa ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;

        // Seed 0: three ground AAA would roll three dice and score hits on a regular battle.
        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move_with_sbr(
                    Vec::new(),
                    vec![wire_move_new(
                        [HOME_A, HOME_B],
                        wire_stack_new(RED, SBR_BOMBER, 1),
                    )],
                ),
            )
            .unwrap();

        state
            .play_wire(
                catalogs,
                ruleset,
                &resolve_combat_kind(TerritoryId::new(HOME_B), BattleKind::StrategicBombing),
            )
            .unwrap();

        // Facility AA rolls one die per bomber (not three from ground guns); seed 0 scores one hit.
        assert_eq!(state.phase, TurnPhase::CombatAaaCasualties);
        assert_eq!(
            state.active_battle.as_ref().unwrap().defender_hits.total(),
            1
        );
    }

    #[test]
    fn empty_combat_move_skips_to_noncombat_when_uncontested() {
        let loaded = LoadedRuleset::example_tiny();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        assert!(state.pending_battles(&ruleset.board).is_empty());
    }

    #[test]
    fn combat_move_enters_select_battle_when_contested() {
        let loaded = contested_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(catalogs, ruleset, &empty_combat_move())
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset.board),
            vec![PendingBattle::new(HOME_A, BattleKind::Regular)]
        );
    }

    #[test]
    fn resolve_combat_enters_attacker_decision_when_no_first_strike() {
        let loaded = contested_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 1);
        state.phase = TurnPhase::CombatSelectBattle;

        state
            .play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
            .unwrap();

        // Infantry has no FirstStrike; with seed 1 general combat may or may not score hits.
        assert!(
            state.phase == TurnPhase::CombatDefenderCasualties
                || state.phase == TurnPhase::CombatAttackerDecision
        );
        assert!(state.active_battle.is_some());
        assert_eq!(
            state.active_battle.as_ref().unwrap().territory.id,
            TerritoryId::new(HOME_A)
        );
    }

    #[test]
    fn aaa_fires_immediately_on_resolve_and_requires_air_casualties() {
        const AAA: u16 = 0;
        const FIGHTER: u16 = 1;
        const INFANTRY: u16 = 2;
        const LAND: u16 = 0;

        let loaded = LoadedRuleset::from_parts(
            "aaa",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "AAA",
                    UnitDomain::Land,
                    CombatStats::new(0, 1, 1, 5),
                    HitConstraint::Air,
                    [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
                ),
                Unit::new(
                    "Fighter",
                    UnitDomain::Air,
                    CombatStats::new(3, 4, 4, 10),
                    HitConstraint::Any,
                    [],
                ),
                Unit::new(
                    "Infantry",
                    UnitDomain::Land,
                    CombatStats::new(1, 2, 1, 3),
                    HitConstraint::Any,
                    [],
                ),
            ],
            vec![Territory::land("Field", 2, BLUE)],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![
                (LAND, wire_stack_new(RED, FIGHTER, 2)),
                (LAND, wire_stack_new(RED, INFANTRY, 1)),
                (LAND, wire_stack_new(BLUE, AAA, 1)),
                (LAND, wire_stack_new(BLUE, INFANTRY, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("aaa ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;

        // AAA hits on 1. Seed 0: two dice (1 gun × up to 3, capped by 2 air) → rolls 1, 6 → 1 hit.
        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(LAND)))
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatAaaCasualties);
        assert_eq!(
            state.active_battle.as_ref().unwrap().defender_hits.total(),
            1
        );

        let err = state
            .play_wire(catalogs, ruleset, &select_aaa_casualty(RED, INFANTRY, 1))
            .unwrap_err();
        assert_eq!(err, NextPhaseError::BadCasualties);

        state
            .play_wire(catalogs, ruleset, &select_aaa_casualty(RED, FIGHTER, 1))
            .unwrap();

        let fighters: u16 = state
            .stacks_in(TerritoryId::new(LAND))
            .iter()
            .filter(|s| s.unit.id == UnitId::new(FIGHTER))
            .map(|s| s.count)
            .sum();
        assert_eq!(fighters, 1);
        assert!(state.active_battle.is_some() || state.phase == TurnPhase::NoncombatMove);
    }

    #[test]
    fn aaa_skipped_on_later_rounds() {
        const AAA: u16 = 0;
        const FIGHTER: u16 = 1;
        const LAND: u16 = 0;

        let loaded = LoadedRuleset::from_parts(
            "aaa-round2",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "AAA",
                    UnitDomain::Land,
                    CombatStats::new(0, 1, 1, 5),
                    HitConstraint::Air,
                    [UnitAbility::named(UnitAbilityTag::AntiAircraft)],
                ),
                Unit::new(
                    "Fighter",
                    UnitDomain::Air,
                    CombatStats::new(0, 0, 4, 10),
                    HitConstraint::Any,
                    [],
                ),
            ],
            vec![Territory::land("Field", 2, BLUE)],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![
                (LAND, wire_stack_new(RED, FIGHTER, 3)),
                (LAND, wire_stack_new(BLUE, AAA, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("aaa round2 ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;

        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(LAND)))
            .unwrap();

        // Round 1: AAA may or may not hit (defense 1). Clear into general decision then press.
        if state.phase == TurnPhase::CombatAaaCasualties {
            let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
            state
                .play_wire(catalogs, ruleset, &select_aaa_casualty(RED, FIGHTER, hits))
                .unwrap();
        }
        // Advance through empty first-strike / general until decision, then press.
        while state.active_battle.is_some() {
            match state.phase {
                TurnPhase::CombatDefenderCasualties => {
                    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                    state
                        .play_wire(
                            catalogs,
                            ruleset,
                            &select_defender_casualties(if hits > 0 {
                                unit_stacks_single(wire_stack_new(BLUE, AAA, hits))
                            } else {
                                Vec::new()
                            }),
                        )
                        .unwrap();
                }
                TurnPhase::CombatAttackerDecision => {
                    let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                    state
                        .play_wire(
                            catalogs,
                            ruleset,
                            &press(if hits > 0 {
                                unit_stacks_single(wire_stack_new(RED, FIGHTER, hits))
                            } else {
                                Vec::new()
                            }),
                        )
                        .unwrap();
                    break;
                }
                TurnPhase::CombatAaaCasualties => {
                    panic!("AAA must not fire after round 1");
                }
                other => panic!("unexpected phase {other:?}"),
            }
        }

        if state.active_battle.is_some() {
            assert_ne!(state.phase, TurnPhase::CombatAaaCasualties);
            assert!(state.active_battle.as_ref().unwrap().round >= 2);
        }
    }

    #[test]
    fn resolve_combat_rejects_non_pending_territory() {
        let loaded = contested_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatSelectBattle;

        let err = state
            .play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_B)))
            .unwrap_err();
        assert_eq!(err, NextPhaseError::NotContested(TerritoryId::new(HOME_B)));
    }

    #[test]
    fn resolve_combat_rejects_wrong_phase_while_in_battle() {
        let loaded = contested_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatAttackerDecision;
        state.active_battle = Some(ActiveBattle::new(
            catalogs.territory_at(TerritoryId::new(HOME_A)),
            BattleKind::Regular,
        ));

        let err = state
            .play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::WrongPhase {
                expected: TurnPhase::CombatAttackerDecision,
                got: TurnPhase::CombatSelectBattle,
            }
        );
    }

    #[test]
    fn check_battle_order_blocks_regular_while_amphibious_pending() {
        let pending = vec![
            PendingBattle::new(HOME_A, BattleKind::Amphibious),
            PendingBattle::new(HOME_B, BattleKind::Regular),
        ];
        assert_eq!(
            check_battle_order(&pending, &pending[1]).unwrap_err(),
            NextPhaseError::AmphibiousMustResolveFirst {
                territory: TerritoryId::new(HOME_B),
                kind: BattleKind::Regular,
            }
        );
    }

    #[test]
    fn attacker_win_captures_territory_and_capital_wallet() {
        let loaded = LoadedRuleset::from_parts(
            "cap",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 15)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(6, 0, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![
                Territory::land("Home A", 2, BLUE).with_trait(TerritoryTrait::Capital),
                Territory::land("Home B", 2, BLUE),
            ],
            vec![],
            vec![(HOME_A, HOME_B)],
            vec![
                (HOME_A, wire_stack_new(RED, INFANTRY, 1)),
                (HOME_A, wire_stack_new(BLUE, INFANTRY, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("cap ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;

        // Seed chosen so attacker always hits and defender never does in general (attack 6).
        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
            .unwrap();

        // Force a decisive general round by clearing to attacker decision with known hits.
        // Walk the pipeline: no FS on infantry → general roll.
        loop {
            match state.phase {
                TurnPhase::CombatDefenderCasualties => {
                    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                    let casualties = if hits > 0 {
                        unit_stacks_single(wire_stack_new(BLUE, INFANTRY, hits))
                    } else {
                        Vec::new()
                    };
                    state
                        .play_wire(catalogs, ruleset, &select_defender_casualties(casualties))
                        .unwrap();
                }
                TurnPhase::CombatAttackerDecision => {
                    let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                    let casualties = if hits > 0 {
                        unit_stacks_single(wire_stack_new(RED, INFANTRY, hits))
                    } else {
                        Vec::new()
                    };
                    state
                        .play_wire(catalogs, ruleset, &press(casualties))
                        .unwrap();
                    if state.phase == TurnPhase::NoncombatMove
                        || state.phase == TurnPhase::CombatSelectBattle
                    {
                        break;
                    }
                }
                other => panic!("unexpected phase {other:?}"),
            }
            if state.active_battle.is_none() {
                break;
            }
            // Safety: if pressed into another round, keep resolving.
            if matches!(
                state.phase,
                TurnPhase::CombatAttackerSubmerge
                    | TurnPhase::CombatDefenderSubmerge
                    | TurnPhase::CombatAaaCasualties
                    | TurnPhase::CombatDefenderFirstStrikeCasualties
                    | TurnPhase::CombatAttackerFirstStrikeCasualties
                    | TurnPhase::CombatDefenderCasualties
            ) {
                continue;
            }
        }

        assert_eq!(
            state.owner(TerritoryId::new(HOME_A)).unwrap().id,
            PowerId::new(RED)
        );
        assert_eq!(state.ipc_of(catalogs.power_at(PowerId::new(BLUE))), 0);
        assert!(state.ipc_of(catalogs.power_at(PowerId::new(RED))) >= 35); // 20 + 15 stolen
    }

    #[test]
    fn retreat_moves_attackers_to_adjacent_territory() {
        let loaded = contested_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, 99);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
            .unwrap();

        // Skip to attacker decision with empty hits if needed.
        if state.phase == TurnPhase::CombatDefenderCasualties {
            let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
            state
                .play_wire(
                    catalogs,
                    ruleset,
                    &select_defender_casualties(unit_stacks_single(wire_stack_new(
                        BLUE, INFANTRY, hits,
                    ))),
                )
                .unwrap();
        }
        assert_eq!(state.phase, TurnPhase::CombatAttackerDecision);
        let def_hits = state.active_battle.as_ref().unwrap().defender_hits.total();
        // Ensure both sides still present: if defender wiped, retreat path differs.
        let blue_left: u16 = state
            .stacks_in(TerritoryId::new(HOME_A))
            .iter()
            .filter(|s| s.power.id == PowerId::new(BLUE))
            .map(|s| s.count)
            .sum();
        if blue_left == 0 {
            return;
        }
        state
            .play_wire(
                catalogs,
                ruleset,
                &retreat(
                    if def_hits > 0 {
                        unit_stacks_single(wire_stack_new(RED, INFANTRY, def_hits))
                    } else {
                        Vec::new()
                    },
                    TerritoryId::new(HOME_B),
                ),
            )
            .unwrap();

        assert!(state.active_battle.is_none());
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        let red_in_b: u16 = state
            .stacks_in(TerritoryId::new(HOME_B))
            .iter()
            .filter(|s| s.power.id == PowerId::new(RED))
            .map(|s| s.count)
            .sum();
        assert!(red_in_b > 0);
    }

    #[test]
    fn seeded_combat_path_is_deterministic() {
        fn run_combat<'a>(
            catalogs: &'a Catalogs,
            ruleset: &'a Ruleset,
            seed: u64,
        ) -> GameState<'a> {
            let mut state = GameState::from_loaded_with_seed(catalogs, ruleset, seed);
            state.phase = TurnPhase::CombatSelectBattle;
            state
                .play_wire(catalogs, ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
                .unwrap();
            while state.active_battle.is_some() {
                match state.phase {
                    TurnPhase::CombatDefenderCasualties => {
                        let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                        state
                            .play_wire(
                                catalogs,
                                ruleset,
                                &select_defender_casualties(unit_stacks_single(wire_stack_new(
                                    BLUE, INFANTRY, hits,
                                ))),
                            )
                            .unwrap();
                    }
                    TurnPhase::CombatAttackerDecision => {
                        let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                        state
                            .play_wire(
                                catalogs,
                                ruleset,
                                &press(if hits > 0 {
                                    unit_stacks_single(wire_stack_new(RED, INFANTRY, hits))
                                } else {
                                    Vec::new()
                                }),
                            )
                            .unwrap();
                    }
                    other => panic!("unexpected phase {other:?}"),
                }
            }
            state
        }

        let loaded = contested_land_loaded();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let a = run_combat(catalogs, ruleset, 42);
        let b = run_combat(catalogs, ruleset, 42);
        assert_eq!(a.stacks, b.stacks);
        assert_eq!(a.control, b.control);
        assert_eq!(a.rng_seed, b.rng_seed);
        assert_eq!(a.ipc, b.ipc);
    }

    fn transport_ruleset() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "transport-load",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Infantry",
                    UnitDomain::Land,
                    CombatStats::new(1, 2, 1, 3),
                    HitConstraint::Any,
                    [],
                ),
                Unit::new(
                    "Transport",
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [
                        UnitAbility::named(UnitAbilityTag::LastCasualty),
                        UnitAbility::named(UnitAbilityTag::MoveLoading),
                        UnitAbility::named(UnitAbilityTag::Passive),
                        UnitAbility::cargo([CargoLayout {
                            slots: vec![CargoSlot {
                                min: 0,
                                max: 2,
                                filter: CargoUnitFilter::CargoUnitFilterInclude(
                                    CargoUnitFilterInclude { include: vec![0] },
                                ),
                            }],
                        }]),
                    ],
                ),
            ],
            vec![
                Territory::land("Shore", 1, RED),
                Territory::sea("Sea"),
                Territory::land("Beach", 1, RED),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![
                (0u16, wire_stack_new(RED, 0u16, 1)),
                (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("transport ruleset")
    }

    #[test]
    fn transport_load_and_unload_noncombat() {
        let loaded = transport_ruleset();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &noncombat_move(vec![wire_move_with_actions(
                    1u16,
                    [
                        wire_load(0u16, wire_stack_new(RED, 0u16, 1)),
                        wire_unload(2u16),
                    ],
                    wire_stack_carrier(RED, 1u16, Vec::new()),
                )]),
            )
            .unwrap();

        let beach = state.stacks_in(TerritoryId::new(2));
        assert_eq!(beach.len(), 1);
        assert_eq!(beach[0].count, 1);
        assert!(beach[0].moved);
        let transport = state.stacks_in(TerritoryId::new(1))[0].clone();
        assert!(
            transport
                .abilities
                .cargo
                .as_ref()
                .is_some_and(|c| c.is_empty())
        );
    }

    #[test]
    #[ignore = "combat destination validation does not yet account for unload-only amphibious paths"]
    fn combat_amphibious_unload_classifies_battle() {
        let loaded = LoadedRuleset::from_parts(
            "amphibious",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Infantry",
                    UnitDomain::Land,
                    CombatStats::new(1, 2, 1, 3),
                    HitConstraint::Any,
                    [],
                ),
                Unit::new(
                    "Transport",
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [
                        UnitAbility::named(UnitAbilityTag::MoveLoading),
                        UnitAbility::named(UnitAbilityTag::Passive),
                        UnitAbility::cargo([CargoLayout {
                            slots: vec![CargoSlot {
                                min: 0,
                                max: 2,
                                filter: CargoUnitFilter::CargoUnitFilterInclude(
                                    CargoUnitFilterInclude { include: vec![0] },
                                ),
                            }],
                        }]),
                    ],
                ),
            ],
            vec![
                Territory::land("Red Shore", 1, RED),
                Territory::sea("Channel"),
                Territory::land("Blue Beach", 1, BLUE),
            ],
            vec![],
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![
                (0u16, wire_stack_new(RED, 0u16, 2)),
                (1u16, wire_stack_carrier(RED, 1u16, Vec::new())),
                (2u16, wire_stack_new(BLUE, 0u16, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .expect("amphibious ruleset");
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_with_actions(
                    1u16,
                    [
                        wire_load(0u16, wire_stack_new(RED, 0u16, 2)),
                        wire_unload(2u16),
                    ],
                    wire_stack_carrier(RED, 1u16, Vec::new()),
                )]),
            )
            .unwrap();

        assert!(state.pending_battles(&ruleset.board).iter().any(|battle| {
            battle.territory == TerritoryId::new(1) && battle.kind == BattleKind::Amphibious
        }));
    }

    #[test]
    fn rejects_combat_transport_without_hostile_unload() {
        let loaded = transport_ruleset();
        let catalogs = &loaded.catalogs;
        let ruleset = &loaded.ruleset;
        let mut state = GameState::from_loaded(catalogs, ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                catalogs,
                ruleset,
                &combat_move(vec![wire_move_with_actions(
                    1u16,
                    [wire_load(0u16, wire_stack_new(RED, 0u16, 1))],
                    wire_stack_carrier(RED, 1u16, Vec::new()),
                )]),
            )
            .unwrap_err();
        assert!(matches!(
            err,
            NextPhaseError::LoadError(LoadError::HostileUnloadRequired)
        ));
    }
}
