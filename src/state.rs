use std::collections::BTreeMap;

use crate::combat::{
    aaa_can_fire, roll_aaa, ActiveBattle, eligible_attacker_submerge, eligible_defender_submerge,
    BattleSide, roll_side, side_has_participating, validate_attacker_casualties,
    validate_attacker_submerge, validate_defender_casualties, validate_defender_submerge,
};
use crate::ids::{TerritoryId, UnitId};
use crate::power::Power;
use crate::ruleset::Ruleset;
use crate::setup::{
    from_power, not_in_alliance_with, StackError, UnitStack, UnitStacks, with_ability,
    without_ability,
};
use crate::territory::{TerritoryKind, TerritoryTrait};
use crate::turn::{
    AttackOrder, BattleKind, MobilizationAction, NextPhaseError, PendingBattle, PhaseAction,
    PhaseActionIds, PurchaseAction, TurnPhase, UnitMoveIds, UnitMovement, check_battle_order,
};
use crate::unit::{Unit, UnitAbility, UnitDomain};

fn stack_kind<'a>(stack: &UnitStack<'a>) -> u8 {
    match stack {
        UnitStack::Generic(_) => 0,
        UnitStack::Carrier(_) => 1,
        UnitStack::Aircraft(_) => 2,
    }
}

fn unit_move_ids(ruleset: &Ruleset, unit_move: &crate::turn::UnitMove<'_>) -> UnitMoveIds {
    UnitMoveIds {
        path: unit_move
            .path
            .iter()
            .map(|territory| ruleset.territory_id(territory))
            .collect(),
        unit: ruleset.unit_id(unit_move.unit),
        count: unit_move.count,
    }
}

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
        StackError::Incompatible | StackError::NonStackable => NextPhaseError::NonGenericStack,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState<'a> {
    pub control: Vec<Option<&'a Power>>,
    pub stacks: BTreeMap<TerritoryId, UnitStacks<'a>>,
    pub ipc: Vec<u16>,
    pub current_power: &'a Power,
    pub phase: TurnPhase,
    pub pending_purchases: Vec<(&'a crate::unit::Unit, u16)>,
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

        let mut merged: BTreeMap<(TerritoryId, *const Power, *const Unit, u8), UnitStack<'a>> =
            BTreeMap::new();
        let mut stacks: BTreeMap<TerritoryId, UnitStacks<'a>> = BTreeMap::new();
        for (territory, territory_stacks) in &ruleset.setup.stacks {
            let resolved = ruleset
                .resolve_stacks(territory_stacks)
                .expect("validated setup");
            for stack in resolved {
                if matches!(stack, UnitStack::Carrier(_)) {
                    stacks.entry(*territory).or_default().push(stack);
                    continue;
                }
                let key = (
                    *territory,
                    stack.power(),
                    stack.unit(),
                    stack_kind(&stack),
                );
                merged
                    .entry((
                        key.0,
                        key.1 as *const Power,
                        key.2 as *const Unit,
                        key.3,
                    ))
                    .and_modify(|existing| {
                        *existing = (&*existing + &stack)
                            .expect("merge key guarantees compatible stacks");
                    })
                    .or_insert(stack);
            }
        }
        for ((territory, _, _, _), stack) in merged {
            stacks.entry(territory).or_default().push(stack);
        }

        Self {
            control,
            stacks,
            ipc,
            current_power: &ruleset.powers[0],
            phase: TurnPhase::Purchase,
            pending_purchases: Vec::new(),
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

    pub fn ipc_of(&self, ruleset: &Ruleset, power: &Power) -> u16 {
        self.ipc
            .get(ruleset.power_id(power).as_usize())
            .copied()
            .unwrap_or(0u16)
    }

    pub fn is_hostile(&self, a: &Power, b: &Power) -> bool {
        a.alliance != b.alliance
    }

    /// Contested territories for the current power, derived from live stacks.
    pub fn pending_battles(
        &self,
        ruleset: &Ruleset,
    ) -> Result<Vec<PendingBattle>, NextPhaseError> {
        let mut battles = Vec::new();
        for (territory, _) in ruleset.board.iter() {
            if !self.is_contested(ruleset, self.current_power, territory)? {
                continue;
            }
            battles.push(PendingBattle::new(territory, BattleKind::Regular));
        }
        Ok(battles)
    }

    fn is_contested(
        &self,
        _ruleset: &Ruleset,
        current: &Power,
        territory: TerritoryId,
    ) -> Result<bool, NextPhaseError> {
        let mut has_friendly = false;
        let mut has_hostile = false;
        for stack in self.stacks_in(territory) {
            if std::ptr::eq(stack.power(), current) {
                has_friendly = true;
            } else if self.is_hostile(current, stack.power()) {
                has_hostile = true;
            }
        }
        Ok(has_friendly && has_hostile)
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

        match action {
            PhaseAction::Purchase(action) => {
                self.apply_purchase(ruleset, action)?;
                self.phase = TurnPhase::CombatMove;
            }
            PhaseAction::CombatMove(movement) => {
                self.apply_movement(ruleset, &movement)?;
                if self.pending_battles(ruleset)?.is_empty() {
                    self.phase = TurnPhase::NoncombatMove;
                } else {
                    self.phase = TurnPhase::CombatSelectBattle;
                }
            }
            PhaseAction::ResolveCombat(territory) => {
                let territory_id = ruleset.territory_id(territory);
                let pending = self.pending_battles(ruleset)?;
                let chosen = pending
                    .iter()
                    .find(|battle| battle.territory == territory_id)
                    .copied()
                    .ok_or(NextPhaseError::NotContested(territory_id))?;
                check_battle_order(&pending, &chosen)?;
                self.active_battle = Some(ActiveBattle::new(territory_id));
                self.enter_start_of_round(ruleset)?;
            }
            PhaseAction::SelectAttackerSubmerge(selection) => {
                self.apply_attacker_submerge(ruleset, &selection)?;
                self.after_attacker_submerge(ruleset)?;
            }
            PhaseAction::SelectDefenderSubmerge(selection) => {
                self.apply_defender_submerge(ruleset, &selection)?;
                self.after_defender_submerge(ruleset)?;
            }
            PhaseAction::SelectAaaCasualties(casualties) => {
                self.apply_attacker_casualties(ruleset, &casualties)?;
                self.after_aaa(ruleset)?;
            }
            PhaseAction::SelectDefenderFirstStrikeCasualties(casualties) => {
                self.apply_defender_casualties(ruleset, &casualties)?;
                self.after_defender_first_strike(ruleset)?;
            }
            PhaseAction::SelectAttackerFirstStrikeCasualties(casualties) => {
                self.apply_attacker_casualties(ruleset, &casualties)?;
                self.after_attacker_first_strike(ruleset)?;
            }
            PhaseAction::SelectDefenderCasualties(casualties) => {
                self.apply_defender_casualties(ruleset, &casualties)?;
                self.phase = TurnPhase::CombatAttackerDecision;
            }
            PhaseAction::AttackerCombatDecision { casualties, order } => {
                self.apply_attacker_decision(ruleset, &casualties, order)?;
            }
            PhaseAction::NoncombatMove(movement) => {
                self.apply_movement(ruleset, &movement)?;
                self.phase = TurnPhase::Mobilization;
            }
            PhaseAction::Mobilization(action) => {
                self.apply_mobilization(ruleset, action)?;
                self.phase = TurnPhase::Purchase;
            }
        }

        if leaving_mobilization {
            let next =
                (ruleset.power_id(self.current_power).as_usize() + 1) % ruleset.powers.len();
            self.current_power = &ruleset.powers[next];
        }
        Ok(())
    }

    /// Resolve wire/action ids against `ruleset` and apply via [`GameState::next_phase`].
    pub fn play_ids(
        &mut self,
        ruleset: &'a Ruleset,
        ids: PhaseActionIds,
    ) -> Result<(), NextPhaseError> {
        self.next_phase(ruleset, PhaseAction::resolve(ruleset, &ids)?)
    }

    fn enter_start_of_round(&mut self, ruleset: &Ruleset) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let eligible = eligible_attacker_submerge(
            ruleset,
            self.stacks_in(battle.territory),
            self.current_power,
        )?;
        if eligible.values().any(|&c| c > 0) {
            self.phase = TurnPhase::CombatAttackerSubmerge;
        } else {
            self.after_attacker_submerge(ruleset)?;
        }
        Ok(())
    }

    fn after_attacker_submerge(&mut self, ruleset: &Ruleset) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let eligible = eligible_defender_submerge(
            ruleset,
            self.stacks_in(battle.territory),
            self.current_power,
        )?;
        if eligible.values().any(|&c| c > 0) {
            self.phase = TurnPhase::CombatDefenderSubmerge;
        } else {
            self.after_defender_submerge(ruleset)?;
        }
        Ok(())
    }

    fn after_defender_submerge(&mut self, ruleset: &Ruleset) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let stacks = self.stacks_in(battle.territory);
        if aaa_can_fire(stacks, self.current_power, battle.round) {
            self.roll_aaa_and_advance(ruleset)?;
        } else {
            self.roll_first_strike_and_advance(ruleset)?;
        }
        Ok(())
    }

    fn roll_aaa_and_advance(&mut self, ruleset: &Ruleset) -> Result<(), NextPhaseError> {
        let battle = self
            .active_battle
            .clone()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let territory = battle.territory;
        let attacker = self.current_power;
        let empty: &[UnitStack<'a>] = &[];
        let stacks = self
            .stacks
            .get(&territory)
            .map(|s| s.as_slice())
            .unwrap_or(empty);
        let hits = roll_aaa(stacks, &mut self.rng_seed, attacker);
        let battle = self
            .active_battle
            .as_mut()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        battle.defender_hits = hits;
        if !battle.defender_hits.is_empty() {
            self.phase = TurnPhase::CombatAaaCasualties;
        } else {
            self.after_aaa(ruleset)?;
        }
        Ok(())
    }

    fn after_aaa(&mut self, ruleset: &Ruleset) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let attackers_left = side_has_participating(
            self.stacks_in(battle.territory),
            BattleSide::Attacker,
            self.current_power,
        );
        let defenders_left = side_has_participating(
            self.stacks_in(battle.territory),
            BattleSide::Defender,
            self.current_power,
        );
        if !attackers_left || !defenders_left {
            self.end_battle(ruleset, None)?;
            return Ok(());
        }
        self.roll_first_strike_and_advance(ruleset)
    }

    fn apply_attacker_submerge(
        &mut self,
        ruleset: &Ruleset,
        selection: &[UnitStack<'a>],
    ) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let territory = battle.territory;
        let eligible = eligible_attacker_submerge(
            ruleset,
            self.stacks_in(territory),
            self.current_power,
        )?;
        validate_attacker_submerge(ruleset, &eligible, selection, self.current_power)?;
        for stack in selection {
            self.move_stack_to_submerged(ruleset, territory, stack.clone())?;
        }
        Ok(())
    }

    fn apply_defender_submerge(
        &mut self,
        ruleset: &Ruleset,
        selection: &[UnitStack<'a>],
    ) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let territory = battle.territory;
        let eligible = eligible_defender_submerge(
            ruleset,
            self.stacks_in(territory),
            self.current_power,
        )?;
        validate_defender_submerge(ruleset, &eligible, selection)?;
        for stack in selection {
            self.move_stack_to_submerged(ruleset, territory, stack.clone())?;
        }
        Ok(())
    }

    /// Remove `stack` from the battle territory and park it in `ActiveBattle.submerged`.
    fn move_stack_to_submerged(
        &mut self,
        ruleset: &Ruleset,
        territory: TerritoryId,
        stack: UnitStack<'a>,
    ) -> Result<(), NextPhaseError> {
        self.remove_matching(ruleset, territory, &stack)?;
        let battle = self
            .active_battle
            .as_mut()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        battle.submerged.merge(stack);
        Ok(())
    }

    fn restore_submerged(
        &mut self,
        territory: TerritoryId,
        submerged: UnitStacks<'a>,
    ) -> Result<(), NextPhaseError> {
        let stacks = self.stacks.entry(territory).or_default();
        for stack in submerged {
            stacks.merge(stack);
        }
        Ok(())
    }

    fn roll_first_strike_and_advance(&mut self, ruleset: &Ruleset) -> Result<(), NextPhaseError> {
        let battle = self
            .active_battle
            .clone()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let territory_stacks = self.stacks_in(battle.territory);
        let rolling: Vec<_> = territory_stacks
            .iter()
            .cloned()
            .filter(with_ability(UnitAbility::FirstStrike))
            .collect();
        let attacker_has_asw = territory_stacks
            .iter()
            .filter(|s| from_power(self.current_power)(s))
            .any(|s| with_ability(UnitAbility::AntiSubmarine)(s));
        let defender_has_asw = territory_stacks
            .iter()
            .filter(|s| not_in_alliance_with(self.current_power)(s))
            .any(|s| with_ability(UnitAbility::AntiSubmarine)(s));
        let attacker_hits = roll_side(
            &rolling,
            &mut self.rng_seed,
            self.current_power,
            BattleSide::Attacker,
            attacker_has_asw,
        );
        let defender_hits = roll_side(
            &rolling,
            &mut self.rng_seed,
            self.current_power,
            BattleSide::Defender,
            defender_has_asw,
        );
        let battle = self
            .active_battle
            .as_mut()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        battle.attacker_hits = attacker_hits;
        battle.defender_hits = defender_hits;

        if !battle.attacker_hits.is_empty() {
            self.phase = TurnPhase::CombatDefenderFirstStrikeCasualties;
        } else {
            self.after_defender_first_strike(ruleset)?;
        }
        Ok(())
    }

    fn after_defender_first_strike(&mut self, ruleset: &Ruleset) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        if !battle.defender_hits.is_empty() {
            self.phase = TurnPhase::CombatAttackerFirstStrikeCasualties;
        } else {
            self.after_attacker_first_strike(ruleset)?;
        }
        Ok(())
    }

    fn after_attacker_first_strike(&mut self, ruleset: &Ruleset) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let attackers_left = side_has_participating(
            self.stacks_in(battle.territory),
            BattleSide::Attacker,
            self.current_power,
        );
        let defenders_left = side_has_participating(
            self.stacks_in(battle.territory),
            BattleSide::Defender,
            self.current_power,
        );
        if !attackers_left || !defenders_left {
            self.end_battle(ruleset, None)?;
            return Ok(());
        }
        self.roll_general_and_advance()
    }

    fn roll_general_and_advance(&mut self) -> Result<(), NextPhaseError> {
        let battle = self
            .active_battle
            .clone()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let territory_stacks = self.stacks_in(battle.territory);
        let rolling: Vec<_> = territory_stacks
            .iter()
            .cloned()
            .filter(without_ability(UnitAbility::FirstStrike))
            .collect();
        let attacker_has_asw = territory_stacks
            .iter()
            .filter(|s| from_power(self.current_power)(s))
            .any(|s| with_ability(UnitAbility::AntiSubmarine)(s));
        let defender_has_asw = territory_stacks
            .iter()
            .filter(|s| not_in_alliance_with(self.current_power)(s))
            .any(|s| with_ability(UnitAbility::AntiSubmarine)(s));
        let attacker_hits = roll_side(
            &rolling,
            &mut self.rng_seed,
            self.current_power,
            BattleSide::Attacker,
            attacker_has_asw,
        );
        let defender_hits = roll_side(
            &rolling,
            &mut self.rng_seed,
            self.current_power,
            BattleSide::Defender,
            defender_has_asw,
        );
        let battle = self
            .active_battle
            .as_mut()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        battle.attacker_hits = attacker_hits;
        battle.defender_hits = defender_hits;

        if !battle.attacker_hits.is_empty() {
            self.phase = TurnPhase::CombatDefenderCasualties;
        } else {
            self.phase = TurnPhase::CombatAttackerDecision;
        }
        Ok(())
    }

    fn apply_defender_casualties(
        &mut self,
        ruleset: &Ruleset,
        casualties: &[UnitStack<'a>],
    ) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let hits = battle.attacker_hits.clone();
        validate_defender_casualties(
            ruleset,
            self.stacks_in(battle.territory),
            self.current_power,
            &hits,
            casualties,
        )?;
        let territory = battle.territory;
        for stack in casualties {
            self.remove_matching(ruleset, territory, stack)?;
        }
        if let Some(battle) = self.active_battle.as_mut() {
            battle.attacker_hits.clear();
        }
        Ok(())
    }

    fn apply_attacker_casualties(
        &mut self,
        ruleset: &Ruleset,
        casualties: &[UnitStack<'a>],
    ) -> Result<(), NextPhaseError> {
        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let hits = battle.defender_hits.clone();
        validate_attacker_casualties(
            ruleset,
            self.stacks_in(battle.territory),
            self.current_power,
            &hits,
            casualties,
        )?;
        let territory = battle.territory;
        for stack in casualties {
            self.remove_matching(ruleset, territory, stack)?;
        }
        if let Some(battle) = self.active_battle.as_mut() {
            battle.defender_hits.clear();
        }
        Ok(())
    }

    fn apply_attacker_decision(
        &mut self,
        ruleset: &Ruleset,
        casualties: &[UnitStack<'a>],
        order: AttackOrder<'a>,
    ) -> Result<(), NextPhaseError> {
        self.apply_attacker_casualties(ruleset, casualties)?;

        let battle = self.active_battle.as_ref().ok_or(NextPhaseError::NoActiveBattle)?;
        let attackers_left = side_has_participating(
            self.stacks_in(battle.territory),
            BattleSide::Attacker,
            self.current_power,
        );
        let defenders_left = side_has_participating(
            self.stacks_in(battle.territory),
            BattleSide::Defender,
            self.current_power,
        );

        if !attackers_left || !defenders_left {
            self.end_battle(ruleset, None)?;
            return Ok(());
        }

        match order {
            AttackOrder::Press => {
                let battle = self
                    .active_battle
                    .as_mut()
                    .ok_or(NextPhaseError::NoActiveBattle)?;
                battle.round = battle.round.saturating_add(1);
                battle.attacker_hits.clear();
                battle.defender_hits.clear();
                self.enter_start_of_round(ruleset)?;
            }
            AttackOrder::Retreat(destination) => {
                self.end_battle(ruleset, Some(ruleset.territory_id(destination)))?;
            }
        }
        Ok(())
    }

    fn end_battle(
        &mut self,
        ruleset: &Ruleset,
        retreat_to: Option<TerritoryId>,
    ) -> Result<(), NextPhaseError> {
        let battle = self
            .active_battle
            .take()
            .ok_or(NextPhaseError::NoActiveBattle)?;
        let territory = battle.territory;
        let submerged = battle.submerged;

        if let Some(destination) = retreat_to {
            // Only surface (still in-territory) attackers retreat; submerged stay parked.
            self.retreat_attackers(ruleset, territory, destination)?;
        } else {
            let attackers_left = side_has_participating(
                self.stacks_in(territory),
                BattleSide::Attacker,
                self.current_power,
            );
            let defenders_left = side_has_participating(
                self.stacks_in(territory),
                BattleSide::Defender,
                self.current_power,
            );
            if attackers_left && !defenders_left {
                self.capture_territory(ruleset, territory)?;
            }
        }

        self.restore_submerged(territory, submerged)?;

        if self.pending_battles(ruleset)?.is_empty() {
            self.phase = TurnPhase::NoncombatMove;
        } else {
            self.phase = TurnPhase::CombatSelectBattle;
        }
        Ok(())
    }

    fn retreat_attackers(
        &mut self,
        ruleset: &Ruleset,
        territory: TerritoryId,
        destination: TerritoryId,
    ) -> Result<(), NextPhaseError> {
        // TODO: only allow destinations that at least one non-air attacker originally came from.
        let dest = ruleset.territory_at(destination);
        if !ruleset.board.neighbors(territory).contains(&destination) {
            return Err(NextPhaseError::InvalidRetreat(destination));
        }

        let power = self.current_power;
        let mut to_move = UnitStacks::new();
        for stack in self.stacks_in(territory) {
            if !std::ptr::eq(stack.power(), power) {
                continue;
            }
            if !stack.unit().domain.allowed_on(dest.kind()) {
                return Err(NextPhaseError::InvalidRetreat(destination));
            }
            to_move.push(stack.clone());
        }

        for stack in to_move {
            self.remove_matching(ruleset, territory, &stack)?;
            self.add_stack(destination, stack);
        }
        Ok(())
    }

    fn capture_territory(
        &mut self,
        ruleset: &Ruleset,
        territory: TerritoryId,
    ) -> Result<(), NextPhaseError> {
        let terr = ruleset.territory_at(territory);
        if terr.kind() != TerritoryKind::Land {
            return Ok(());
        }
        if terr.has_trait(TerritoryTrait::Capital) {
            if let Some(capital_power) = terr.original_owner() {
                let capital = ruleset.power_at(capital_power);
                let stolen = self.ipc_of(ruleset, capital);
                if let Some(wallet) = self.ipc.get_mut(ruleset.power_id(capital).as_usize()) {
                    *wallet = 0;
                }
                if let Some(wallet) = self
                    .ipc
                    .get_mut(ruleset.power_id(self.current_power).as_usize())
                {
                    *wallet = wallet.saturating_add(stolen);
                }
            }
        }
        if let Some(slot) = self.control.get_mut(territory.as_usize()) {
            *slot = Some(self.current_power);
        }
        Ok(())
    }

    fn remove_matching(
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

    fn add_stack(&mut self, destination: TerritoryId, stack: UnitStack<'a>) {
        let stacks = self.stacks.entry(destination).or_default();
        stacks.merge(stack);
    }

    fn apply_purchase(
        &mut self,
        ruleset: &Ruleset,
        action: PurchaseAction<'a>,
    ) -> Result<(), NextPhaseError> {
        let mut need = 0u16;
        for &(unit, count) in &action.orders {
            if count == 0 {
                continue;
            }
            let total_cost = u16::from(unit.stats.cost).checked_mul(count).ok_or(
                NextPhaseError::CostOverflow {
                    unit: unit.clone(),
                    count,
                },
            )?;
            need = need
                .checked_add(total_cost)
                .ok_or(NextPhaseError::CostOverflow {
                    unit: unit.clone(),
                    count: total_cost,
                })?;
        }

        let have = self.ipc_of(ruleset, self.current_power);
        if need > have {
            return Err(NextPhaseError::InsufficientIpc { need, have });
        }

        if let Some(wallet) = self
            .ipc
            .get_mut(ruleset.power_id(self.current_power).as_usize())
        {
            *wallet -= need;
        }
        self.pending_purchases = action
            .orders
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .collect();
        Ok(())
    }

    fn apply_movement(
        &mut self,
        ruleset: &Ruleset,
        movement: &UnitMovement<'a>,
    ) -> Result<(), NextPhaseError> {
        for unit_move in &movement.moves {
            if unit_move.count == 0 {
                continue;
            }
            if unit_move.path.len() < 2 {
                return Err(NextPhaseError::InvalidPath);
            }

            let unit = unit_move.unit;

            // Check that all territories are compatible with the unit type.
            for territory in &unit_move.path {
                if !unit.domain.allowed_on(territory.kind()) {
                    return Err(NextPhaseError::DomainMismatch {
                        unit: unit.clone(),
                        territory: (*territory).clone(),
                    });
                }
            }

            // Check that all territories are adjacent.
            for window in unit_move.path.windows(2) {
                let from = ruleset.territory_id(window[0]);
                let to = ruleset.territory_id(window[1]);
                if !ruleset.board.neighbors(from).contains(&to) {
                    return Err(NextPhaseError::NotAdjacent { from, to });
                }
            }

            let hops = u8::try_from(unit_move.path.len() - 1).map_err(|_| {
                NextPhaseError::PathTooLong(unit_move_ids(ruleset, unit_move))
            })?;
            if hops > unit.stats.movement {
                return Err(NextPhaseError::ExceedsMovement {
                    unit_move: unit_move_ids(ruleset, unit_move),
                    movement_limit: unit.stats.movement,
                });
            }

            let origin = ruleset.territory_id(unit_move.path[0]);
            let destination = ruleset.territory_id(
                unit_move
                    .path
                    .last()
                    .copied()
                    .ok_or(NextPhaseError::InvalidPath)?,
            );
            let stack = UnitStack::new(self.current_power, unit, unit_move.count);
            self.take_generic_stack(ruleset, origin, &stack)?;
            self.add_stack(destination, stack);
        }
        Ok(())
    }

    fn take_generic_stack(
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

        let index = stacks.iter().position(|existing| {
            matches!(existing, UnitStack::Generic(_))
                && std::ptr::eq(existing.power(), power)
                && std::ptr::eq(existing.unit(), unit)
        });

        let Some(index) = index else {
            let has_non_generic = stacks.iter().any(|existing| {
                !matches!(existing, UnitStack::Generic(_))
                    && std::ptr::eq(existing.power(), power)
                    && std::ptr::eq(existing.unit(), unit)
            });
            if has_non_generic {
                return Err(NextPhaseError::NonGenericStack);
            }
            return Err(NextPhaseError::InsufficientUnits {
                territory,
                unit: unit_id,
                need: count,
                have: 0,
            });
        };

        stacks.replace(
            index,
            (&stacks[index] - count).map_err(|err| stack_err(ruleset, territory, unit, err))?,
        );
        if stacks.is_empty() {
            self.stacks.remove(&territory);
        }
        Ok(())
    }

    fn apply_mobilization(
        &mut self,
        ruleset: &Ruleset,
        action: MobilizationAction<'a>,
    ) -> Result<(), NextPhaseError> {
        let mut pending_totals: BTreeMap<UnitId, u16> = BTreeMap::new();
        for &(unit, count) in &self.pending_purchases {
            *pending_totals.entry(ruleset.unit_id(unit)).or_insert(0) += count;
        }

        let mut placed_totals: BTreeMap<UnitId, u16> = BTreeMap::new();
        for &(unit, territory, count) in &action.placements {
            if count == 0 {
                continue;
            }
            let unit_id = ruleset.unit_id(unit);
            let territory_id = ruleset.territory_id(territory);
            if !unit.domain.allowed_on(territory.kind()) {
                return Err(NextPhaseError::DomainMismatch {
                    unit: unit.clone(),
                    territory: territory.clone(),
                });
            }
            match unit.domain {
                UnitDomain::Land => {
                    if !self
                        .owner(territory_id)
                        .map(|owner| std::ptr::eq(owner, self.current_power))
                        .unwrap_or(false)
                    {
                        return Err(NextPhaseError::UnownedPlacement(territory_id));
                    }
                }
                UnitDomain::Air => {
                    if territory.kind() == TerritoryKind::Land
                        && !self
                            .owner(territory_id)
                            .map(|owner| std::ptr::eq(owner, self.current_power))
                            .unwrap_or(false)
                    {
                        return Err(NextPhaseError::UnownedPlacement(territory_id));
                    }
                }
                UnitDomain::Sea => {}
            }
            *placed_totals.entry(unit_id).or_insert(0) += count;
        }

        if placed_totals != pending_totals {
            return Err(NextPhaseError::PurchaseMismatch);
        }

        for &(unit, territory, count) in &action.placements {
            if count == 0 {
                continue;
            }
            self.add_stack(
                ruleset.territory_id(territory),
                UnitStack::new(self.current_power, unit, count),
            );
        }

        self.collect_income(ruleset);
        self.pending_purchases.clear();
        Ok(())
    }

    fn collect_income(&mut self, ruleset: &Ruleset) {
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
    use crate::ids::{PowerId, TerritoryId, UnitId};
    use crate::power::{Alliance, Power};
    use crate::ruleset::Ruleset;
    use crate::setup::{UnitStack, UnitStackIds, UnitStacksIds};
    use crate::territory::{Territory, TerritoryTrait};
    use crate::turn::{
        AttackOrderIds, BattleKind, MobilizationActionIds, PendingBattle, PhaseActionIds,
        PurchaseActionIds, UnitMoveIds, UnitMovementIds,
    };
    use crate::unit::{CombatStats, HitConstraint, UnitAbility, UnitDomain, Unit};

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
        assert!(std::ptr::eq(state.current_power, &ruleset.powers[RED as usize]));
        assert_eq!(state.phase, TurnPhase::Purchase);
        assert!(state.pending_purchases.is_empty());
    }

    #[test]
    fn wrong_phase_action_is_rejected() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        let err = state
            .play_ids(&ruleset, PhaseActionIds::CombatMove(UnitMovementIds::default()))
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
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);
        state
            .play_ids(
                &ruleset,
                PhaseActionIds::Purchase(PurchaseActionIds::new(vec![(UnitId::new(INFANTRY), 2)])),
            )
            .unwrap();
        assert_eq!(state.phase, TurnPhase::CombatMove);
        assert_eq!(state.ipc_of(&ruleset, &ruleset.powers[RED as usize]), 14);
        assert_eq!(
            state.pending_purchases,
            vec![(&ruleset.units[INFANTRY as usize], 2)]
        );
    }

    #[test]
    fn full_turn_purchase_skip_moves_mobilize() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset(&ruleset);

        state
            .play_ids(
                &ruleset,
                PhaseActionIds::Purchase(PurchaseActionIds::new(vec![(UnitId::new(INFANTRY), 2)])),
            )
            .unwrap();
        state
            .play_ids(&ruleset, PhaseActionIds::CombatMove(UnitMovementIds::default()))
            .unwrap();
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        state
            .play_ids(
                &ruleset,
                PhaseActionIds::NoncombatMove(UnitMovementIds::default()),
            )
            .unwrap();
        state
            .play_ids(
                &ruleset,
                PhaseActionIds::Mobilization(MobilizationActionIds::new(vec![(
                    UnitId::new(INFANTRY),
                    TerritoryId::new(EASTLAND),
                    2,
                )])),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::Purchase);
        assert!(std::ptr::eq(state.current_power, &ruleset.powers[BLUE as usize]));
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
            .play_ids(
                &ruleset,
                PhaseActionIds::CombatMove(UnitMovementIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_B],
                    INFANTRY,
                    2,
                )])),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        let a = state.stacks_in(TerritoryId::new(HOME_A));
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].count(), 1);
        let b = state.stacks_in(TerritoryId::new(HOME_B));
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].count(), 2);
        assert_eq!(ruleset.power_id(b[0].power()), PowerId::new(RED));
    }

    #[test]
    fn rejects_non_adjacent_path() {
        let ruleset = two_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::NoncombatMove;

        let err = state
            .play_ids(
                &ruleset,
                PhaseActionIds::NoncombatMove(UnitMovementIds::new(vec![UnitMoveIds::new(
                    [HOME_A, HOME_A],
                    INFANTRY,
                    1,
                )])),
            )
            .unwrap_err();
        assert!(matches!(err, NextPhaseError::NotAdjacent { .. }));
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
            .play_ids(
                &ruleset,
                PhaseActionIds::CombatMove(UnitMovementIds::new(vec![UnitMoveIds::new(
                    [0u16, 1u16, 2u16],
                    INFANTRY,
                    1,
                )])),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::ExceedsMovement {
                unit_move: UnitMoveIds::new([0u16, 1u16, 2u16], INFANTRY, 1),
                movement_limit: 1,
            }
        );
    }

    #[test]
    fn merges_duplicate_placement_keys() {
        let ruleset = Ruleset::from_catalogs(
            "merge",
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
                (0u16, UnitStackIds::new(RED, INFANTRY, 3)),
            ],
        )
        .expect("duplicate placements of the same stack are valid setup data");

        let state = GameState::from_ruleset(&ruleset);
        let stacks = state.stacks_in(TerritoryId::new(0));
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 5);
        assert_eq!(ruleset.power_id(stacks[0].power()), PowerId::new(RED));
        assert_eq!(ruleset.unit_id(stacks[0].unit()), UnitId::new(INFANTRY));
        assert!(matches!(stacks[0], UnitStack::Generic(_)));
    }

    #[test]
    fn does_not_merge_generic_and_carrier_stacks() {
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
                (0u16, UnitStackIds::carrier(RED, INFANTRY, UnitStacksIds::new())),
            ],
        )
        .expect("carrier cargo stacks are distinct from generic stacks");

        let state = GameState::from_ruleset(&ruleset);
        let stacks = state.stacks_in(TerritoryId::new(0));
        assert_eq!(stacks.len(), 2);
    }

    #[test]
    fn does_not_merge_duplicate_carrier_stacks() {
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
                (0u16, UnitStackIds::carrier(RED, INFANTRY, UnitStacksIds::new())),
                (0u16, UnitStackIds::carrier(RED, INFANTRY, UnitStacksIds::new())),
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
            vec![
                Power::new("Red", AXIS, 20),
                Power::new("Blue", ALLIES, 20),
            ],
            vec![Unit::new(
                "Submarine",
                UnitDomain::Sea,
                CombatStats::new(2, 1, 2, 6),
                HitConstraint::Any,
                [UnitAbility::Submersible],
            )],
            vec![
                Territory::sea("Sea Zone"),
                Territory::land("Shore", 1, RED),
            ],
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
            .play_ids(
                &ruleset,
                PhaseActionIds::ResolveCombat(TerritoryId::new(SEA)),
            )
            .unwrap();
        assert_eq!(state.phase, TurnPhase::CombatAttackerSubmerge);

        state
            .play_ids(
                &ruleset,
                PhaseActionIds::SelectAttackerSubmerge(UnitStacksIds::single(UnitStackIds::new(
                    RED, SUB, 2,
                ))),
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
            .play_ids(
                &ruleset,
                PhaseActionIds::SelectDefenderSubmerge(UnitStacksIds::single(UnitStackIds::new(
                    BLUE, SUB, 1,
                ))),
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
            vec![
                Power::new("Red", AXIS, 20),
                Power::new("Blue", ALLIES, 20),
            ],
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
        state
            .play_ids(&ruleset, PhaseActionIds::CombatMove(UnitMovementIds::default()))
            .unwrap();
        assert_eq!(state.phase, TurnPhase::NoncombatMove);
        assert!(state.pending_battles(&ruleset).unwrap().is_empty());
    }

    #[test]
    fn combat_move_enters_select_battle_when_contested() {
        let ruleset = contested_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatMove;

        state
            .play_ids(&ruleset, PhaseActionIds::CombatMove(UnitMovementIds::default()))
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatSelectBattle);
        assert_eq!(
            state.pending_battles(&ruleset).unwrap(),
            vec![PendingBattle::new(HOME_A, BattleKind::Regular)]
        );
    }

    #[test]
    fn resolve_combat_enters_attacker_decision_when_no_first_strike() {
        let ruleset = contested_land_ruleset();
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 1);
        state.phase = TurnPhase::CombatSelectBattle;

        state
            .play_ids(
                &ruleset,
                PhaseActionIds::ResolveCombat(TerritoryId::new(HOME_A)),
            )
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
    fn aaa_fires_before_first_strike_and_requires_air_casualties() {
        const AAA: u16 = 0;
        const FIGHTER: u16 = 1;
        const INFANTRY: u16 = 2;
        const LAND: u16 = 0;

        let ruleset = Ruleset::from_catalogs(
            "aaa",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![
                Power::new("Red", AXIS, 20),
                Power::new("Blue", ALLIES, 20),
            ],
            vec![
                Unit::new(
                    "AAA",
                    UnitDomain::Land,
                    CombatStats::new(0, 6, 1, 5),
                    HitConstraint::Air,
                    [UnitAbility::AntiAircraft],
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

        // Defense 6 AAA: every die hits. One gun × up to 3, capped by 2 air → 2 hits.
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 0);
        state.phase = TurnPhase::CombatSelectBattle;
        state
            .play_ids(
                &ruleset,
                PhaseActionIds::ResolveCombat(TerritoryId::new(LAND)),
            )
            .unwrap();

        assert_eq!(state.phase, TurnPhase::CombatAaaCasualties);
        assert_eq!(
            state.active_battle.as_ref().unwrap().defender_hits.total(),
            2
        );

        let err = state
            .play_ids(
                &ruleset,
                PhaseActionIds::SelectAaaCasualties(UnitStacksIds::single(UnitStackIds::new(
                    RED, INFANTRY, 2,
                ))),
            )
            .unwrap_err();
        assert_eq!(err, NextPhaseError::BadCasualties);

        state
            .play_ids(
                &ruleset,
                PhaseActionIds::SelectAaaCasualties(UnitStacksIds::single(UnitStackIds::new(
                    RED, FIGHTER, 2,
                ))),
            )
            .unwrap();

        let fighters: u16 = state
            .stacks_in(TerritoryId::new(LAND))
            .iter()
            .filter(|s| ruleset.unit_id(s.unit()) == UnitId::new(FIGHTER))
            .map(|s| s.count())
            .sum();
        assert_eq!(fighters, 0);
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
            vec![
                Power::new("Red", AXIS, 20),
                Power::new("Blue", ALLIES, 20),
            ],
            vec![
                Unit::new(
                    "AAA",
                    UnitDomain::Land,
                    CombatStats::new(0, 1, 1, 5),
                    HitConstraint::Air,
                    [UnitAbility::AntiAircraft],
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
            .play_ids(
                &ruleset,
                PhaseActionIds::ResolveCombat(TerritoryId::new(LAND)),
            )
            .unwrap();

        // Round 1: AAA may or may not hit (defense 1). Clear into general decision then press.
        if state.phase == TurnPhase::CombatAaaCasualties {
            let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
            state
                .play_ids(
                    &ruleset,
                    PhaseActionIds::SelectAaaCasualties(UnitStacksIds::single(UnitStackIds::new(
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
                        .play_ids(
                            &ruleset,
                            PhaseActionIds::SelectDefenderCasualties(if hits > 0 {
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
                        .play_ids(
                            &ruleset,
                            PhaseActionIds::AttackerCombatDecision {
                                casualties: if hits > 0 {
                                    UnitStacksIds::single(UnitStackIds::new(RED, FIGHTER, hits))
                                } else {
                                    UnitStacksIds::new()
                                },
                                order: AttackOrderIds::Press,
                            },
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
            .play_ids(
                &ruleset,
                PhaseActionIds::ResolveCombat(TerritoryId::new(HOME_B)),
            )
            .unwrap_err();
        assert_eq!(
            err,
            NextPhaseError::NotContested(TerritoryId::new(HOME_B))
        );
    }

    #[test]
    fn resolve_combat_rejects_wrong_phase_while_in_battle() {
        let ruleset = contested_land_ruleset();
        let mut state = GameState::from_ruleset(&ruleset);
        state.phase = TurnPhase::CombatAttackerDecision;
        state.active_battle = Some(ActiveBattle::new(TerritoryId::new(HOME_A)));

        let err = state
            .play_ids(
                &ruleset,
                PhaseActionIds::ResolveCombat(TerritoryId::new(HOME_A)),
            )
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
            vec![
                Power::new("Red", AXIS, 20),
                Power::new("Blue", ALLIES, 15),
            ],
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
            .play_ids(
                &ruleset,
                PhaseActionIds::ResolveCombat(TerritoryId::new(HOME_A)),
            )
            .unwrap();

        // Force a decisive general round by clearing to attacker decision with known hits.
        // Walk the pipeline: no FS on infantry → general roll.
        loop {
            match state.phase {
                TurnPhase::CombatDefenderCasualties => {
                    let hits = state
                        .active_battle
                        .as_ref()
                        .unwrap()
                        .attacker_hits
                        .total();
                    let casualties = if hits > 0 {
                        UnitStacksIds::single(UnitStackIds::new(BLUE, INFANTRY, hits))
                    } else {
                        UnitStacksIds::new()
                    };
                    state
                        .play_ids(
                            &ruleset,
                            PhaseActionIds::SelectDefenderCasualties(casualties),
                        )
                        .unwrap();
                }
                TurnPhase::CombatAttackerDecision => {
                    let hits = state
                        .active_battle
                        .as_ref()
                        .unwrap()
                        .defender_hits
                        .total();
                    let casualties = if hits > 0 {
                        UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, hits))
                    } else {
                        UnitStacksIds::new()
                    };
                    state
                        .play_ids(
                            &ruleset,
                            PhaseActionIds::AttackerCombatDecision {
                                casualties,
                                order: AttackOrderIds::Press,
                            },
                        )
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
            .play_ids(
                &ruleset,
                PhaseActionIds::ResolveCombat(TerritoryId::new(HOME_A)),
            )
            .unwrap();

        // Skip to attacker decision with empty hits if needed.
        if state.phase == TurnPhase::CombatDefenderCasualties {
            let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
            state
                .play_ids(
                    &ruleset,
                    PhaseActionIds::SelectDefenderCasualties(UnitStacksIds::single(
                        UnitStackIds::new(BLUE, INFANTRY, hits),
                    )),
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
            .play_ids(
                &ruleset,
                PhaseActionIds::AttackerCombatDecision {
                    casualties: if def_hits > 0 {
                        UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, def_hits))
                    } else {
                        UnitStacksIds::new()
                    },
                    order: AttackOrderIds::Retreat(TerritoryId::new(HOME_B)),
                },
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
                .play_ids(
                    ruleset,
                    PhaseActionIds::ResolveCombat(TerritoryId::new(HOME_A)),
                )
                .unwrap();
            while state.active_battle.is_some() {
                match state.phase {
                    TurnPhase::CombatDefenderCasualties => {
                        let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                        state
                            .play_ids(
                                ruleset,
                                PhaseActionIds::SelectDefenderCasualties(UnitStacksIds::single(
                                    UnitStackIds::new(BLUE, INFANTRY, hits),
                                )),
                            )
                            .unwrap();
                    }
                    TurnPhase::CombatAttackerDecision => {
                        let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                        state
                            .play_ids(
                                ruleset,
                                PhaseActionIds::AttackerCombatDecision {
                                    casualties: if hits > 0 {
                                        UnitStacksIds::single(UnitStackIds::new(RED, INFANTRY, hits))
                                    } else {
                                        UnitStacksIds::new()
                                    },
                                    order: AttackOrderIds::Press,
                                },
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
