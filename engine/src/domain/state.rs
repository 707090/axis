use std::collections::BTreeMap;

use super::board::BoardTopology;
use super::board_layer::{BoardLayer, BoardPlacements, empty_board_placements};
use super::catalog::{CatalogResolved, Catalogs, PowerDef, PowerId, StructureDef, TerritoryDef, TerritoryId, UnitDef};
use super::combat::{ActiveBattle, with_active_first_strike, with_active_submersible};
use super::ruleset::Ruleset;
use super::stack::{BattleSide, LayeredUnitStacks, PlacedUnitStacks, StackError, UnitMoves, UnitPred, UnitStack, UnitStackSlice, UnitStacks};
use super::structure::{PlacedStructures, StructurePlacement};
use super::turn_history::TurnHistory;
use crate::action::{
    AttackOrder, BattleKind, CombatError, CombatMoveOrders, MobilizationAction, MovementError, NextPhaseError, PendingBattle, PhaseAction, PurchaseAction,
    TurnPhase, air_carrier, air_landing, combat, mobilization, movement, purchase, resolvable_battles,
};
use crate::domain::api::convert;
use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitAbilityTag, UnitDomain};
use crate::domain::purchases::Purchases;

fn stack_to_movement(territory: TerritoryId, unit: UnitDef<'_>, err: StackError) -> MovementError {
    match err {
        StackError::Insufficient { have, need } => MovementError::InsufficientUnits {
            territory,
            unit: unit.id,
            need,
            have,
        },
        StackError::Incompatible => MovementError::NonGenericStack,
        StackError::CountOverflow => MovementError::UnitCountOverflow,
    }
}

/// How [`GameState::take_stack_internal`] interprets stack identity when removing units.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TakeMode {
    /// Reject stacks that carry fuel (generic takes such as load).
    Generic,
    /// Allow fuel-bearing stacks; reject already-moved non-aircraft.
    ForMove,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState<'a> {
    pub control: BTreeMap<TerritoryDef<'a>, PowerDef<'a>>,
    /// Unit placements by [`BoardLayer`]. Overlay layers flatten into Default on combat phase exit only.
    pub board: BoardPlacements<'a>,
    pub structures: PlacedStructures<'a>,
    pub ipc: Vec<u16>,
    current_power: PowerDef<'a>,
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

    pub fn layer(&self, layer: BoardLayer) -> &PlacedUnitStacks<'a> {
        &self.board[layer]
    }

    pub fn layer_mut(&mut self, layer: BoardLayer) -> &mut PlacedUnitStacks<'a> {
        &mut self.board[layer]
    }

    /// Default layer (compat).
    pub fn stacks(&self) -> &PlacedUnitStacks<'a> {
        self.layer(BoardLayer::Default)
    }

    pub fn stacks_mut(&mut self) -> &mut PlacedUnitStacks<'a> {
        self.layer_mut(BoardLayer::Default)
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
            TerritoryKind::Sea => self.stacks_in(territory.id).filter_units(BattleSide::defending(to_power)).any(|s| !UnitAbilityTag::Passive.matches(s)),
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
            TerritoryKind::Sea => self.stacks_in(territory.id).filter_units(BattleSide::defending(to_power)).next().is_none(),
        }
    }

    /// Whether `territory` contains enemy units that `to_power` may attack.
    ///
    /// Unlike [`is_territory_hostile`](Self::is_territory_hostile), this only
    /// considers units present in the territory, including
    /// [`Passive`](UnitAbilityTag::Passive) enemy units.
    pub fn is_territory_attackable(&self, territory: TerritoryDef<'a>, to_power: PowerDef<'a>) -> bool {
        self.stacks_in(territory.id).filter_units(BattleSide::defending(to_power)).next().is_some()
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

    pub fn stacks_in(&self, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.stacks_in_layer(BoardLayer::Default, territory)
    }

    pub fn stacks_in_layer(&self, layer: BoardLayer, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.layer(layer).get(&territory).map_or(&[], UnitStacks::as_slice)
    }

    pub fn stacks_in_airspace(&self, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.stacks_in_layer(BoardLayer::StructureAirspace, territory)
    }

    pub fn stacks_in_beaches(&self, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.stacks_in_layer(BoardLayer::Beaches, territory)
    }

    /// Fighting stacks for an active non-SBR battle: Default ∪ Beaches at the battle territory.
    fn fighting_stacks_at(&self, territory: TerritoryId) -> Vec<UnitStack<'a>> {
        let mut combined = UnitStacks::new();
        for stack in self.stacks_in(territory) {
            combined.merge(stack.clone());
        }
        for stack in self.stacks_in_beaches(territory) {
            combined.merge(stack.clone());
        }
        combined.as_slice().to_vec()
    }

    pub fn active_battle_stacks(&self) -> Option<&[UnitStack<'a>]> {
        let battle = self.active_battle.as_ref()?;
        Some(if battle.kind == BattleKind::StrategicBombing {
            self.stacks_in_airspace(battle.territory.id)
        } else {
            // Prefer owned merge via active_battle_stacks_owned for Default∪Beaches.
            // Borrowed view is Default-only; callers that need beaches must use owned.
            self.stacks_in(battle.territory.id)
        })
    }

    pub(crate) fn active_battle_stacks_owned(&self) -> Result<Vec<UnitStack<'a>>, CombatError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        Ok(if battle.kind == BattleKind::StrategicBombing {
            self.stacks_in_airspace(battle.territory.id).to_vec()
        } else {
            self.fighting_stacks_at(battle.territory.id)
        })
    }

    fn side_has_units_in_active_battle(&self, side: BattleSide) -> bool {
        self.active_battle_stacks_owned().ok().map(|stacks| stacks.filter_units(side.relative_to(self.current_power)).has_any()).unwrap_or(false)
    }

    /// Overland (Default-layer) attackers in the active battle territory.
    pub(crate) fn active_battle_default_attacker_stacks(&self) -> impl Iterator<Item = &UnitStack<'a>> + '_ {
        let territory = self.active_battle.as_ref().map(|battle| battle.territory.id);
        territory.into_iter().flat_map(|territory| self.stacks_in(territory).filter_units(BattleSide::attacking(self.current_power)))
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
    pub fn pending_battles(&self, board: &BoardTopology) -> Vec<PendingBattle> {
        let mut battles = Vec::new();
        for (territory, stacks) in self.layer(BoardLayer::StructureAirspace).iter() {
            if stacks.filter_units(BattleSide::attacking(self.current_power)).has_any() {
                battles.push(PendingBattle::new(territory.id, BattleKind::StrategicBombing));
            }
        }
        let mut seen_land_or_sea = std::collections::BTreeSet::new();
        for layer in [BoardLayer::Default, BoardLayer::Beaches] {
            for (territory, _) in self.layer(layer).iter() {
                if !seen_land_or_sea.insert(territory.id) {
                    continue;
                }
                if territory.kind == TerritoryKind::Sea && self.is_invading_sea_zone(&territory, board) {
                    continue;
                }
                if territory.kind == TerritoryKind::Land && self.was_amphibious_assault_target(&territory, board) {
                    if let Some((_, kind)) = self.next_amphibious_step(*territory, board) {
                        battles.push(PendingBattle::new(territory.id, kind));
                    }
                } else if self.is_contested(territory.id) {
                    battles.push(PendingBattle::new(territory.id, BattleKind::Regular));
                }
            }
        }
        battles
    }

    /// Sea zone where the active power has transports that unloaded into hostile adjacent land,
    /// and the zone itself is still contested — subsumed into the invaded land's own pending
    /// battle rather than listed separately (see `pending_battles`).
    fn is_invading_sea_zone(&self, sea: &TerritoryDef<'a>, board: &BoardTopology) -> bool {
        if sea.kind != TerritoryKind::Sea || !self.is_contested(sea.id) {
            return false;
        }
        board.neighbors(sea.id).iter().any(|land_id| self.territory_def_on_map(*land_id).is_some_and(|land| self.amphibious_unload_between(sea, &land, board)))
    }

    /// Every sea zone currently contested and invading some land this turn — used to snapshot
    /// `TurnHistory::sea_zones_with_battle` at combat-move-commit time, independent of
    /// `pending_battles`' land-keyed `Amphibious` entries (a land's entry doesn't name which of
    /// its, possibly several, invading sea zones are actually contested).
    fn contested_invading_sea_zone_ids(&self, board: &BoardTopology) -> std::collections::BTreeSet<TerritoryId> {
        let mut ids = std::collections::BTreeSet::new();
        for layer in [BoardLayer::Default, BoardLayer::Beaches] {
            for (territory, _) in self.layer(layer).iter() {
                if territory.kind == TerritoryKind::Sea && self.is_invading_sea_zone(&territory, board) {
                    ids.insert(territory.id);
                }
            }
        }
        ids
    }

    /// Sea zones the active power unloaded combat units into `land` from this turn — contested or
    /// not. This is what makes `land` "an amphibious assault target"; whether any of those zones
    /// still needs a sea battle fought is a separate question (see `next_contested_invading_sea`).
    fn invading_sea_zones<'b>(&'b self, land: &'b TerritoryDef<'a>, board: &'b BoardTopology) -> impl Iterator<Item = TerritoryDef<'a>> + 'b {
        board
            .neighbors(land.id)
            .iter()
            .filter_map(move |&sea_id| self.territory_def_on_map(sea_id).filter(|sea| self.amphibious_unload_between(sea, land, board)))
    }

    pub(crate) fn was_amphibious_assault_target(&self, land: &TerritoryDef<'a>, board: &BoardTopology) -> bool {
        self.invading_sea_zones(land, board).next().is_some()
    }

    // TODO: hardcoded to lowest territory id; should let the player choose which
    // contested invading sea zone to resolve first when a land has more than one.
    pub(crate) fn next_contested_invading_sea(&self, land: &TerritoryDef<'a>, board: &BoardTopology) -> Option<TerritoryDef<'a>> {
        self.invading_sea_zones(land, board).filter(|sea| self.is_contested(sea.id)).min_by_key(|sea| sea.id)
    }

    /// The next concrete step to resolve `land`'s amphibious assault: another contested invading
    /// sea zone, or (once those are clear — including immediately, if none were ever contested)
    /// the land battle itself if it's still contested. `None` once the whole assault is done.
    fn next_amphibious_step(&self, land: TerritoryDef<'a>, board: &BoardTopology) -> Option<(TerritoryDef<'a>, BattleKind)> {
        if let Some(sea) = self.next_contested_invading_sea(&land, board) {
            Some((sea, BattleKind::Amphibious))
        } else if self.is_contested(land.id) {
            Some((land, BattleKind::Regular))
        } else {
            None
        }
    }

    fn territory_def_on_map(&self, id: TerritoryId) -> Option<TerritoryDef<'a>> {
        for layer in [BoardLayer::Default, BoardLayer::Beaches] {
            if let Some((territory, _)) = self.layer(layer).iter().find(|(territory, _)| territory.id == id) {
                return Some(*territory);
            }
        }
        None
    }

    // Combat-move unload paths recorded in turn history classify amphibious assaults.
    fn amphibious_unload_between(&self, sea: &TerritoryDef<'a>, land: &TerritoryDef<'a>, board: &BoardTopology) -> bool {
        if sea.kind != TerritoryKind::Sea || land.kind != TerritoryKind::Land || !board.neighbors(sea.id).contains(&land.id) {
            return false;
        }
        self.turn_history.combat_unloaded_between(sea.id, land.id)
    }

    pub(crate) fn is_contested(&self, territory: TerritoryId) -> bool {
        let attackers_on_default = self.stacks_in(territory).filter_units(BattleSide::attacking(self.current_power)).has_any();
        let attackers_on_beaches = self.stacks_in_beaches(territory).filter_units(BattleSide::attacking(self.current_power)).has_any();
        let defenders = self.stacks_in(territory).filter_units(BattleSide::defending(self.current_power)).has_any();
        (attackers_on_default || attackers_on_beaches) && defenders
    }

    pub fn next_phase(&mut self, catalogs: &'a Catalogs, ruleset: &'a Ruleset, action: PhaseAction<'a>) -> Result<(), NextPhaseError> {
        if action.phase() != self.phase {
            return Err(NextPhaseError::WrongPhase {
                expected: self.phase,
                got: action.phase(),
            });
        }

        let leaving_mobilization = self.phase == TurnPhase::Mobilization;

        self.phase = match action {
            PhaseAction::Purchase(action) => self.attempt_purchase(action)?,
            PhaseAction::CombatMove(movement) => self.attempt_combat_move(catalogs, &ruleset.board, movement)?,
            PhaseAction::ResolveCombat { territory, kind } => self.attempt_resolve_combat(&ruleset.board, territory, kind)?,
            PhaseAction::SelectBombardCasualties(casualties) => self.attempt_bombard_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectAaaCasualties(casualties) => self.attempt_aaa_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectAttackerSubmerge(selection) => self.attempt_submerge(&ruleset.board, &selection, BattleSide::Attacker)?,
            PhaseAction::SelectDefenderSubmerge(selection) => self.attempt_submerge(&ruleset.board, &selection, BattleSide::Defender)?,
            PhaseAction::SelectDefenderFirstStrikeCasualties(casualties) => self.attempt_defender_first_strike_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectAttackerFirstStrikeCasualties(casualties) => self.attempt_attacker_first_strike_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectDefenderCasualties(casualties) => self.attempt_defender_casualties(&ruleset.board, &casualties)?,
            PhaseAction::SelectAttackerCasualties(casualties) => self.attempt_attacker_casualties(&ruleset.board, &casualties)?,
            PhaseAction::AttackerCombatDecision { order } => self.attempt_attacker_combat_decision(&ruleset.board, order)?,
            PhaseAction::NoncombatMove(movement) => self.attempt_noncombat_move(catalogs, &ruleset.board, movement)?,
            PhaseAction::Mobilization(action) => self.attempt_mobilization(&ruleset.board, action)?,
        };

        if leaving_mobilization {
            self.collect_income();
            self.merge_up_moved(self.current_power);
            self.current_power = catalogs.next_power_after(self.current_power);
            self.refresh_air_fuel_for_power(self.current_power);
            self.turn_history = TurnHistory::begin_turn(&self.control);
        }
        Ok(())
    }

    /// Resolve an OpenAPI wire action and apply via [`GameState::next_phase`].
    pub fn play_wire(&mut self, catalogs: &'a Catalogs, ruleset: &'a Ruleset, wire: &openapi_gen::PhaseAction) -> Result<(), NextPhaseError> {
        self.next_phase(catalogs, ruleset, convert::phase_action_from_openapi(catalogs, ruleset, wire)?)
    }

    fn attempt_purchase(&mut self, action: PurchaseAction<'a>) -> Result<TurnPhase, NextPhaseError> {
        purchase::apply(self, action)?;
        air_carrier::launch_active_power_aircraft_from_carriers(self);
        Ok(TurnPhase::CombatMove)
    }

    fn attempt_combat_move(&mut self, catalogs: &'a Catalogs, board: &BoardTopology, orders: CombatMoveOrders<'a>) -> Result<TurnPhase, NextPhaseError> {
        movement::apply_combat_move_orders(self, catalogs, board, &orders)?;
        let pending = self.pending_battles(board);
        // Snapshot which sea zones are contested before any battle resolves this turn: bombard
        // eligibility depends on whether a sea zone ever hosted a battle, which can't be recovered
        // from live board state once that battle has been fought (see `sea_zones_with_battle`).
        self.turn_history.set_sea_zones_with_battle(self.contested_invading_sea_zone_ids(board));
        if pending.is_empty() {
            self.clear_combat_overlays()?;
            Ok(TurnPhase::NoncombatMove)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    fn attempt_noncombat_move(&mut self, catalogs: &Catalogs, board: &BoardTopology, movement: UnitMoves<'a>) -> Result<TurnPhase, NextPhaseError> {
        self.clear_combat_overlays()?;
        movement::apply_noncombat_move(self, catalogs, board, &movement)?;
        air_carrier::stow_aircraft_on_carriers(self);
        air_landing::check_active_power_aircraft_landed(self)?;
        Ok(TurnPhase::Mobilization)
    }

    /// Opens the next battle — a fresh caller-issued pick, or `end_battle` auto-chaining into the
    /// next step of an already-in-progress amphibious assault (another invading sea zone, or the
    /// assault's own land battle). This is the single place bombard-in-sequence fires: reached
    /// whether the land step follows several auto-chained sea battles or (an invading sea zone
    /// never contested to begin with) is the very first and only step, so both run identically.
    fn attempt_resolve_combat(&mut self, board: &BoardTopology, territory: TerritoryDef<'a>, kind: BattleKind) -> Result<TurnPhase, NextPhaseError> {
        combat::resolve::apply(self, board, territory, kind)?;
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        let battle_kind = battle.kind;
        let is_amphibious_land_step = battle.amphibious_target.is_some();
        if battle_kind == BattleKind::StrategicBombing {
            return self.begin_sbr_raid(board);
        }
        if battle_kind == BattleKind::Regular && is_amphibious_land_step && combat::bombard::roll_bombard(self)? {
            return Ok(TurnPhase::CombatBombardCasualties);
        }
        self.roll_aaa_or_begin_round(board)
    }

    /// Shared tail of battle-opening: AAA opening fire, then round 1 (or an immediate casualty
    /// phase). Reached both fresh off `attempt_resolve_combat` and after bombard casualties
    /// resolve, so AAA still gets its chance even when bombard fired first.
    fn roll_aaa_or_begin_round(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        if combat::casualties::roll_aaa(self, &battle_stacks)? {
            Ok(TurnPhase::CombatAaaCasualties)
        } else {
            self.begin_combat_round(board)
        }
    }

    fn attempt_bombard_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::stage_casualties(self, &battle_stacks, casualties, BattleSide::Defender)?;
        self.roll_aaa_or_begin_round(board)
    }

    fn begin_sbr_raid(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        match combat::strategic_bombing::begin_raid(self)? {
            combat::strategic_bombing::SbrRaidStep::FacilityAaaCasualties => Ok(TurnPhase::CombatAaaCasualties),
            combat::strategic_bombing::SbrRaidStep::Complete => self.end_battle(board, None),
        }
    }

    fn attempt_submerge(&mut self, board: &BoardTopology, selection: &LayeredUnitStacks<'a>, side: BattleSide) -> Result<TurnPhase, NextPhaseError> {
        combat::submerge::apply(self, selection, side)?;
        match side {
            BattleSide::Attacker => self.determine_defender_submersibles(board),
            BattleSide::Defender => self.execute_first_strike(board),
        }
    }

    fn attempt_aaa_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let is_sbr = self.active_battle.as_ref().is_some_and(|battle| battle.kind == BattleKind::StrategicBombing);
        if is_sbr {
            combat::strategic_bombing::apply_aaa_casualties(self, &battle_stacks, casualties)?;
            return self.end_battle(board, None);
        }
        combat::casualties::apply_aaa(self, &battle_stacks, casualties)?;
        self.begin_combat_round(board)
    }

    fn attempt_defender_first_strike_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::apply_defender(self, &battle_stacks, casualties)?;
        self.enter_attacker_first_strike_casualties(board)
    }

    fn attempt_attacker_first_strike_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::apply_attacker(self, &battle_stacks, casualties)?;
        self.execute_general_combat(board)
    }

    fn attempt_defender_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::apply_defender(self, &battle_stacks, casualties)?;
        self.enter_attacker_casualties_or_order(board)
    }

    fn attempt_attacker_casualties(&mut self, board: &BoardTopology, casualties: &LayeredUnitStacks<'a>) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        combat::casualties::apply_attacker(self, &battle_stacks, casualties)?;
        self.enter_attacker_order_or_end(board)
    }

    fn attempt_attacker_combat_decision(&mut self, board: &BoardTopology, order: AttackOrder<'a>) -> Result<TurnPhase, NextPhaseError> {
        combat::decision::validate(self, board, order)?;

        match order {
            AttackOrder::Press => {
                combat::decision::begin_next_round(self)?;
                self.determine_attacker_submersibles(board)
            }
            AttackOrder::Retreat(destination) => {
                combat::decision::retreat_attackers(self, destination)?;
                let attackers_left = self.side_has_units_in_active_battle(BattleSide::Attacker);
                let defenders_left = self.side_has_units_in_active_battle(BattleSide::Defender);
                if attackers_left && defenders_left {
                    combat::decision::begin_next_round(self)?;
                    self.determine_attacker_submersibles(board)
                } else {
                    self.end_battle(board, None)
                }
            }
        }
    }

    /// After defender casualties: assign attacker hits if any, else press/retreat or end.
    fn enter_attacker_casualties_or_order(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            Ok(TurnPhase::CombatAttackerCasualties)
        } else {
            self.enter_attacker_order_or_end(board)
        }
    }

    /// Press/retreat only while both sides remain; otherwise the battle ends automatically.
    fn enter_attacker_order_or_end(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            self.end_battle(board, None)
        } else {
            Ok(TurnPhase::CombatAttackerDecision)
        }
    }

    fn attempt_mobilization(&mut self, board: &BoardTopology, action: MobilizationAction<'a>) -> Result<TurnPhase, NextPhaseError> {
        mobilization::apply(self, board, action)?;
        Ok(TurnPhase::Purchase)
    }

    fn determine_attacker_submersibles(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power();
        if battle_stacks.filter_units(BattleSide::attacking(attacker) & with_active_submersible(battle_stacks, attacker)).has_any() {
            Ok(TurnPhase::CombatAttackerSubmerge)
        } else {
            self.determine_defender_submersibles(board)
        }
    }

    fn determine_defender_submersibles(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks().ok_or(CombatError::NoActiveBattle)?;
        let attacker = self.current_power();
        if battle_stacks.filter_units(BattleSide::defending(attacker) & with_active_submersible(battle_stacks, attacker)).has_any() {
            Ok(TurnPhase::CombatDefenderSubmerge)
        } else {
            self.execute_first_strike(board)
        }
    }

    fn execute_first_strike(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power();
        combat::casualties::roll_and_store_hits(self, &battle_stacks, with_active_first_strike(&battle_stacks, attacker))?;
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.attacker_hits.is_empty() {
            Ok(TurnPhase::CombatDefenderFirstStrikeCasualties)
        } else {
            self.enter_attacker_first_strike_casualties(board)
        }
    }

    fn begin_combat_round(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            return self.end_battle(board, None);
        }
        self.determine_attacker_submersibles(board)
    }

    fn enter_attacker_first_strike_casualties(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            Ok(TurnPhase::CombatAttackerFirstStrikeCasualties)
        } else {
            self.execute_general_combat(board)
        }
    }

    fn execute_general_combat(&mut self, board: &BoardTopology) -> Result<TurnPhase, NextPhaseError> {
        if !self.side_has_units_in_active_battle(BattleSide::Attacker) || !self.side_has_units_in_active_battle(BattleSide::Defender) {
            return self.end_battle(board, None);
        }
        let battle_stacks = self.active_battle_stacks_owned()?;
        let attacker = self.current_power();
        combat::casualties::roll_and_store_hits(self, &battle_stacks, !with_active_first_strike(&battle_stacks, attacker))?;
        // Casualties staged before this roll (e.g. shore bombardment's opening fire) fought as live
        // defenders in the roll above via the live-board read in `battle_stacks`; now that round is
        // resolved, actually remove them — before the defender is asked to pick further casualties.
        combat::casualties::resolve_staged_casualties(self)?;
        let battle = self.active_battle.as_ref().ok_or(CombatError::NoActiveBattle)?;
        if !battle.attacker_hits.is_empty() {
            Ok(TurnPhase::CombatDefenderCasualties)
        } else {
            self.enter_attacker_casualties_or_order(board)
        }
    }

    fn end_battle(&mut self, board: &BoardTopology, retreat_to: Option<TerritoryDef<'a>>) -> Result<TurnPhase, NextPhaseError> {
        // Safety net: a battle can end before `execute_general_combat` ever resolves staged
        // casualties (e.g. the attacker is wiped out by AAA before round 1), so drain them here too.
        combat::casualties::resolve_staged_casualties(self)?;

        if let Some(destination) = retreat_to {
            combat::decision::retreat_attackers(self, destination)?;
        }

        let battle = self.active_battle.take().ok_or(CombatError::NoActiveBattle)?;
        let territory = battle.territory;
        let territory_id = territory.id;
        let kind = battle.kind;
        let amphibious_target = battle.amphibious_target;

        if retreat_to.is_none() {
            let stacks = if kind == BattleKind::StrategicBombing {
                self.stacks_in_airspace(territory_id).to_vec()
            } else {
                self.fighting_stacks_at(territory_id)
            };
            let attackers_left = stacks.filter_units(BattleSide::attacking(self.current_power)).has_any();
            let defenders_left = stacks.filter_units(BattleSide::defending(self.current_power)).has_any();
            let land_attacker_left = stacks.filter_units(BattleSide::attacking(self.current_power) & UnitDomain::Land).has_any();
            if attackers_left && !defenders_left && land_attacker_left && kind != BattleKind::StrategicBombing {
                combat::decision::capture_territory(self, territory)?;
            }
        }

        let pending = self.pending_battles(board);

        // Auto-chain into the next step of an in-progress amphibious assault (another invading
        // sea zone, or the assault's own land battle) rather than stopping at `CombatSelectBattle`
        // and waiting for a second, separate caller-issued action. Always re-enter through the
        // *land* territory + kind (exactly as a fresh caller pick would) rather than the concrete
        // sea/land battle `next_amphibious_step` names — `combat::resolve::apply` re-derives which
        // sea to actually open from that pair, and only tags the opened `ActiveBattle` with
        // `amphibious_target` when the territory it's given is the land itself. Passing the sea
        // territory directly here would open the right battle but lose that tag, breaking the
        // chain after the second hop.
        let land_def = amphibious_target.and_then(|id| self.territory_def_on_map(id));
        let next_kind = land_def.and_then(|land| self.next_amphibious_step(land, board)).map(|(_, kind)| kind);
        if let (Some(land), Some(kind)) = (land_def, next_kind) {
            if resolvable_battles(&pending).contains(&PendingBattle::new(land.id, kind)) {
                return self.attempt_resolve_combat(board, land, kind);
            }
        }

        if pending.is_empty() {
            self.clear_combat_overlays()?;
            Ok(TurnPhase::NoncombatMove)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    pub(crate) fn remove_matching_in_layer(&mut self, layer: BoardLayer, territory: TerritoryId, stack: &UnitStack<'a>) -> Result<(), MovementError> {
        let power = stack.power;
        let unit = stack.unit;
        let count = stack.count;
        let unit_id = unit.id;
        let Some(stacks) = self.layer_mut(layer).get_mut(&territory) else {
            return Err(MovementError::InsufficientUnits {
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
                stacks.replace(i, (&stacks[i] - remaining).map_err(|err| stack_to_movement(territory, unit, err))?);
                remaining = 0;
            }
        }
        if stacks.is_empty() {
            self.layer_mut(layer).remove(&territory);
        }
        if remaining > 0 {
            return Err(MovementError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: count,
                have: count - remaining,
            });
        }
        Ok(())
    }

    pub(crate) fn add_stack(&mut self, destination: TerritoryDef<'a>, stack: UnitStack<'a>) -> Result<(), MovementError> {
        self.add_stack_to_layer(BoardLayer::Default, destination, stack)
    }

    pub(crate) fn add_stack_to_layer(&mut self, layer: BoardLayer, destination: TerritoryDef<'a>, stack: UnitStack<'a>) -> Result<(), MovementError> {
        self.layer_mut(layer).merge(destination, stack)
    }

    pub(crate) fn add_stack_to_airspace(&mut self, destination: TerritoryDef<'a>, stack: UnitStack<'a>) -> Result<(), MovementError> {
        self.add_stack_to_layer(BoardLayer::StructureAirspace, destination, stack)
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
        self.remove_matching_in_layer(layer, territory, stack).map_err(|_| CombatError::BadCasualties)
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
        let Some(stacks) = self.layer_mut(layer).get_mut(&territory_id) else {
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
            self.layer_mut(layer).remove(&territory_id);
        }
        Ok(())
    }

    /// Take `stack` from `from_layer` at `territory` and merge it into `to_layer`.
    pub(crate) fn transfer_board_layer(
        board: &mut BoardPlacements<'a>,
        territory: TerritoryDef<'a>,
        from_layer: BoardLayer,
        to_layer: BoardLayer,
        stack: UnitStack<'a>,
    ) -> Result<(), MovementError> {
        let taken = {
            let from = &mut board[from_layer];
            let Some(stacks) = from.get_mut(&territory.id) else {
                return Err(MovementError::InsufficientUnits {
                    territory: territory.id,
                    unit: stack.unit.id,
                    need: stack.count,
                    have: 0,
                });
            };
            let taken = stacks.take_unit(&stack).map_err(|err| stack_to_movement(territory.id, stack.unit, err))?;
            if stacks.is_empty() {
                from.remove(&territory.id);
            }
            taken
        };
        board[to_layer].merge(territory, taken)
    }

    /// Merge all overlay layers into Default (combat phase exit), then repair sustained damage.
    fn clear_combat_overlays(&mut self) -> Result<(), MovementError> {
        for overlay in BoardLayer::OVERLAYS {
            let overlay_stacks = std::mem::take(self.layer_mut(overlay));
            for (territory, stacks) in overlay_stacks {
                for stack in stacks {
                    self.stacks_mut().merge(territory, stack)?;
                }
            }
        }
        self.repair_sustained_damage();
        Ok(())
    }

    /// Clear damaged markers on all SustainDamage units (end of combat phase).
    fn repair_sustained_damage(&mut self) {
        for layer in BoardLayer::ALL {
            for stacks in self.layer_mut(layer).values_mut() {
                for stack in stacks.iter_mut() {
                    if stack.abilities.sustain_damage == Some(true) {
                        stack.abilities.sustain_damage = Some(false);
                    }
                }
                stacks.consolidate();
            }
        }
    }

    pub(crate) fn take_stack(&mut self, territory: TerritoryId, stack: &UnitStack<'a>) -> Result<(), MovementError> {
        self.take_stack_internal(territory, stack, TakeMode::Generic)
    }

    pub(crate) fn take_stack_for_move(&mut self, territory: TerritoryId, stack: &UnitStack<'a>) -> Result<(), MovementError> {
        self.take_stack_internal(territory, stack, TakeMode::ForMove)
    }

    fn take_stack_internal(&mut self, territory: TerritoryId, stack: &UnitStack<'a>, mode: TakeMode) -> Result<(), MovementError> {
        let unit = stack.unit;
        let unit_id = unit.id;
        let Some(stacks) = self.stacks_mut().get_mut(&territory) else {
            return Err(MovementError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: stack.count,
                have: 0,
            });
        };

        match stacks.take(stack) {
            Ok(taken) => {
                if mode == TakeMode::Generic && taken.abilities.fuel.is_some() {
                    stacks.merge(taken);
                    return Err(MovementError::NonGenericStack);
                }
                // Clients echo board `moved: true` on noncombat orders; reject those stacks
                // even when take identity matches. Aircraft use fuel instead of `moved`.
                if mode == TakeMode::ForMove && taken.moved && !taken.spends_fuel() {
                    stacks.merge(taken);
                    return Err(MovementError::AlreadyMoved { territory, unit: unit_id });
                }
                if stacks.is_empty() {
                    self.stacks_mut().remove(&territory);
                }
                Ok(())
            }
            Err(StackError::Incompatible) => {
                let has_already_moved = !stack.moved
                    && stacks.iter().any(|existing| {
                        existing.abilities.fuel.is_none() && existing.power.id == stack.power.id && existing.unit.id == unit.id && existing.moved
                    });
                if has_already_moved {
                    return Err(MovementError::AlreadyMoved { territory, unit: unit_id });
                }
                Err(MovementError::InsufficientUnits {
                    territory,
                    unit: unit_id,
                    need: stack.count,
                    have: 0,
                })
            }
            Err(StackError::Insufficient { have, need }) => Err(MovementError::InsufficientUnits {
                territory,
                unit: unit_id,
                need,
                have,
            }),
            Err(StackError::CountOverflow) => Err(MovementError::UnitCountOverflow),
        }
    }

    /// Clear spent-movement flags for `power` and merge stacks that only differed by `moved`.
    pub(crate) fn merge_up_moved(&mut self, power: PowerDef<'a>) {
        for stacks in self.stacks_mut().values_mut() {
            stacks.merge_up_for(power);
        }
    }

    /// Reset remaining movement fuel for the active power's aircraft at turn start.
    pub(crate) fn refresh_air_fuel_for_power(&mut self, power: PowerDef<'a>) {
        for stacks in self.stacks_mut().values_mut() {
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
    use super::super::catalog::{PowerId, TerritoryId, UnitId};
    use super::super::stack::UnitStack;
    use super::*;
    use crate::action::{NextPhaseError, TurnPhase};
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

        let east = state.stacks_in(TerritoryId::new(EASTLAND));
        assert_eq!(east.len(), 2);
        assert!(east.iter().any(|s| { s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(INFANTRY) && s.count == 3 }));
        assert!(east.iter().any(|s| { s.power.id == PowerId::new(RED) && s.unit.id == UnitId::new(FIGHTER) && s.count == 1 }));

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
        state.add_stack(narrow_sea, UnitStack::new(blue, destroyer, 1)).unwrap();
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

        state.stacks_mut().remove(&narrow_sea.id);
        assert!(state.is_territory_friendly(narrow_sea, red));
        assert!(state.is_territory_friendly(narrow_sea, blue));

        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        state.add_stack(narrow_sea, UnitStack::new(blue, destroyer, 1)).unwrap();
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
        assert_eq!(state.stacks_in(TerritoryId::new(0)).len(), 1);
        assert_eq!(state.stacks_in(TerritoryId::new(1)).len(), 1);
        assert!(state.stacks_in(TerritoryId::new(0))[0].abilities.fuel.is_none());
        assert!(state.stacks_in(TerritoryId::new(1))[0].abilities.cargo.is_some());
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
        state.add_stack(sea, UnitStack::new(red, battleship, 1).with_sustain_damage(true)).unwrap();
        assert_eq!(state.stacks_in(TerritoryId::new(0)).len(), 2);

        state.repair_sustained_damage();

        let stacks = state.stacks_in(TerritoryId::new(0));
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count, 2);
        assert_eq!(stacks[0].abilities.sustain_damage, Some(false));
    }
}
