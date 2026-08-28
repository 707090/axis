use std::collections::BTreeMap;

use crate::action::{
    AttackOrder, BattleKind, MobilizationAction, MovementError, NextPhaseError, PendingBattle,
    PhaseAction, PurchaseAction, TurnPhase, attacker_combat_decision, casualties, mobilization,
    movement, purchase, resolve_combat, submerge,
};
use crate::catalog::TerritoryId;
use crate::combat::{ActiveBattle, BattleSide, eligible_submerge};
use crate::openapi_gen;
use crate::power::Power;
use crate::ruleset::Ruleset;
use crate::stack::{
    PlacedUnitStacks, StackError, UnitMoves, UnitStack, UnitStacks, with_ability, without_ability,
};
use crate::territory::Territory;
use crate::unit::UnitAbilityName;

fn stack_err(
    ruleset: &Ruleset,
    territory: TerritoryId,
    unit: &crate::unit::Unit,
    err: StackError,
) -> NextPhaseError {
    match err {
        StackError::Insufficient { have, need } => NextPhaseError::InsufficientUnits {
            territory,
            unit: ruleset.unit_id(unit),
            need,
            have,
        },
        StackError::Incompatible | StackError::NonStackable => {
            NextPhaseError::MovementError(MovementError::NonGenericStack)
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState<'a> {
    pub control: Vec<Option<&'a Power>>,
    pub stacks: PlacedUnitStacks<'a>,
    pub ipc: Vec<u16>,
    pub current_power: &'a Power,
    pub phase: TurnPhase,
    pub pending_purchases: UnitStacks<'a>,
    pub rng_seed: u64,
    pub active_battle: Option<ActiveBattle<'a>>,
}

impl<'a> GameState<'a> {
    pub fn from_ruleset(ruleset: &'a Ruleset) -> Self {
        Self::from_ruleset_with_seed(ruleset, 0)
    }

    pub fn from_ruleset_with_seed(ruleset: &'a Ruleset, rng_seed: u64) -> Self {
        let control = ruleset
            .board
            .territories
            .iter()
            .map(|territory| {
                territory
                    .original_owner()
                    .map(|id| ruleset.power(id).expect("validated setup"))
            })
            .collect();
        let ipc: Vec<u16> = ruleset
            .powers
            .iter()
            .map(|power| power.starting_ipc)
            .collect();

        let mut stacks: BTreeMap<TerritoryId, UnitStacks<'a>> = BTreeMap::new();
        for (territory, territory_stacks) in &ruleset.setup {
            let resolved = ruleset
                .resolve_stacks(territory_stacks)
                .expect("validated setup");
            stacks.insert(*territory, resolved);
        }

        Self {
            control,
            stacks: PlacedUnitStacks::from_map(stacks),
            ipc,
            current_power: &ruleset.powers[0],
            phase: TurnPhase::Purchase,
            pending_purchases: UnitStacks::new(),
            rng_seed,
            active_battle: None,
        }
    }

    pub fn owner(&self, territory: TerritoryId) -> Option<&'a Power> {
        self.control.get(territory.as_usize()).copied().flatten()
    }

    pub fn stacks_in(&self, territory: TerritoryId) -> &[UnitStack<'a>] {
        self.stacks
            .get(&territory)
            .map_or(&[], UnitStacks::as_slice)
    }

    /// Stacks in `territory` belonging to `side`, relative to `current_power` as the attacker.
    pub fn stacks_in_side<'b>(
        &'b self,
        territory: TerritoryId,
        side: BattleSide,
        current_power: &'b Power,
    ) -> impl Iterator<Item = &'b UnitStack<'a>> + 'b {
        side.stacks_for_side(self.stacks_in(territory), current_power)
    }

    pub fn ipc_of(&self, ruleset: &Ruleset, power: &Power) -> u16 {
        self.ipc
            .get(ruleset.power_id(power).as_usize())
            .copied()
            .unwrap_or(0u16)
    }

    /// Contested territories for the current power, derived from live stacks.
    pub fn pending_battles(&self) -> Vec<PendingBattle> {
        let mut battles = Vec::new();
        for &territory in self.stacks.keys() {
            if !self.is_contested(territory) {
                continue;
            }
            battles.push(PendingBattle::new(territory, BattleKind::Regular));
        }
        battles
    }

    fn is_contested(&self, territory: TerritoryId) -> bool {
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
            PhaseAction::Purchase(action) => self.attempt_purchase(ruleset, action)?,
            PhaseAction::CombatMove(movement) => self.attempt_combat_move(ruleset, movement)?,
            PhaseAction::ResolveCombat(territory) => {
                self.attempt_resolve_combat(ruleset, territory)?
            }
            PhaseAction::SelectAaaCasualties(casualties) => {
                self.attempt_aaa_casualties(ruleset, &casualties)?
            }
            PhaseAction::SelectAttackerSubmerge(selection) => {
                self.attempt_submerge(ruleset, &selection, BattleSide::Attacker)?
            }
            PhaseAction::SelectDefenderSubmerge(selection) => {
                self.attempt_submerge(ruleset, &selection, BattleSide::Defender)?
            }
            PhaseAction::SelectDefenderFirstStrikeCasualties(casualties) => {
                self.attempt_defender_first_strike_casualties(ruleset, &casualties)?
            }
            PhaseAction::SelectAttackerFirstStrikeCasualties(casualties) => {
                self.attempt_attacker_first_strike_casualties(ruleset, &casualties)?
            }
            PhaseAction::SelectDefenderCasualties(casualties) => {
                self.attempt_defender_casualties(ruleset, &casualties)?
            }
            PhaseAction::AttackerCombatDecision { casualties, order } => {
                self.attempt_attacker_combat_decision(ruleset, &casualties, order)?
            }
            PhaseAction::NoncombatMove(movement) => {
                self.attempt_noncombat_move(ruleset, movement)?
            }
            PhaseAction::Mobilization(action) => self.attempt_mobilization(ruleset, action)?,
        };

        if leaving_mobilization {
            self.merge_up_moved(self.current_power);
            self.current_power = ruleset.next_power_after(self.current_power);
        }
        Ok(())
    }

    /// Resolve an OpenAPI wire action against `ruleset` and apply via [`GameState::next_phase`].
    pub fn play_wire(
        &mut self,
        ruleset: &'a Ruleset,
        wire: &openapi_gen::PhaseAction,
    ) -> Result<(), NextPhaseError> {
        self.next_phase(ruleset, PhaseAction::resolve(ruleset, wire)?)
    }

    fn attempt_purchase(
        &mut self,
        ruleset: &Ruleset,
        action: PurchaseAction<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        purchase::apply(self, ruleset, action)?;
        Ok(TurnPhase::CombatMove)
    }

    fn attempt_combat_move(
        &mut self,
        ruleset: &Ruleset,
        movement: UnitMoves<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        movement::apply_combat_move(self, ruleset, &movement)?;
        if self.pending_battles().is_empty() {
            Ok(TurnPhase::NoncombatMove)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    fn attempt_noncombat_move(
        &mut self,
        ruleset: &Ruleset,
        movement: UnitMoves<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        movement::apply_noncombat_move(self, ruleset, &movement)?;
        Ok(TurnPhase::Mobilization)
    }

    fn attempt_resolve_combat(
        &mut self,
        ruleset: &Ruleset,
        territory: &Territory,
    ) -> Result<TurnPhase, NextPhaseError> {
        resolve_combat::apply(self, ruleset, territory)?;
        if casualties::roll_aaa(self)? {
            Ok(TurnPhase::CombatAaaCasualties)
        } else {
            self.after_aaa(ruleset)
        }
    }

    fn attempt_submerge(
        &mut self,
        ruleset: &Ruleset,
        selection: &[UnitStack<'a>],
        side: BattleSide,
    ) -> Result<TurnPhase, NextPhaseError> {
        submerge::apply(self, ruleset, selection, side)?;
        match side {
            BattleSide::Attacker => self.after_attacker_submerge(ruleset),
            BattleSide::Defender => self.after_defender_submerge(ruleset),
        }
    }

    fn attempt_aaa_casualties(
        &mut self,
        ruleset: &Ruleset,
        casualties: &[UnitStack<'a>],
    ) -> Result<TurnPhase, NextPhaseError> {
        casualties::apply_attacker(self, ruleset, casualties)?;
        self.after_aaa(ruleset)
    }

    fn attempt_defender_first_strike_casualties(
        &mut self,
        ruleset: &Ruleset,
        casualties: &[UnitStack<'a>],
    ) -> Result<TurnPhase, NextPhaseError> {
        casualties::apply_defender(self, ruleset, casualties)?;
        self.after_defender_first_strike_casualties_selected(ruleset)
    }

    fn attempt_attacker_first_strike_casualties(
        &mut self,
        ruleset: &Ruleset,
        casualties: &[UnitStack<'a>],
    ) -> Result<TurnPhase, NextPhaseError> {
        casualties::apply_attacker(self, ruleset, casualties)?;
        self.after_attacker_first_strike_casualties_selected(ruleset)
    }

    fn attempt_defender_casualties(
        &mut self,
        ruleset: &Ruleset,
        casualties: &[UnitStack<'a>],
    ) -> Result<TurnPhase, NextPhaseError> {
        casualties::apply_defender(self, ruleset, casualties)?;
        Ok(TurnPhase::CombatAttackerDecision)
    }

    fn attempt_attacker_combat_decision(
        &mut self,
        ruleset: &Ruleset,
        casualties: &[UnitStack<'a>],
        order: AttackOrder<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        attacker_combat_decision::apply(self, ruleset, casualties, order)?;

        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let attackers_left = self
            .stacks_in_side(battle.territory, BattleSide::Attacker, self.current_power)
            .next()
            .is_some();
        let defenders_left = self
            .stacks_in_side(battle.territory, BattleSide::Defender, self.current_power)
            .next()
            .is_some();

        if !attackers_left || !defenders_left {
            return self.end_battle(ruleset, None);
        }

        match order {
            AttackOrder::Press => {
                attacker_combat_decision::begin_next_round(self)?;
                self.enter_start_of_round(ruleset)
            }
            AttackOrder::Retreat(destination) => {
                self.end_battle(ruleset, Some(ruleset.territory_id(destination)))
            }
        }
    }

    fn attempt_mobilization(
        &mut self,
        ruleset: &Ruleset,
        action: MobilizationAction<'a>,
    ) -> Result<TurnPhase, NextPhaseError> {
        mobilization::apply(self, ruleset, action)?;
        Ok(TurnPhase::Purchase)
    }

    fn enter_start_of_round(&mut self, ruleset: &Ruleset) -> Result<TurnPhase, NextPhaseError> {
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let eligible = eligible_submerge(
            self.stacks_in(battle.territory),
            self.current_power,
            BattleSide::Attacker,
        );
        if !eligible.is_empty() {
            Ok(TurnPhase::CombatAttackerSubmerge)
        } else {
            self.after_attacker_submerge(ruleset)
        }
    }

    fn after_attacker_submerge(&mut self, ruleset: &Ruleset) -> Result<TurnPhase, NextPhaseError> {
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let eligible = eligible_submerge(
            self.stacks_in(battle.territory),
            self.current_power,
            BattleSide::Defender,
        );
        if !eligible.is_empty() {
            Ok(TurnPhase::CombatDefenderSubmerge)
        } else {
            self.after_defender_submerge(ruleset)
        }
    }

    fn after_defender_submerge(&mut self, ruleset: &Ruleset) -> Result<TurnPhase, NextPhaseError> {
        casualties::roll_and_store_hits(self, with_ability(UnitAbilityName::FirstStrike))?;
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        if !battle.attacker_hits.is_empty() {
            Ok(TurnPhase::CombatDefenderFirstStrikeCasualties)
        } else {
            self.after_defender_first_strike_casualties_selected(ruleset)
        }
    }

    fn after_aaa(&mut self, ruleset: &Ruleset) -> Result<TurnPhase, NextPhaseError> {
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let attackers_left = self
            .stacks_in_side(battle.territory, BattleSide::Attacker, self.current_power)
            .next()
            .is_some();
        let defenders_left = self
            .stacks_in_side(battle.territory, BattleSide::Defender, self.current_power)
            .next()
            .is_some();
        if !attackers_left || !defenders_left {
            return self.end_battle(ruleset, None);
        }
        self.enter_start_of_round(ruleset)
    }

    fn after_defender_first_strike_casualties_selected(
        &mut self,
        ruleset: &Ruleset,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            Ok(TurnPhase::CombatAttackerFirstStrikeCasualties)
        } else {
            self.after_attacker_first_strike_casualties_selected(ruleset)
        }
    }

    fn after_attacker_first_strike_casualties_selected(
        &mut self,
        ruleset: &Ruleset,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle = self
            .active_battle
            .as_ref()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let attackers_left = self
            .stacks_in_side(battle.territory, BattleSide::Attacker, self.current_power)
            .next()
            .is_some();
        let defenders_left = self
            .stacks_in_side(battle.territory, BattleSide::Defender, self.current_power)
            .next()
            .is_some();
        if !attackers_left || !defenders_left {
            return self.end_battle(ruleset, None);
        }
        casualties::roll_and_store_hits(self, without_ability(UnitAbilityName::FirstStrike))?;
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
        ruleset: &Ruleset,
        retreat_to: Option<TerritoryId>,
    ) -> Result<TurnPhase, NextPhaseError> {
        let battle = self
            .active_battle
            .take()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let territory = battle.territory;
        let submerged = battle.submerged;

        if let Some(destination) = retreat_to {
            // Only surface (still in-territory) attackers retreat; submerged stay parked.
            attacker_combat_decision::retreat_attackers(self, ruleset, territory, destination)?;
        } else {
            let attackers_left = self
                .stacks_in_side(territory, BattleSide::Attacker, self.current_power)
                .next()
                .is_some();
            let defenders_left = self
                .stacks_in_side(territory, BattleSide::Defender, self.current_power)
                .next()
                .is_some();
            if attackers_left && !defenders_left {
                attacker_combat_decision::capture_territory(self, ruleset, territory)?;
            }
        }

        submerge::restore_submerged(self, territory, submerged)?;

        if self.pending_battles().is_empty() {
            Ok(TurnPhase::NoncombatMove)
        } else {
            Ok(TurnPhase::CombatSelectBattle)
        }
    }

    pub(crate) fn remove_matching(
        &mut self,
        ruleset: &Ruleset,
        territory: TerritoryId,
        stack: &UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        let power = stack.power();
        let unit = stack.unit();
        let count = stack.count();
        let unit_id = ruleset.unit_id(unit);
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
            if !std::ptr::eq(existing.power(), power) || !std::ptr::eq(existing.unit(), unit) {
                i += 1;
                continue;
            }
            let have = existing.count();
            if have <= remaining {
                remaining -= have;
                stacks.remove(i);
            } else {
                stacks.replace(
                    i,
                    (&stacks[i] - remaining)
                        .map_err(|err| stack_err(ruleset, territory, unit, err))?,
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

    pub(crate) fn add_stack(&mut self, destination: TerritoryId, stack: UnitStack<'a>) {
        self.stacks.merge(destination, stack);
    }

    pub(crate) fn take_generic_stack(
        &mut self,
        ruleset: &Ruleset,
        territory: TerritoryId,
        stack: &UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        let power = stack.power();
        let unit = stack.unit();
        let count = stack.count();
        let unit_id = ruleset.unit_id(unit);
        let Some(stacks) = self.stacks.get_mut(&territory) else {
            return Err(NextPhaseError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: count,
                have: 0,
            });
        };

        match stacks.take(stack) {
            Ok(taken) => {
                if !matches!(taken, UnitStack::Generic(_)) {
                    // Restore and report — take should only match generics when requested is generic.
                    stacks.merge(taken);
                    return Err(MovementError::NonGenericStack.into());
                }
                if stacks.is_empty() {
                    self.stacks.remove(&territory);
                }
                Ok(())
            }
            Err(StackError::NonStackable) => Err(MovementError::NonGenericStack.into()),
            Err(StackError::Incompatible) => {
                let has_non_generic = stacks.iter().any(|existing| {
                    !matches!(existing, UnitStack::Generic(_))
                        && std::ptr::eq(existing.power(), power)
                        && std::ptr::eq(existing.unit(), unit)
                });
                if has_non_generic {
                    return Err(MovementError::NonGenericStack.into());
                }
                let has_already_moved = !stack.moved()
                    && stacks.iter().any(|existing| {
                        matches!(existing, UnitStack::Generic(_))
                            && std::ptr::eq(existing.power(), power)
                            && std::ptr::eq(existing.unit(), unit)
                            && existing.moved()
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
                    need: count,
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
    pub(crate) fn merge_up_moved(&mut self, power: &Power) {
        for stacks in self.stacks.values_mut() {
            stacks.merge_up_for(power);
        }
    }

    pub(crate) fn collect_income(&mut self, ruleset: &Ruleset) {
        let mut income = 0u16;
        for (territory_id, territory) in ruleset.board.iter() {
            if self
                .owner(territory_id)
                .map(|owner| std::ptr::eq(owner, self.current_power))
                .unwrap_or(false)
            {
                income += territory.ipc_value();
            }
        }
        if let Some(wallet) = self
            .ipc
            .get_mut(ruleset.power_id(self.current_power).as_usize())
        {
            *wallet = wallet.saturating_add(income);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{
        BattleKind, MovementError, NextPhaseError, PendingBattle, TurnPhase, check_battle_order,
    };
    use crate::catalog::{PowerId, TerritoryId, UnitId};
    use crate::combat::ActiveBattle;
    use crate::dto::stack::{UnitMoveIds, UnitMovesIds, UnitStackIds, UnitStacksIds};
    use crate::power::{Alliance, Power};
    use crate::ruleset::Ruleset;
    use crate::stack::{UnitStack, UnitStacks};
    use crate::territory::{Territory, TerritoryTrait};
    use crate::test_support::{
        combat_move, empty_combat_move, empty_mobilization, empty_noncombat_move, mobilization,
        noncombat_move, press, purchase, resolve_combat, retreat, select_aaa_casualties,
        select_attacker_submerge, select_defender_casualties, select_defender_submerge,
    };
    use crate::unit::{
        CombatStats, HitConstraint, Unit, UnitAbilityName, UnitDomain, ability_named,
    };

    const AXIS: u16 = 0;
    const ALLIES: u16 = 1;
    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const INFANTRY: u16 = 0;
    const FIGHTER: u16 = 1;
    const TRANSPORT: u16 = 2;
    const EASTLAND: u16 = 0;
    const WESTLAND: u16 = 1;
    const NARROW_SEA: u16 = 2;
    const HOME_A: u16 = 0;
    const HOME_B: u16 = 1;

    #[test]
    fn from_example_tiny() {
        let ruleset = Ruleset::example_tiny();
        let state = GameState::from_ruleset(&ruleset);

        assert_eq!(
            ruleset.power_id(state.owner(TerritoryId::new(EASTLAND)).unwrap()),
            PowerId::new(RED)
        );
        assert_eq!(
            ruleset.power_id(state.owner(TerritoryId::new(WESTLAND)).unwrap()),
            PowerId::new(BLUE)
        );
        assert_eq!(state.owner(TerritoryId::new(NARROW_SEA)), None);

        let east = state.stacks_in(TerritoryId::new(EASTLAND));
        assert_eq!(east.len(), 2);
        assert!(east.iter().any(|s| {
            ruleset.power_id(s.power()) == PowerId::new(RED)
                && ruleset.unit_id(s.unit()) == UnitId::new(INFANTRY)
                && s.count() == 3
        }));
        assert!(east.iter().any(|s| {
            ruleset.power_id(s.power()) == PowerId::new(RED)
                && ruleset.unit_id(s.unit()) == UnitId::new(FIGHTER)
                && s.count() == 1
        }));

        let west = state.stacks_in(TerritoryId::new(WESTLAND));
        assert_eq!(west.len(), 1);
        assert_eq!(ruleset.power_id(west[0].power()), PowerId::new(BLUE));
        assert_eq!(ruleset.unit_id(west[0].unit()), UnitId::new(INFANTRY));
        assert_eq!(west[0].count(), 2);
        assert!(matches!(west[0], UnitStack::Generic(_)));

        let sea = state.stacks_in(TerritoryId::new(NARROW_SEA));
        assert_eq!(sea.len(), 1);
        assert_eq!(ruleset.power_id(sea[0].power()), PowerId::new(BLUE));
        assert_eq!(ruleset.unit_id(sea[0].unit()), UnitId::new(TRANSPORT));
        assert_eq!(sea[0].count(), 1);

        assert_eq!(state.ipc_of(&ruleset, &ruleset.powers[RED as usize]), 20);
        assert_eq!(state.ipc_of(&ruleset, &ruleset.powers[BLUE as usize]), 18);
        assert!(std::ptr::eq(
            state.current_power,
            &ruleset.powers[RED as usize]
        ));
        assert_eq!(state.phase, TurnPhase::Purchase);
        assert!(state.pending_purchases.is_empty());
    }

    #[test]
    fn wrong_phase_action_is_rejected() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        let err = state.play_wire(&ruleset, &empty_combat_move()).unwrap_err();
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
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        state
            .play_wire(
                &ruleset,
                &purchase(UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, 2))),
            )
            .unwrap();
        assert_eq!(state.phase, TurnPhase::CombatMove);
        assert_eq!(state.ipc_of(&ruleset, &ruleset.powers[RED as usize]), 14);
        assert_eq!(
            state.pending_purchases,
            UnitStacks::single(UnitStack::new(
                &ruleset.powers[RED as usize],
                &ruleset.units[INFANTRY as usize],
                2,
            ))
        );
    }

    #[test]
    fn full_turn_purchase_skip_moves_mobilize() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);

        state
            .play_wire(
                &ruleset,
                &purchase(UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, 2))),
            )
            .unwrap();
        state.play_wire(&ruleset, &empty_combat_move()).unwrap();
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        state.play_wire(&ruleset, &empty_noncombat_move()).unwrap();
        state
            .play_wire(
                &ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, 2)),
                )])),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Purchase);
        assert!(std::ptr::eq(
            state.current_power,
            &ruleset.powers[BLUE as usize]
        ));
        assert!(state.pending_purchases.is_empty());
        // 20 - 6 + 3 Eastland income
        assert_eq!(state.ipc_of(&ruleset, &ruleset.powers[RED as usize]), 17);

        let east = state.stacks_in(TerritoryId::new(EASTLAND));
        let infantry = east
            .iter()
            .find(|s| {
                ruleset.power_id(s.power()) == PowerId::new(RED)
                    && ruleset.unit_id(s.unit()) == UnitId::new(INFANTRY)
            })
            .expect("red infantry on eastland");
        assert_eq!(infantry.count(), 5);
    }

    #[test]
    fn mobilization_rejects_stacks_not_in_pending() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        state
            .play_wire(
                &ruleset,
                &purchase(UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, 2))),
            )
            .unwrap();
        state.play_wire(&ruleset, &empty_combat_move()).unwrap();
        state.play_wire(&ruleset, &empty_noncombat_move()).unwrap();

        let err = state
            .play_wire(
                &ruleset,
                &mobilization(BTreeMap::from([(
                    TerritoryId::new(EASTLAND),
                    UnitStacksIds::single(UnitStackIds::new(BLUE, INFANTRY, 2)),
                )])),
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::PurchaseMismatch);
    }

    #[test]
    fn purchase_rejects_foreign_power_stacks() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        let err = state
            .play_wire(
                &ruleset,
                &purchase(UnitStacksIds::single(UnitStackIds::new(BLUE, INFANTRY, 2))),
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::ForeignPlacement);
    }

    #[test]
    fn purchase_rejects_carrier_with_cargo() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        let err = state
            .play_wire(
                &ruleset,
                &purchase(UnitStacksIds::single(UnitStackIds::carrier(
                    RED,
                    TRANSPORT,
                    UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, 1)),
                ))),
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::NonEmptyCargo);
    }

    fn two_land_ruleset() -> Ruleset {
        Ruleset::from_catalogs(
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
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, UnitStackIds::new(RED, INFANTRY, 3))],
        )
        .expect("two-land ruleset")
    }

    #[test]
    fn combat_move_along_path_relocates_units() {
        let ruleset = two_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &ruleset,
                &combat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_B],
                    UnitStackIds::new(RED, INFANTRY, 2),
                )])),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        let a = state.stacks_in(TerritoryId::new(HOME_A));
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].count(), 1);
        assert!(!a[0].moved());
        let b = state.stacks_in(TerritoryId::new(HOME_B));
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].count(), 2);
        assert!(b[0].moved());
        assert_eq!(ruleset.power_id(b[0].power()), PowerId::new(RED));
    }

    #[test]
    fn noncombat_rejects_already_moved_stacks() {
        let ruleset = two_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                &ruleset,
                &combat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_B],
                    UnitStackIds::new(RED, INFANTRY, 2),
                )])),
            )
            .unwrap();

        let err = state
            .play_wire(
                &ruleset,
                &noncombat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [HOME_B, HOME_A],
                    UnitStackIds::new(RED, INFANTRY, 1),
                )])),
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
        let ruleset = two_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;
        state
            .play_wire(
                &ruleset,
                &combat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_B],
                    UnitStackIds::new(RED, INFANTRY, 2),
                )])),
            )
            .unwrap();

        state
            .play_wire(
                &ruleset,
                &noncombat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_B],
                    UnitStackIds::new(RED, INFANTRY, 1),
                )])),
            )
            .unwrap();

        let a = state.stacks_in(TerritoryId::new(HOME_A));
        assert!(a.is_empty());
        let b = state.stacks_in(TerritoryId::new(HOME_B));
        // 2 combat-moved + 1 noncombat-moved share moved=true → one stack of 3
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].count(), 3);
        assert!(b[0].moved());
    }

    #[test]
    fn retreated_attackers_stay_split_from_unmoved_until_merge_up() {
        let ruleset = two_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        let red = &ruleset.powers[RED as usize];
        let infantry = &ruleset.units[INFANTRY as usize];
        let home_a = TerritoryId::new(HOME_A);

        // Simulate: 2 attacked and retreated (moved), 1 never left (unmoved).
        state.stacks.insert(
            home_a,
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
                &ruleset,
                &noncombat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_B],
                    UnitStackIds::new(RED, INFANTRY, 1),
                )])),
            )
            .unwrap();
        assert_eq!(state.phase, TurnPhase::Mobilization);
        assert!(state.stacks_in(home_a).iter().all(|s| s.moved()));
        assert_eq!(
            state
                .stacks_in(home_a)
                .iter()
                .map(|s| s.count())
                .sum::<u16>(),
            2
        );

        // Remaining retreated units cannot move again (already spent).
        state.phase = TurnPhase::NoncombatMove;
        let err = state
            .play_wire(
                &ruleset,
                &noncombat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_B],
                    UnitStackIds::new(RED, INFANTRY, 1),
                )])),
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
            home_a,
            UnitStacks::from_vec(vec![
                UnitStack::new(red, infantry, 1),
                UnitStack::new(red, infantry, 2).with_moved(true),
            ]),
        );
        state.phase = TurnPhase::Mobilization;
        state.play_wire(&ruleset, &empty_mobilization()).unwrap();

        let stacks = state.stacks_in(home_a);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 3);
        assert!(!stacks[0].moved());
    }

    #[test]
    fn rejects_non_adjacent_path() {
        let ruleset = two_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &ruleset,
                &noncombat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_A],
                    UnitStackIds::new(RED, INFANTRY, 1),
                )])),
            )
            .unwrap_err();
        assert!(matches!(
            err,
            NextPhaseError::MovementError(MovementError::NotAdjacent { .. })
        ));
    }

    #[test]
    fn rejects_path_exceeding_movement() {
        let ruleset = Ruleset::from_catalogs(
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
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, UnitStackIds::new(RED, INFANTRY, 1))],
        )
        .expect("long path");
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;

        let err = state
            .play_wire(
                &ruleset,
                &combat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [0u16, 1u16, 2u16],
                    UnitStackIds::new(RED, INFANTRY, 1),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::ExceedsMovement {
                unit_move: UnitMoveIds::new(
                    [0u16, 1u16, 2u16],
                    UnitStackIds::new(RED, INFANTRY, 1),
                ),
                movement_limit: 1,
            })
        );
    }

    #[test]
    fn rejects_move_through_enemy_territory() {
        let ruleset = Ruleset::from_catalogs(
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
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, UnitStackIds::new(RED, INFANTRY, 1))],
        )
        .expect("enemy-on-path ruleset");
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &ruleset,
                &noncombat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [0u16, 1u16, 2u16],
                    UnitStackIds::new(RED, INFANTRY, 1),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NotAllyControlled(TerritoryId::new(1)))
        );
    }

    #[test]
    fn allows_move_through_co_allied_territory() {
        let ruleset = Ruleset::from_catalogs(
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
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![(0u16, UnitStackIds::new(RED, INFANTRY, 1))],
        )
        .expect("co-allied-path ruleset");
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::NoncombatMove;

        state
            .play_wire(
                &ruleset,
                &noncombat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [0u16, 1u16, 2u16],
                    UnitStackIds::new(RED, INFANTRY, 1),
                )])),
            )
            .unwrap();

        assert!(state.stacks_in(TerritoryId::new(0)).is_empty());
        assert_eq!(state.stacks_in(TerritoryId::new(2))[0].count(), 1);
    }

    #[test]
    fn rejects_noncombat_into_enemy_territory() {
        let ruleset = Ruleset::from_catalogs(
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
            vec![(HOME_A, HOME_B)],
            vec![(HOME_A, UnitStackIds::new(RED, INFANTRY, 1))],
        )
        .expect("enemy-destination ruleset");
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &ruleset,
                &noncombat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_B],
                    UnitStackIds::new(RED, INFANTRY, 1),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::NotAllyControlled(TerritoryId::new(
                HOME_B
            )))
        );
    }

    #[test]
    fn rejects_noncombat_through_sea_zone_with_hostile_surface_warships() {
        const TRANSPORT_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let ruleset = Ruleset::from_catalogs(
            "blocked-sea-path",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Transport",
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [],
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
            vec![(0u16, 1u16), (1u16, 2u16)],
            vec![
                (0u16, UnitStackIds::new(RED, TRANSPORT_UNIT, 1)),
                (1u16, UnitStackIds::new(BLUE, DESTROYER_UNIT, 1)),
            ],
        )
        .expect("blocked-sea-path ruleset");
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_wire(
                &ruleset,
                &noncombat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [0u16, 1u16, 2u16],
                    UnitStackIds::new(RED, TRANSPORT_UNIT, 1),
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::MovementError(MovementError::HostileSurfaceWarships(TerritoryId::new(
                1
            )))
        );
    }

    #[test]
    fn allows_combat_move_into_sea_zone_with_hostile_surface_warships() {
        const TRANSPORT_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let ruleset = Ruleset::from_catalogs(
            "combat-into-contested-sea",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Transport",
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [],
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
            vec![(0u16, 1u16)],
            vec![
                (0u16, UnitStackIds::new(RED, TRANSPORT_UNIT, 1)),
                (1u16, UnitStackIds::new(BLUE, DESTROYER_UNIT, 1)),
            ],
        )
        .expect("combat-into-contested-sea ruleset");
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &ruleset,
                &combat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [0u16, 1u16],
                    UnitStackIds::new(RED, TRANSPORT_UNIT, 1),
                )])),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(),
            vec![PendingBattle::new(TerritoryId::new(1), BattleKind::Regular)]
        );
    }

    #[test]
    fn allows_submarine_combat_escape_from_contested_sea_zone() {
        const SUBMARINE_UNIT: u16 = 0;
        const DESTROYER_UNIT: u16 = 1;
        let ruleset = Ruleset::from_catalogs(
            "sub-escape",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "Submarine",
                    UnitDomain::Sea,
                    CombatStats::new(2, 1, 2, 6),
                    HitConstraint::Any,
                    [ability_named(UnitAbilityName::Submersible)],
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
            vec![(0u16, 1u16)],
            vec![
                (0u16, UnitStackIds::new(RED, SUBMARINE_UNIT, 1)),
                (0u16, UnitStackIds::new(BLUE, DESTROYER_UNIT, 1)),
            ],
        )
        .expect("sub-escape ruleset");
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_wire(
                &ruleset,
                &combat_move(UnitMovesIds::new(vec![UnitMoveIds::new(
                    [0u16, 1u16],
                    UnitStackIds::new(RED, SUBMARINE_UNIT, 1),
                )])),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        assert!(
            state
                .stacks_in(TerritoryId::new(0))
                .iter()
                .all(|s| ruleset.power_id(s.power()) != PowerId::new(RED))
        );
        assert_eq!(state.stacks_in(TerritoryId::new(1))[0].count(), 1);
    }

    #[test]
    fn keeps_generic_and_carrier_stacks_distinct() {
        let ruleset = Ruleset::from_catalogs(
            "special",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 10)],
            vec![Unit::new(
                "Infantry",
                UnitDomain::Land,
                CombatStats::new(1, 2, 1, 3),
                HitConstraint::Any,
                [],
            )],
            vec![Territory::land("Home", 1, RED)],
            Vec::<(u16, u16)>::new(),
            vec![
                (0u16, UnitStackIds::new(RED, INFANTRY, 2)),
                (
                    0u16,
                    UnitStackIds::carrier(RED, INFANTRY, UnitStacksIds::new()),
                ),
            ],
        )
        .expect("carrier cargo stacks are distinct from generic stacks");

        let state = GameState::from_ruleset(&ruleset);
        let stacks = state.stacks_in(TerritoryId::new(0));
        assert_eq!(stacks.len(), 2);
    }

    #[test]
    fn keeps_duplicate_carrier_stacks_distinct() {
        let ruleset = Ruleset::from_catalogs(
            "carriers",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 10)],
            vec![Unit::new(
                "Transport",
                UnitDomain::Sea,
                CombatStats::new(0, 0, 2, 7),
                HitConstraint::Any,
                [],
            )],
            vec![Territory::sea("Ocean")],
            Vec::<(u16, u16)>::new(),
            vec![
                (
                    0u16,
                    UnitStackIds::carrier(RED, INFANTRY, UnitStacksIds::new()),
                ),
                (
                    0u16,
                    UnitStackIds::carrier(RED, INFANTRY, UnitStacksIds::new()),
                ),
            ],
        )
        .expect("each carrier keeps its own cargo slot");

        let state = GameState::from_ruleset(&ruleset);
        let stacks = state.stacks_in(TerritoryId::new(0));
        assert_eq!(stacks.len(), 2);
        assert!(stacks.iter().all(|s| matches!(s, UnitStack::Carrier(_))));
        assert!(stacks.iter().all(|s| s.count() == 1));
    }

    #[test]
    fn submerge_moves_units_to_battle_zone_and_restores_them() {
        const SUB: u16 = 0;
        const SEA: u16 = 0;
        const SHORE: u16 = 1;

        let ruleset = Ruleset::from_catalogs(
            "submerge",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![Unit::new(
                "Submarine",
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [ability_named(UnitAbilityName::Submersible)],
            )],
            vec![Territory::sea("Sea Zone"), Territory::land("Shore", 1, RED)],
            vec![(SEA, SHORE)],
            vec![
                (SEA, UnitStackIds::new(RED, SUB, 2)),
                (SEA, UnitStackIds::new(BLUE, SUB, 1)),
            ],
        )
        .expect("sea battle with subs");

        let mut state = GameState::from_ruleset_with_seed(&ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(&ruleset, &resolve_combat(TerritoryId::new(SEA)))
            .unwrap();
        assert_eq!(state.phase, TurnPhase::CombatAttackerSubmerge);

        state
            .play_wire(
                &ruleset,
                &select_attacker_submerge(UnitStacksIds::single(UnitStackIds::new(RED, SUB, 2))),
            )
            .unwrap();
        assert!(
            state
                .stacks_in(TerritoryId::new(SEA))
                .iter()
                .all(|s| ruleset.power_id(s.power()) != PowerId::new(RED))
        );
        assert_eq!(
            state
                .active_battle
                .as_ref()
                .unwrap()
                .submerged
                .iter()
                .map(|s| s.count())
                .sum::<u16>(),
            2
        );

        state
            .play_wire(
                &ruleset,
                &select_defender_submerge(UnitStacksIds::single(UnitStackIds::new(BLUE, SUB, 1))),
            )
            .unwrap();

        assert!(state.active_battle.is_none());
        let red_total: u16 = state
            .stacks_in(TerritoryId::new(SEA))
            .iter()
            .filter(|s| ruleset.power_id(s.power()) == PowerId::new(RED))
            .map(|s| s.count())
            .sum();
        let blue_total: u16 = state
            .stacks_in(TerritoryId::new(SEA))
            .iter()
            .filter(|s| ruleset.power_id(s.power()) == PowerId::new(BLUE))
            .map(|s| s.count())
            .sum();
        assert_eq!(red_total, 2);
        assert_eq!(blue_total, 1);
    }

    fn contested_land_ruleset() -> Ruleset {
        Ruleset::from_catalogs(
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
            vec![(HOME_A, HOME_B)],
            vec![
                (HOME_A, UnitStackIds::new(RED, INFANTRY, 2)),
                (HOME_A, UnitStackIds::new(BLUE, INFANTRY, 1)),
            ],
        )
        .expect("contested land ruleset")
    }

    #[test]
    fn empty_combat_move_skips_to_noncombat_when_uncontested() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;
        state.play_wire(&ruleset, &empty_combat_move()).unwrap();
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        assert!(state.pending_battles().is_empty());
    }

    #[test]
    fn combat_move_enters_select_battle_when_contested() {
        let ruleset = contested_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;

        state.play_wire(&ruleset, &empty_combat_move()).unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(),
            vec![PendingBattle::new(HOME_A, BattleKind::Regular)]
        );
    }

    #[test]
    fn resolve_combat_enters_attacker_decision_when_no_first_strike() {
        let ruleset = contested_land_ruleset();
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 1);
        state.phase = TurnPhase::CombatSelectBattle;

        state
            .play_wire(&ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
            .unwrap();

        // Infantry has no FirstStrike; with seed 1 general combat may or may not score hits.
        assert!(
            state.phase == TurnPhase::CombatDefenderCasualties
                || state.phase == TurnPhase::CombatAttackerDecision
        );
        assert!(state.active_battle.is_some());
        assert_eq!(
            state.active_battle.as_ref().unwrap().territory,
            TerritoryId::new(HOME_A)
        );
    }

    #[test]
    fn aaa_fires_immediately_on_resolve_and_requires_air_casualties() {
        const AAA: u16 = 0;
        const FIGHTER: u16 = 1;
        const INFANTRY: u16 = 2;
        const LAND: u16 = 0;

        let ruleset = Ruleset::from_catalogs(
            "aaa",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "AAA",
                    UnitDomain::Land,
                    CombatStats::new(0, 1, 1, 5),
                    HitConstraint::Air,
                    [ability_named(UnitAbilityName::AntiAircraft)],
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
            Vec::<(u16, u16)>::new(),
            vec![
                (LAND, UnitStackIds::new(RED, FIGHTER, 2)),
                (LAND, UnitStackIds::new(RED, INFANTRY, 1)),
                (LAND, UnitStackIds::new(BLUE, AAA, 1)),
                (LAND, UnitStackIds::new(BLUE, INFANTRY, 1)),
            ],
        )
        .expect("aaa ruleset");

        // AAA hits on 1. Seed 0: two dice (1 gun × up to 3, capped by 2 air) → rolls 1, 6 → 1 hit.
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(&ruleset, &resolve_combat(TerritoryId::new(LAND)))
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatAaaCasualties);
        assert_eq!(
            state.active_battle.as_ref().unwrap().defender_hits.total(),
            1
        );

        let err = state
            .play_wire(
                &ruleset,
                &select_aaa_casualties(UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, 1))),
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::BadCasualties);

        state
            .play_wire(
                &ruleset,
                &select_aaa_casualties(UnitStacksIds::single(UnitStackIds::new(RED, FIGHTER, 1))),
            )
            .unwrap();

        let fighters: u16 = state
            .stacks_in(TerritoryId::new(LAND))
            .iter()
            .filter(|s| ruleset.unit_id(s.unit()) == UnitId::new(FIGHTER))
            .map(|s| s.count())
            .sum();
        assert_eq!(fighters, 1);
        assert!(state.active_battle.is_some() || state.phase == TurnPhase::NoncombatMove);
    }

    #[test]
    fn aaa_skipped_on_later_rounds() {
        const AAA: u16 = 0;
        const FIGHTER: u16 = 1;
        const LAND: u16 = 0;

        let ruleset = Ruleset::from_catalogs(
            "aaa-round2",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new(
                    "AAA",
                    UnitDomain::Land,
                    CombatStats::new(0, 1, 1, 5),
                    HitConstraint::Air,
                    [ability_named(UnitAbilityName::AntiAircraft)],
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
            Vec::<(u16, u16)>::new(),
            vec![
                (LAND, UnitStackIds::new(RED, FIGHTER, 3)),
                (LAND, UnitStackIds::new(BLUE, AAA, 1)),
            ],
        )
        .expect("aaa round2 ruleset");

        let mut state = GameState::from_ruleset_with_seed(&ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(&ruleset, &resolve_combat(TerritoryId::new(LAND)))
            .unwrap();

        // Round 1: AAA may or may not hit (defense 1). Clear into general decision then press.
        if state.phase == TurnPhase::CombatAaaCasualties {
            let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
            state
                .play_wire(
                    &ruleset,
                    &select_aaa_casualties(UnitStacksIds::single(UnitStackIds::new(
                        RED, FIGHTER, hits,
                    ))),
                )
                .unwrap();
        }
        // Advance through empty first-strike / general until decision, then press.
        while state.active_battle.is_some() {
            match state.phase {
                TurnPhase::CombatDefenderCasualties => {
                    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                    state
                        .play_wire(
                            &ruleset,
                            &select_defender_casualties(if hits > 0 {
                                UnitStacksIds::single(UnitStackIds::new(BLUE, AAA, hits))
                            } else {
                                UnitStacksIds::new()
                            }),
                        )
                        .unwrap();
                }
                TurnPhase::CombatAttackerDecision => {
                    let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                    state
                        .play_wire(
                            &ruleset,
                            &press(if hits > 0 {
                                UnitStacksIds::single(UnitStackIds::new(RED, FIGHTER, hits))
                            } else {
                                UnitStacksIds::new()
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
        let ruleset = contested_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatSelectBattle;

        let err = state
            .play_wire(&ruleset, &resolve_combat(TerritoryId::new(HOME_B)))
            .unwrap_err();
        assert_eq!(err, NextPhaseError::NotContested(TerritoryId::new(HOME_B)));
    }

    #[test]
    fn resolve_combat_rejects_wrong_phase_while_in_battle() {
        let ruleset = contested_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatAttackerDecision;
        state.active_battle = Some(ActiveBattle::new(TerritoryId::new(HOME_A)));

        let err = state
            .play_wire(&ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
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
        let ruleset = Ruleset::from_catalogs(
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
            vec![(HOME_A, HOME_B)],
            vec![
                (HOME_A, UnitStackIds::new(RED, INFANTRY, 1)),
                (HOME_A, UnitStackIds::new(BLUE, INFANTRY, 1)),
            ],
        )
        .expect("cap ruleset");

        // Seed chosen so attacker always hits and defender never does in general (attack 6).
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(&ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
            .unwrap();

        // Force a decisive general round by clearing to attacker decision with known hits.
        // Walk the pipeline: no FS on infantry → general roll.
        loop {
            match state.phase {
                TurnPhase::CombatDefenderCasualties => {
                    let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                    let casualties = if hits > 0 {
                        UnitStacksIds::single(UnitStackIds::new(BLUE, INFANTRY, hits))
                    } else {
                        UnitStacksIds::new()
                    };
                    state
                        .play_wire(&ruleset, &select_defender_casualties(casualties))
                        .unwrap();
                }
                TurnPhase::CombatAttackerDecision => {
                    let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                    let casualties = if hits > 0 {
                        UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, hits))
                    } else {
                        UnitStacksIds::new()
                    };
                    state.play_wire(&ruleset, &press(casualties)).unwrap();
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
            ruleset.power_id(state.owner(TerritoryId::new(HOME_A)).unwrap()),
            PowerId::new(RED)
        );
        assert_eq!(state.ipc_of(&ruleset, &ruleset.powers[BLUE as usize]), 0);
        assert!(state.ipc_of(&ruleset, &ruleset.powers[RED as usize]) >= 35); // 20 + 15 stolen
    }

    #[test]
    fn retreat_moves_attackers_to_adjacent_territory() {
        let ruleset = contested_land_ruleset();
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 99);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_wire(&ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
            .unwrap();

        // Skip to attacker decision with empty hits if needed.
        if state.phase == TurnPhase::CombatDefenderCasualties {
            let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
            state
                .play_wire(
                    &ruleset,
                    &select_defender_casualties(UnitStacksIds::single(UnitStackIds::new(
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
            .filter(|s| ruleset.power_id(s.power()) == PowerId::new(BLUE))
            .map(|s| s.count())
            .sum();
        if blue_left == 0 {
            return;
        }
        state
            .play_wire(
                &ruleset,
                &retreat(
                    if def_hits > 0 {
                        UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, def_hits))
                    } else {
                        UnitStacksIds::new()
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
            .filter(|s| ruleset.power_id(s.power()) == PowerId::new(RED))
            .map(|s| s.count())
            .sum();
        assert!(red_in_b > 0);
    }

    #[test]
    fn seeded_combat_path_is_deterministic() {
        fn run_combat(ruleset: &Ruleset, seed: u64) -> GameState<'_> {
            let mut state = GameState::from_ruleset_with_seed(ruleset, seed);
            state.phase = TurnPhase::CombatSelectBattle;
            state
                .play_wire(&ruleset, &resolve_combat(TerritoryId::new(HOME_A)))
                .unwrap();
            while state.active_battle.is_some() {
                match state.phase {
                    TurnPhase::CombatDefenderCasualties => {
                        let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                        state
                            .play_wire(
                                &ruleset,
                                &select_defender_casualties(UnitStacksIds::single(
                                    UnitStackIds::new(BLUE, INFANTRY, hits),
                                )),
                            )
                            .unwrap();
                    }
                    TurnPhase::CombatAttackerDecision => {
                        let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                        state
                            .play_wire(
                                &ruleset,
                                &press(if hits > 0 {
                                    UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, hits))
                                } else {
                                    UnitStacksIds::new()
                                }),
                            )
                            .unwrap();
                    }
                    other => panic!("unexpected phase {other:?}"),
                }
            }
            state
        }

        let ruleset = contested_land_ruleset();
        let a = run_combat(&ruleset, 42);
        let b = run_combat(&ruleset, 42);
        assert_eq!(a.stacks, b.stacks);
        assert_eq!(a.control, b.control);
        assert_eq!(a.rng_seed, b.rng_seed);
        assert_eq!(a.ipc, b.ipc);
    }
}
