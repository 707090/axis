use std::collections::BTreeMap;

use super::catalog::{PowerDef, TerritoryDef, TerritoryId, UnitDef, UnitId};
use super::stack::{LayeredUnitStacks, UnitPred, UnitStack, UnitStackSlice, UnitStacks, enemy_has_suppressor};
use crate::action::CombatError;
use crate::domain::api::openapi_gen::{HitConstraint, TerritoryKind, UnitAbilityTag, UnitDomain};

use crate::random::roll_hits;

pub use super::stack::{BattleSide, BattleSidePred, with_active_first_strike, with_active_submersible};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CombatHits {
    /// Hits keyed by firer unit id.
    pub by_unit: BTreeMap<UnitId, u16>,
}

impl CombatHits {
    pub fn total(&self) -> u16 {
        self.by_unit.values().copied().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    pub fn clear(&mut self) {
        self.by_unit.clear();
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveBattle<'a> {
    pub territory: TerritoryDef<'a>,
    pub kind: crate::action::BattleKind,
    pub round: u16,
    pub attacker_hits: CombatHits,
    pub defender_hits: CombatHits,
    /// Sole defending seat for defender-controlled phases of this battle.
    pub defender_actor: PowerDef<'a>,
    /// Casualties chosen but not yet removed from the board.
    ///
    /// A staged casualty stays a live participant — still present for `active_battle_stacks_owned`
    /// and still eligible to roll — until [`crate::action::combat::casualties::resolve_staged_casualties`]
    /// applies it. This models rules where a side assigns casualties *before* rolling return fire
    /// (the assigned units still get to fight that round before dying), which is how shore
    /// bombardment's opening-fire casualties work. General combat currently rolls both sides' hits
    /// simultaneously rather than assign-then-roll, so only bombard uses this today; it's shaped as
    /// general infrastructure so a future round-order refactor can reuse it.
    pub staged_casualties: LayeredUnitStacks<'a>,
    /// Set whenever this battle is a step of an amphibious assault (a sea-zone
    /// battle serving a landing, or the landing's own land battle — including the
    /// zero-sea-combat case where the land battle *is* the first and only step) —
    /// the land territory the assault is ultimately for. `attempt_resolve_combat`
    /// (bombard-in-sequence) and `end_battle` (auto-chaining) key off this.
    pub amphibious_target: Option<TerritoryId>,
}

impl<'a> ActiveBattle<'a> {
    pub fn new(territory: TerritoryDef<'a>, kind: crate::action::BattleKind, defender_actor: PowerDef<'a>) -> Self {
        Self {
            territory,
            kind,
            round: 1,
            attacker_hits: CombatHits::default(),
            defender_hits: CombatHits::default(),
            defender_actor,
            staged_casualties: LayeredUnitStacks::default(),
            amphibious_target: None,
        }
    }
}

/// Pick the sole defending seat for a newly opened battle.
///
/// - [`BattleKind::StrategicBombing`]: the current territory controller (owner).
/// - Other kinds: lowest [`PowerId`](super::catalog::PowerId) among powers with defending stacks present.
pub fn choose_defender_actor<'a>(
    kind: crate::action::BattleKind,
    territory_owner: Option<PowerDef<'a>>,
    stacks: &[UnitStack<'a>],
    attacker: PowerDef<'a>,
) -> Result<PowerDef<'a>, CombatError> {
    if kind == crate::action::BattleKind::StrategicBombing {
        return territory_owner.ok_or(CombatError::NoDefenderActor);
    }
    choose_defender_actor_from_stacks(stacks, attacker)
}

/// Among powers with defending stacks present, pick the lowest [`PowerId`](super::catalog::PowerId).
pub fn choose_defender_actor_from_stacks<'a>(stacks: &[UnitStack<'a>], attacker: PowerDef<'a>) -> Result<PowerDef<'a>, CombatError> {
    let mut best: Option<PowerDef<'a>> = None;
    for stack in stacks.filter_units(BattleSide::defending(attacker)) {
        match best {
            None => best = Some(stack.power),
            Some(current) if stack.power.id < current.id => best = Some(stack.power),
            Some(_) => {}
        }
    }
    best.ok_or(CombatError::NoDefenderActor)
}

/// Eligible submerge selection for the current attacker/defender submerge phase (Default layer).
///
/// Empty outside submerge phases or when no active battle / no eligible subs.
pub fn eligible_submerge_stacks<'a>(state: &'a crate::domain::state::GameState<'a>) -> crate::domain::stack::LayeredUnitStacks<'a> {
    use crate::action::TurnPhase;
    use crate::domain::board_layer::BoardLayer;
    use crate::domain::stack::LayeredUnitStacks;

    let side = match state.phase {
        TurnPhase::CombatAttackerSubmerge => BattleSide::attacking(state.current_power()),
        TurnPhase::CombatDefenderSubmerge => BattleSide::defending(state.current_power()),
        _ => return LayeredUnitStacks::new(),
    };
    let Some(battle_stacks) = state.active_battle_stacks() else {
        return LayeredUnitStacks::new();
    };
    LayeredUnitStacks::from_layer(
        BoardLayer::Default,
        battle_stacks.filter_units(side & with_active_submersible(battle_stacks, side.attacker())).collect_stacks(),
    )
}

/// True when defending AAA can fire: before round-1 combat, AAA present, and attacking air present.
pub fn aaa_can_fire<'a>(stacks: &[UnitStack<'a>], attacker: PowerDef<'a>, round: u16) -> bool {
    round == 1 && stacks.filter_units(!attacker.alliance & UnitAbilityTag::AntiAircraft).has_any() && stacks.filter_units(attacker & UnitDomain::Air).has_any()
}

/// AAA opening fire: each gun rolls up to 3 dice, total dice capped by attacking air.
///
/// Hits are recorded per AAA firer unit id as defender hits (against the attacker).
/// AAA casualty phases restrict assignment to air units; do not rely on firer hit_constraint.
pub fn roll_aaa<'a>(stacks: &[UnitStack<'a>], seed: &mut u64, attacker: PowerDef<'a>) -> CombatHits {
    let attacking_aircraft: u16 = stacks.filter_units(attacker & UnitDomain::Air).count_units();
    let aaa_stacks: Vec<_> = stacks.filter_units(!attacker.alliance & UnitAbilityTag::AntiAircraft).cloned().collect();

    let mut hits = CombatHits::default();
    let mut remaining_dice_cap = attacking_aircraft;
    for stack in aaa_stacks {
        for _ in 0..stack.count {
            if remaining_dice_cap == 0 {
                return hits;
            }
            let dice = 3u16.min(remaining_dice_cap);
            add_unit_hits(&mut hits, stack.unit.id, roll_hits(seed, dice, 1));
            remaining_dice_cap -= dice;
        }
    }
    hits
}

/// True when a Regular land battle is the target of a shore-bombardment commitment declared
/// during Combat Move and bombard has not yet been resolved this battle (round 1 only — bombard
/// is a one-shot opening step, before AAA).
///
/// Per-ship/per-sea-zone eligibility, including the "no sea battle in the origin zone" rule, is
/// resolved separately by [`bombard_eligible_ships`].
pub fn bombard_can_fire(state: &crate::domain::state::GameState<'_>, battle: &ActiveBattle<'_>) -> bool {
    battle.round == 1
        && battle.kind == crate::action::BattleKind::Regular
        && battle.territory.kind == TerritoryKind::Land
        && state.turn_history.has_bombard_commitment_for(battle.territory.id)
}

/// Attacker ships eligible to bombard `land`: committed during Combat Move
/// ([`crate::action::movement::commit_bombard_commitments`]) to bombard `land`, drawn only from
/// sea zones that saw **no** battle this turn (any sea zone that hosted a naval battle forfeits
/// bombard for all its ships, win or lose — see
/// [`crate::domain::turn_history::TurnHistory::sea_zone_had_battle`]).
///
/// Commitments are validated at combat-move time against actual ship presence and the
/// (sea, land) unload cap, so each ship can be committed to only one assault; this additionally
/// clamps each committed unit type to however many are still actually present in its sea zone at
/// resolution time, in case something unrelated to naval combat removed them since commit.
pub fn bombard_eligible_ships<'a>(state: &crate::domain::state::GameState<'a>, land: TerritoryId) -> Vec<(UnitStack<'a>, u16)> {
    let attacker = state.current_power();

    let mut committed: BTreeMap<(TerritoryId, UnitId), u16> = BTreeMap::new();
    for (sea, unit, count) in state.turn_history.bombard_commitments_for(land) {
        if state.turn_history.sea_zone_had_battle(sea) {
            continue;
        }
        let entry = committed.entry((sea, unit)).or_insert(0);
        *entry = entry.saturating_add(count);
    }

    let mut out: Vec<(UnitStack<'a>, u16)> = Vec::new();
    for ((sea, unit), requested) in committed {
        let Some(stack) = state.stacks_in(sea).filter_units(BattleSide::attacking(attacker)).find(|s| s.unit.id == unit) else {
            continue;
        };
        let Some(attack_value) = stack.unit.bombard_attack() else {
            continue;
        };
        let count = requested.min(stack.count);
        if count == 0 {
            continue;
        }
        out.push((UnitStack { count, ..stack.clone() }, attack_value));
    }
    out
}

/// Shore bombardment opening fire: each eligible ship rolls one die at its own `Bombard.attack`.
///
/// Hits are recorded per firer unit id as attacker fire against the defender — unlike AAA (fired
/// by the defender), bombard is fired by the attacker's ships, so callers store the result on
/// [`ActiveBattle::attacker_hits`] and casualty selection reuses the ordinary defender-casualty path.
pub fn roll_bombard(ships: &[(UnitStack<'_>, u16)], seed: &mut u64) -> CombatHits {
    let mut hits = CombatHits::default();
    for (stack, attack_value) in ships {
        add_unit_hits(&mut hits, stack.unit.id, roll_hits(seed, stack.count, *attack_value));
    }
    hits
}

fn add_unit_hits(hits: &mut CombatHits, unit: UnitId, count: u16) {
    if count == 0 {
        return;
    }
    *hits.by_unit.entry(unit).or_insert(0) += count;
}

pub fn roll_side<'a>(stacks: &[UnitStack<'a>], seed: &mut u64, attacker: PowerDef<'a>, side: BattleSide) -> CombatHits {
    let mut hits = CombatHits::default();
    let side_stacks: Vec<&UnitStack<'a>> = stacks.filter_units(side.relative_to(attacker)).collect();
    let roll_segments = support_roll_segments(&side_stacks, stacks, attacker, side);

    for (stack_idx, stack) in side_stacks.iter().enumerate() {
        let unit = stack.unit;
        let base = match side {
            BattleSide::Attacker => unit.stats.attack,
            BattleSide::Defender => unit.stats.defense,
        };
        let mut rolled = 0u16;
        for &(count, bonus) in &roll_segments[stack_idx] {
            add_unit_hits(&mut hits, unit.id, roll_hits(seed, count, base.saturating_add(bonus)));
            rolled = rolled.saturating_add(count);
        }
        let unsupported = stack.count.saturating_sub(rolled);
        add_unit_hits(&mut hits, unit.id, roll_hits(seed, unsupported, base));
    }
    hits
}

/// Per side-stack index: `(count, bonus)` segments assigned by active Support abilities.
///
/// Supporters are processed in unit-id then side-stack order. Each physical unit on a
/// target stack is claimed at most once; later supporters fill remaining unclaimed units.
/// Target order is also by unit id — not bonus-maximizing. See
/// `docs/backlog/backend/support-assignment-priority.md` for multi-Support preference.
fn support_roll_segments<'a>(side_stacks: &[&UnitStack<'a>], all_stacks: &[UnitStack<'a>], attacker: PowerDef<'a>, side: BattleSide) -> Vec<Vec<(u16, u16)>> {
    use crate::domain::api::openapi_gen::{UnitAbilityBase, UnitAbilitySupportStat};
    use crate::domain::cargo::unit_matches_filter;

    let want_stat = match side {
        BattleSide::Attacker => UnitAbilitySupportStat::Attack,
        BattleSide::Defender => UnitAbilitySupportStat::Defense,
    };
    let enemy_has = enemy_has_suppressor(all_stacks, attacker, side);
    let mut segments: Vec<Vec<(u16, u16)>> = vec![Vec::new(); side_stacks.len()];
    let mut claimed: Vec<u16> = vec![0; side_stacks.len()];

    let mut supporters: Vec<(UnitId, usize, u16, &crate::domain::api::openapi_gen::UnitAbilitySupport)> = Vec::new();
    for (idx, stack) in side_stacks.iter().enumerate() {
        for entry in stack.unit.abilities {
            let UnitAbilityBase::UnitAbilitySupport(support) = entry.base() else {
                continue;
            };
            if support.stat != want_stat || !entry.is_active(&enemy_has) {
                continue;
            }
            supporters.push((stack.unit.id, idx, stack.count, support));
        }
    }
    supporters.sort_by_key(|(unit_id, idx, _, _)| (*unit_id, *idx));

    for (_, _, count, support) in supporters {
        let mut capacity = count.saturating_mul(support.capacity_per_supporter);
        if capacity == 0 {
            continue;
        }
        let mut targets: Vec<usize> = (0..side_stacks.len()).filter(|&i| unit_matches_filter(side_stacks[i].unit.id, &support.targets)).collect();
        targets.sort_by_key(|&i| (side_stacks[i].unit.id, i));

        for i in targets {
            if capacity == 0 {
                break;
            }
            let available = side_stacks[i].count.saturating_sub(claimed[i]);
            if available == 0 {
                continue;
            }
            let take = available.min(capacity);
            segments[i].push((take, support.bonus));
            claimed[i] = claimed[i].saturating_add(take);
            capacity -= take;
        }
    }

    segments
}

/// Take a casualty intent from `eligible`.
///
/// - Exact identity match → 1 hit per ship (damage undamaged, destroy damaged, or normal kill).
/// - Destroy intent (`sustain_damage: true`) with no damaged match → 2 hits per ship against undamaged.
fn take_casualty_intent<'a>(eligible: &mut UnitStacks<'a>, casualty: &UnitStack<'a>) -> Result<(UnitStack<'a>, u16), CombatError> {
    match eligible.take_unit(casualty) {
        Ok(taken) => Ok((taken, 1)),
        Err(_) if casualty.abilities.sustain_damage == Some(true) => {
            let undamaged = casualty.with_sustain_damage(false);
            let taken = eligible.take_unit(&undamaged).map_err(|_| CombatError::BadCasualties)?;
            Ok((taken, 2))
        }
        Err(_) => Err(CombatError::BadCasualties),
    }
}

/// Apply casualty intent to an eligible pool, leaving damaged ships when the intent was damage-only.
///
/// Returns hit slots (one [`UnitDef`] per hit cost) for assignment / overkill checks.
pub(crate) fn consume_casualty_intent<'a>(eligible: &mut UnitStacks<'a>, casualty: &UnitStack<'a>) -> Result<Vec<UnitDef<'a>>, CombatError> {
    let (taken, cost_per) = take_casualty_intent(eligible, casualty)?;
    let mut slots = Vec::with_capacity(taken.count as usize * cost_per as usize);
    for _ in 0..taken.count {
        for _ in 0..cost_per {
            slots.push(taken.unit);
        }
    }
    // Damaged ships remain on the board and can still absorb further hits this phase.
    if casualty.is_sustain_damage_intent() {
        eligible.merge(taken.with_sustain_damage(true));
    }
    Ok(slots)
}

fn expand_absorb_slots<'a>(stacks: &UnitStacks<'a>) -> Vec<UnitDef<'a>> {
    stacks
        .iter()
        .flat_map(|stack| {
            let per = stack.absorb_capacity() as usize;
            std::iter::repeat_n(stack.unit, stack.count as usize * per)
        })
        .collect()
}

pub fn eligible_casualties<'a>(stacks: &[UnitStack<'a>], side: BattleSidePred<'a>) -> UnitStacks<'a> {
    stacks.filter_units(side).collect_stacks()
}

/// Side and hit bucket the active power must assign in the current casualty phase.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RequiredCasualtySelection {
    pub side: BattleSide,
    pub hits: CombatHits,
}

/// Phase-driven required casualty assignment for the UI / WASM query ABI.
pub fn required_casualty_selection(state: &crate::domain::state::GameState<'_>) -> Option<RequiredCasualtySelection> {
    use crate::action::TurnPhase;

    let battle = state.active_battle.as_ref()?;
    let (side, hits) = match state.phase {
        TurnPhase::CombatBombardCasualties => (BattleSide::Defender, &battle.attacker_hits),
        TurnPhase::CombatAaaCasualties => (BattleSide::Attacker, &battle.defender_hits),
        TurnPhase::CombatDefenderFirstStrikeCasualties => (BattleSide::Defender, &battle.attacker_hits),
        TurnPhase::CombatAttackerFirstStrikeCasualties => (BattleSide::Attacker, &battle.defender_hits),
        TurnPhase::CombatDefenderCasualties => (BattleSide::Defender, &battle.attacker_hits),
        TurnPhase::CombatAttackerCasualties => (BattleSide::Attacker, &battle.defender_hits),
        _ => return None,
    };
    Some(RequiredCasualtySelection { side, hits: hits.clone() })
}

fn lookup_firer<'a>(stacks: &'a [UnitStack<'_>], unit_id: UnitId) -> Option<UnitDef<'a>> {
    stacks.iter().find(|s| s.unit.id == unit_id).map(|s| s.unit)
}

fn hit_can_apply(
    constraint: HitConstraint,
    firer_id: UnitId,
    target: UnitDef<'_>,
    stacks: &[UnitStack<'_>],
    attacker: PowerDef<'_>,
    target_side: BattleSide,
) -> bool {
    if !constraint.can_hit(target) {
        return false;
    }
    let enemy_has = enemy_has_suppressor(stacks, attacker, target_side);
    !target.active_immunity_blocks(firer_id, &enemy_has)
}

/// Eligible stacks for the current required casualty selection (empty when none required).
///
/// Filters to units that can absorb at least one hit in the required bucket.
/// AAA casualty phases further restrict to air units (phase-enforced, not firer constraint).
/// Eligible stacks are keyed under their board layer (SBR → structure_airspace; land → default and beaches).
pub fn eligible_casualty_stacks<'a>(state: &'a crate::domain::state::GameState<'a>) -> crate::domain::stack::LayeredUnitStacks<'a> {
    use crate::domain::board_layer::BoardLayer;
    use crate::domain::stack::LayeredUnitStacks;

    let Some(required) = required_casualty_selection(state) else {
        return LayeredUnitStacks::new();
    };
    let battle = match state.active_battle.as_ref() {
        Some(battle) => battle,
        None => return LayeredUnitStacks::new(),
    };
    let Ok(battle_stacks) = state.active_battle_stacks_owned() else {
        return LayeredUnitStacks::new();
    };
    let attacker = state.current_power();
    let aaa_phase = matches!(state.phase, crate::action::TurnPhase::CombatAaaCasualties);

    let layers = if battle.kind == crate::action::BattleKind::StrategicBombing {
        &[BoardLayer::StructureAirspace][..]
    } else {
        &[BoardLayer::Default, BoardLayer::Beaches][..]
    };

    let mut out = LayeredUnitStacks::new();
    for &layer in layers {
        let layer_stacks = state.stacks_in_layer(layer, battle.territory.id);
        let eligible = eligible_casualties(layer_stacks, required.side.relative_to(attacker));
        let flat = UnitStacks::from_vec(
            eligible
                .iter()
                .filter(|stack| {
                    if aaa_phase && stack.unit.domain != UnitDomain::Air {
                        return false;
                    }
                    required.hits.by_unit.keys().any(|&firer_id| {
                        let constraint = lookup_firer(&battle_stacks, firer_id).map(|u| u.hit_constraint).unwrap_or(HitConstraint::Any);
                        hit_can_apply(constraint, firer_id, stack.unit, &battle_stacks, attacker, required.side)
                    })
                })
                .cloned()
                .collect(),
        );
        if !flat.is_empty() {
            out.insert(layer, flat);
        }
    }
    out
}

/// Validate and confirm defender casualties can be assigned to attacker hits.
///
/// Excess hits beyond units that can absorb them are wasted (overkill): the player must still
/// remove every remaining unit that could take an unassigned hit.
///
/// SustainDamage: undamaged ships absorb two hits (damage intent = 1, destroy-undamaged intent = 2).
pub fn validate_defender_casualties<'a>(
    stacks: &[UnitStack<'a>],
    attacker: PowerDef<'a>,
    hits: &CombatHits,
    casualties: &[UnitStack<'a>],
) -> Result<(), CombatError> {
    let eligible_stacks: Vec<_> = eligible_casualties(stacks, BattleSide::defending(attacker)).iter().cloned().collect();
    let mut eligible = UnitStacks::from_vec(eligible_stacks);
    let mut slots = Vec::new();
    for stack in casualties {
        if attacker.matches(stack) || stack.power.alliance == attacker.alliance {
            return Err(CombatError::BadCasualties);
        }
        slots.extend(consume_casualty_intent(&mut eligible, stack)?);
    }

    let remaining = expand_absorb_slots(&eligible);
    assign_hits_allowing_overkill(hits, stacks, attacker, BattleSide::Defender, &slots, &remaining)
}

/// Validate attacker casualties against defender hits (including AAA / first-strike).
///
/// Same overkill rule as [`validate_defender_casualties`].
pub fn validate_attacker_casualties<'a>(
    stacks: &[UnitStack<'a>],
    attacker: PowerDef<'a>,
    hits: &CombatHits,
    casualties: &[UnitStack<'a>],
) -> Result<(), CombatError> {
    validate_attacker_casualties_in_domain(stacks, attacker, hits, casualties, None)
}

/// AAA casualty selection: only air units may be taken (phase-enforced, not firer hit_constraint).
pub fn validate_aaa_casualties<'a>(
    stacks: &[UnitStack<'a>],
    attacker: PowerDef<'a>,
    hits: &CombatHits,
    casualties: &[UnitStack<'a>],
) -> Result<(), CombatError> {
    if casualties.iter().any(|stack| stack.unit.domain != UnitDomain::Air) {
        return Err(CombatError::BadCasualties);
    }
    validate_attacker_casualties_in_domain(stacks, attacker, hits, casualties, Some(UnitDomain::Air))
}

fn validate_attacker_casualties_in_domain<'a>(
    stacks: &[UnitStack<'a>],
    attacker: PowerDef<'a>,
    hits: &CombatHits,
    casualties: &[UnitStack<'a>],
    restrict_domain: Option<UnitDomain>,
) -> Result<(), CombatError> {
    let eligible_stacks: Vec<_> = eligible_casualties(stacks, BattleSide::attacking(attacker))
        .iter()
        .filter(|stack| restrict_domain.is_none_or(|domain| stack.unit.domain == domain))
        .cloned()
        .collect();
    let mut eligible = UnitStacks::from_vec(eligible_stacks);
    let mut slots = Vec::new();
    for stack in casualties {
        slots.extend(consume_casualty_intent(&mut eligible, stack)?);
    }

    let remaining = expand_absorb_slots(&eligible);
    assign_hits_allowing_overkill(hits, stacks, attacker, BattleSide::Attacker, &slots, &remaining)
}

fn constraint_assign_priority(constraint: HitConstraint) -> u8 {
    match constraint {
        HitConstraint::Air | HitConstraint::Sea => 0,
        HitConstraint::Any => 1,
    }
}

fn expand_hits_by_priority<'a>(hits: &CombatHits, stacks: &'a [UnitStack<'a>]) -> Vec<(UnitId, HitConstraint)> {
    let mut remaining_hits: Vec<(UnitId, HitConstraint)> = Vec::new();
    for (&unit_id, &count) in &hits.by_unit {
        let constraint = lookup_firer(stacks, unit_id).map(|u| u.hit_constraint).unwrap_or(HitConstraint::Any);
        for _ in 0..count {
            remaining_hits.push((unit_id, constraint));
        }
    }
    remaining_hits.sort_by_key(|&(_, c)| constraint_assign_priority(c));
    remaining_hits
}

/// Assign hits to casualty slots. Leftover hits are allowed only when no remaining eligible unit
/// could absorb them. Every casualty slot must receive a hit.
fn assign_hits_allowing_overkill(
    hits: &CombatHits,
    stacks: &[UnitStack<'_>],
    attacker: PowerDef<'_>,
    target_side: BattleSide,
    slots: &[UnitDef<'_>],
    remaining_eligible: &[UnitDef<'_>],
) -> Result<(), CombatError> {
    let mut remaining_slots: Vec<UnitDef<'_>> = slots.to_vec();
    let mut unassigned_hits: Vec<(UnitId, HitConstraint)> = Vec::new();

    for (firer_id, constraint) in expand_hits_by_priority(hits, stacks) {
        let idx = remaining_slots.iter().position(|&unit| hit_can_apply(constraint, firer_id, unit, stacks, attacker, target_side));
        match idx {
            Some(i) => {
                remaining_slots.swap_remove(i);
            }
            None => unassigned_hits.push((firer_id, constraint)),
        }
    }

    if !remaining_slots.is_empty() {
        return Err(CombatError::BadCasualties);
    }

    for (firer_id, constraint) in unassigned_hits {
        if remaining_eligible.iter().any(|&unit| hit_can_apply(constraint, firer_id, unit, stacks, attacker, target_side)) {
            return Err(CombatError::BadCasualties);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::combat::casualties::{validate_aaa, validate_attacker, validate_defender};
    use crate::domain::api::openapi_gen::{Alliance, CombatStats, Power, Territory, Unit, UnitAbility, UnitAbilityTag};
    use crate::domain::api::openapi_gen::{CargoLayout, CargoSlot, UnitFilter, UnitFilterInclude};
    use crate::domain::catalog::{CatalogResolved, PowerId, UnitId};
    use crate::domain::loaded::LoadedRuleset;

    const AXIS: u16 = 0;
    const ALLIES: u16 = 1;
    const RED: u16 = 0;
    const BLUE: u16 = 1;
    const DESTROYER: u16 = 0;
    const TRANSPORT: u16 = 1;
    const NAV_TRANSPORT: u16 = 0;
    const NAV_CARRIER: u16 = 1;

    fn transport_unit() -> Unit {
        Unit::new(
            "Transport",
            UnitDomain::Sea,
            CombatStats::new(0, 0, 2, 7),
            HitConstraint::Any,
            [
                UnitAbility::named(UnitAbilityTag::LastCasualty),
                UnitAbility::named(UnitAbilityTag::Passive),
                UnitAbility::cargo([CargoLayout {
                    slots: vec![CargoSlot {
                        min: 0,
                        max: 2,
                        filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![0] }),
                    }],
                }]),
            ],
        )
    }

    fn destroyer_unit() -> Unit {
        Unit::new(
            "Destroyer",
            UnitDomain::Sea,
            CombatStats::new(2, 2, 2, 8),
            HitConstraint::Any,
            [UnitAbility::named(UnitAbilityTag::AntiSubmarine)],
        )
    }

    fn carrier_unit() -> Unit {
        Unit::new(
            "Carrier",
            UnitDomain::Sea,
            CombatStats::new(1, 2, 2, 14),
            HitConstraint::Any,
            [UnitAbility::cargo([CargoLayout {
                slots: vec![CargoSlot {
                    min: 0,
                    max: 2,
                    filter: UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![2] }),
                }],
            }])],
        )
    }

    fn fighter_unit() -> Unit {
        Unit::new("Fighter", UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::Any, [])
    }

    fn sea_battle_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "sea",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![destroyer_unit(), transport_unit()],
            vec![Territory::sea("Sea Zone")],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("sea battle ruleset")
    }

    fn mixed_sea_stacks(loaded: &LoadedRuleset, red_destroyers: u16, red_transports: u16, blue_destroyers: u16, blue_transports: u16) -> Vec<UnitStack<'_>> {
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let transport = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(TRANSPORT)));
        let mut stacks = Vec::new();
        if red_destroyers > 0 {
            stacks.push(UnitStack::new(red, destroyer, red_destroyers));
        }
        if red_transports > 0 {
            stacks.push(UnitStack::new(red, transport, red_transports));
        }
        if blue_destroyers > 0 {
            stacks.push(UnitStack::new(blue, destroyer, blue_destroyers));
        }
        if blue_transports > 0 {
            stacks.push(UnitStack::new(blue, transport, blue_transports));
        }
        stacks
    }

    fn hits_any(count: u16) -> CombatHits {
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(DESTROYER), count);
        hits
    }

    #[test]
    fn last_casualty_excludes_carriers() {
        let loaded = LoadedRuleset::from_parts(
            "naval",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 20)],
            vec![transport_unit(), carrier_unit(), fighter_unit()],
            vec![Territory::sea("Sea Zone")],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("naval catalog");
        assert!(UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(NAV_TRANSPORT))).has_ability(UnitAbilityTag::LastCasualty));
        assert!(!UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(NAV_CARRIER))).has_ability(UnitAbilityTag::LastCasualty));
    }

    #[test]
    fn rejects_transport_casualty_while_warship_remains() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let stacks = mixed_sea_stacks(&loaded, 1, 0, 1, 1);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let transport = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(TRANSPORT)));
        let casualties = vec![UnitStack::new(blue, transport, 1)];

        let err = validate_defender(&stacks, attacker, &hits_any(1), &casualties).unwrap_err();
        assert_eq!(err, CombatError::TransportBeforeWarship);
    }

    #[test]
    fn accepts_warship_casualty_before_transport() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let stacks = mixed_sea_stacks(&loaded, 1, 0, 1, 1);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(DESTROYER)));
        let casualties = vec![UnitStack::new(blue, destroyer, 1)];

        validate_defender(&stacks, attacker, &hits_any(1), &casualties).unwrap();
    }

    #[test]
    fn accepts_transport_after_all_warships_lost() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let stacks = mixed_sea_stacks(&loaded, 1, 0, 1, 1);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(DESTROYER)));
        let transport = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(TRANSPORT)));
        let casualties = vec![UnitStack::new(blue, destroyer, 1), UnitStack::new(blue, transport, 1)];

        validate_defender(&stacks, attacker, &hits_any(2), &casualties).unwrap();
    }

    #[test]
    fn rejects_mixed_casualties_when_warship_still_available() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let stacks = mixed_sea_stacks(&loaded, 1, 0, 2, 1);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(DESTROYER)));
        let transport = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(TRANSPORT)));
        let casualties = vec![UnitStack::new(blue, destroyer, 1), UnitStack::new(blue, transport, 1)];

        let err = validate_defender(&stacks, attacker, &hits_any(2), &casualties).unwrap_err();
        assert_eq!(err, CombatError::TransportBeforeWarship);
    }

    #[test]
    fn applies_transport_last_to_attacker_casualties() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let stacks = mixed_sea_stacks(&loaded, 1, 1, 1, 0);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let transport = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(TRANSPORT)));
        let casualties = vec![UnitStack::new(red, transport, 1)];

        let err = validate_attacker(&stacks, attacker, &hits_any(1), &casualties).unwrap_err();
        assert_eq!(err, CombatError::TransportBeforeWarship);
    }

    #[test]
    fn accepts_overkill_when_all_eligible_units_are_taken() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let stacks = mixed_sea_stacks(&loaded, 1, 0, 1, 0);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(DESTROYER)));
        let casualties = vec![UnitStack::new(blue, destroyer, 1)];

        validate_defender(&stacks, attacker, &hits_any(3), &casualties).unwrap();
    }

    #[test]
    fn rejects_under_assignment_while_hittable_units_remain() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let stacks = mixed_sea_stacks(&loaded, 1, 0, 2, 0);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(DESTROYER)));
        let casualties = vec![UnitStack::new(blue, destroyer, 1)];

        let err = validate_defender(&stacks, attacker, &hits_any(3), &casualties).unwrap_err();
        assert_eq!(err, CombatError::BadCasualties);
    }

    #[test]
    fn accepts_empty_casualties_when_no_eligible_units_remain() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let stacks = mixed_sea_stacks(&loaded, 1, 0, 0, 0);
        let attacker = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));

        validate_defender(&stacks, attacker, &hits_any(2), &[]).unwrap();
    }

    #[test]
    fn air_hits_do_not_force_land_casualties() {
        let loaded = LoadedRuleset::from_parts(
            "air",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![
                Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, []),
                Unit::new("Fighter", UnitDomain::Air, CombatStats::new(3, 4, 4, 10), HitConstraint::Any, []),
            ],
            vec![Territory::land("Territory", 2, BLUE)],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("air ruleset");
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(1)));
        let stacks = vec![UnitStack::new(red, fighter, 1), UnitStack::new(blue, infantry, 2)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(0), 3);
        let casualties = vec![UnitStack::new(red, fighter, 1)];

        validate_aaa(&stacks, red, &hits, &casualties).unwrap();
    }

    #[test]
    fn choose_defender_actor_picks_lowest_power_id_among_defenders() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(blue, destroyer, 2)];
        let actor = choose_defender_actor(crate::action::BattleKind::Regular, None, &stacks, red).unwrap();
        assert_eq!(actor.id, blue.id);
    }

    #[test]
    fn choose_defender_actor_errors_when_no_defenders() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let stacks = vec![UnitStack::new(red, destroyer, 1)];
        assert_eq!(
            choose_defender_actor(crate::action::BattleKind::Regular, None, &stacks, red).unwrap_err(),
            CombatError::NoDefenderActor
        );
    }

    #[test]
    fn strategic_bombing_defender_actor_is_territory_owner() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        // Stacks include only the attacker — SBR still uses the owner, not stack presence.
        let stacks = vec![UnitStack::new(red, destroyer, 1)];
        let actor = choose_defender_actor(crate::action::BattleKind::StrategicBombing, Some(blue), &stacks, red).unwrap();
        assert_eq!(actor.id, blue.id);
    }

    #[test]
    fn strategic_bombing_defender_actor_errors_without_owner() {
        let loaded = sea_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        assert_eq!(
            choose_defender_actor(crate::action::BattleKind::StrategicBombing, None, &[], red).unwrap_err(),
            CombatError::NoDefenderActor
        );
    }

    const SUB: u16 = 1;
    const FIGHTER: u16 = 2;
    const STRIKE_BOAT: u16 = 3;

    fn submarine_unit() -> Unit {
        Unit::new(
            "Submarine",
            UnitDomain::Sea,
            CombatStats::new(2, 1, 2, 6),
            HitConstraint::Any,
            [
                UnitAbility::named(UnitAbilityTag::Submersible).suppressed(UnitAbilityTag::AntiSubmarine),
                UnitAbility::named(UnitAbilityTag::FirstStrike).suppressed(UnitAbilityTag::AntiSubmarine),
                UnitAbility::named(UnitAbilityTag::Passive),
                UnitAbility::immunity(UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![FIGHTER] })).suppressed(UnitAbilityTag::AntiSubmarine),
            ],
        )
    }

    fn strike_boat_unit() -> Unit {
        Unit::new(
            "StrikeBoat",
            UnitDomain::Sea,
            CombatStats::new(2, 2, 2, 8),
            HitConstraint::Any,
            [UnitAbility::named(UnitAbilityTag::FirstStrike)],
        )
    }

    fn asw_battle_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "asw",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![destroyer_unit(), submarine_unit(), fighter_unit(), strike_boat_unit()],
            vec![Territory::sea("Sea Zone")],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("asw battle ruleset")
    }

    #[test]
    fn active_submersible_without_enemy_asw() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(FIGHTER)));
        let stacks = vec![UnitStack::new(red, fighter, 1), UnitStack::new(blue, sub, 1)];

        assert!(with_active_submersible(&stacks, red).matches(&stacks[1]));
    }

    #[test]
    fn active_submersible_blocked_by_enemy_asw() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(blue, sub, 1)];

        assert!(!with_active_submersible(&stacks, red).matches(&stacks[1]));
    }

    #[test]
    fn suppressed_first_strike_excluded_from_first_strike_filter() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(blue, sub, 1)];

        assert!(!with_active_first_strike(&stacks, red).matches(&stacks[1]));
        assert!((!with_active_first_strike(&stacks, red)).matches(&stacks[1]));
    }

    #[test]
    fn active_first_strike_without_enemy_asw() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(FIGHTER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, fighter, 1), UnitStack::new(blue, sub, 1)];

        assert!(with_active_first_strike(&stacks, red).matches(&stacks[1]));
        assert!(!(!with_active_first_strike(&stacks, red)).matches(&stacks[1]));
    }

    #[test]
    fn ungated_first_strike_unaffected_by_enemy_asw() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let strike = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(STRIKE_BOAT)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(blue, strike, 1)];

        assert!(with_active_first_strike(&stacks, red).matches(&stacks[1]));
        assert!(!(!with_active_first_strike(&stacks, red)).matches(&stacks[1]));
    }

    #[test]
    fn air_hits_blocked_by_sub_immunity_without_asw() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(FIGHTER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, fighter, 1), UnitStack::new(blue, sub, 1)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(FIGHTER), 1);
        let casualties = vec![UnitStack::new(blue, sub, 1)];

        assert_eq!(validate_defender(&stacks, red, &hits, &casualties).unwrap_err(), CombatError::BadCasualties);
        validate_defender(&stacks, red, &hits, &[]).unwrap();
    }

    #[test]
    fn air_hits_assign_to_sub_when_enemy_asw_present() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(FIGHTER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(red, fighter, 1), UnitStack::new(blue, sub, 1)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(FIGHTER), 1);
        let casualties = vec![UnitStack::new(blue, sub, 1)];

        validate_defender(&stacks, red, &hits, &casualties).unwrap();
    }

    #[test]
    fn surface_hits_assign_to_sub_without_asw() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let strike = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(STRIKE_BOAT)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, strike, 1), UnitStack::new(blue, sub, 1)];
        let mut hits = CombatHits::default();
        add_unit_hits(&mut hits, UnitId::new(STRIKE_BOAT), 1);
        let casualties = vec![UnitStack::new(blue, sub, 1)];

        validate_defender(&stacks, red, &hits, &casualties).unwrap();
    }

    const INFANTRY: u16 = 0;
    const ARTILLERY: u16 = 1;

    fn infantry_unit() -> Unit {
        Unit::new("Infantry", UnitDomain::Land, CombatStats::new(1, 2, 1, 3), HitConstraint::Any, [])
    }

    fn artillery_unit() -> Unit {
        Unit::new(
            "Artillery",
            UnitDomain::Land,
            CombatStats::new(2, 2, 1, 4),
            HitConstraint::Any,
            [UnitAbility::support(
                crate::domain::api::openapi_gen::UnitAbilitySupportStat::Attack,
                1,
                1,
                UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![INFANTRY] }),
            )],
        )
    }

    fn support_battle_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "support",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![infantry_unit(), artillery_unit()],
            vec![Territory::land("Territory", 2, BLUE)],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("support battle ruleset")
    }

    #[test]
    fn artillery_supports_one_infantry_on_attack() {
        let loaded = support_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY)));
        let artillery = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(ARTILLERY)));
        let stacks = vec![
            UnitStack::new(red, infantry, 3),
            UnitStack::new(red, artillery, 1),
            UnitStack::new(blue, infantry, 1),
        ];
        let side: Vec<_> = stacks.filter_units(BattleSide::attacking(red)).collect();
        let segments = support_roll_segments(&side, &stacks, red, BattleSide::Attacker);

        assert_eq!(segments[0], vec![(1, 1)]);
        assert!(segments[1].is_empty());
    }

    #[test]
    fn support_does_not_apply_on_defense() {
        let loaded = support_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY)));
        let artillery = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(ARTILLERY)));
        let stacks = vec![
            UnitStack::new(red, infantry, 1),
            UnitStack::new(blue, infantry, 3),
            UnitStack::new(blue, artillery, 1),
        ];
        let side: Vec<_> = stacks.filter_units(BattleSide::defending(red)).collect();
        let segments = support_roll_segments(&side, &stacks, red, BattleSide::Defender);

        assert!(segments.iter().all(|seg| seg.is_empty()));
    }

    #[test]
    fn two_artillery_support_two_infantry() {
        let loaded = support_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let infantry = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(INFANTRY)));
        let artillery = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(ARTILLERY)));
        let stacks = vec![
            UnitStack::new(red, infantry, 5),
            UnitStack::new(red, artillery, 2),
            UnitStack::new(blue, infantry, 1),
        ];
        let side: Vec<_> = stacks.filter_units(BattleSide::attacking(red)).collect();
        let segments = support_roll_segments(&side, &stacks, red, BattleSide::Attacker);

        assert_eq!(segments[0], vec![(2, 1)]);
        assert!(segments[1].is_empty());
    }

    #[test]
    fn aa_1942_artillery_declares_support() {
        let loaded = crate::domain::loaded::LoadedRuleset::from_json(include_str!("../../config/aa_1942.json")).expect("aa_1942");
        let artillery = UnitDef::expect_from_wire(&loaded.catalogs, &(UnitId::new(1)));
        assert!(artillery.has_ability(UnitAbility::support(
            crate::domain::api::openapi_gen::UnitAbilitySupportStat::Attack,
            1,
            1,
            UnitFilter::UnitFilterInclude(UnitFilterInclude { include: vec![0] }),
        )));
    }

    fn battleship_unit() -> Unit {
        Unit::new(
            "Battleship",
            UnitDomain::Sea,
            CombatStats::new(4, 4, 2, 20),
            HitConstraint::Any,
            [UnitAbility::named(UnitAbilityTag::SustainDamage)],
        )
    }

    fn sustain_sea_loaded() -> LoadedRuleset {
        LoadedRuleset::from_parts(
            "sustain-sea",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![Power::new("Red", AXIS, 20), Power::new("Blue", ALLIES, 20)],
            vec![battleship_unit(), destroyer_unit()],
            vec![Territory::sea("Sea Zone")],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, crate::domain::api::openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .expect("sustain sea ruleset")
    }

    #[test]
    fn damage_intent_accepts_one_hit_on_undamaged_battleship() {
        let loaded = sustain_sea_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![UnitStack::new(red, battleship, 1), UnitStack::new(blue, battleship, 1)];
        let casualties = vec![UnitStack::new(blue, battleship, 1)];
        validate_defender(&stacks, red, &hits_any(1), &casualties).unwrap();
    }

    #[test]
    fn damage_intent_rejects_when_second_hit_still_absorbable() {
        let loaded = sustain_sea_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![UnitStack::new(red, battleship, 1), UnitStack::new(blue, battleship, 1)];
        let casualties = vec![UnitStack::new(blue, battleship, 1)];
        let err = validate_defender(&stacks, red, &hits_any(2), &casualties).unwrap_err();
        assert_eq!(err, CombatError::BadCasualties);
    }

    #[test]
    fn destroy_undamaged_intent_costs_two_hits() {
        let loaded = sustain_sea_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![UnitStack::new(red, battleship, 1), UnitStack::new(blue, battleship, 1)];
        let casualties = vec![UnitStack::new(blue, battleship, 1).with_sustain_damage(true)];
        validate_defender(&stacks, red, &hits_any(2), &casualties).unwrap();
    }

    #[test]
    fn destroy_damaged_battleship_costs_one_hit() {
        let loaded = sustain_sea_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let stacks = vec![
            UnitStack::new(red, battleship, 1),
            UnitStack::new(blue, battleship, 1).with_sustain_damage(true),
        ];
        let casualties = vec![UnitStack::new(blue, battleship, 1).with_sustain_damage(true)];
        validate_defender(&stacks, red, &hits_any(1), &casualties).unwrap();
    }

    #[test]
    fn undamaged_battleship_absorb_capacity_is_two() {
        let loaded = sustain_sea_loaded();
        let catalogs = &loaded.catalogs;
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let undamaged = UnitStack::new(blue, battleship, 1);
        let damaged = undamaged.with_sustain_damage(true);
        assert_eq!(undamaged.absorb_capacity(), 2);
        assert_eq!(damaged.absorb_capacity(), 1);
    }

    #[test]
    fn apply_casualty_damages_then_destroys_battleship() {
        use crate::action::BattleKind;
        use crate::domain::board_layer::BoardLayer;
        use crate::domain::catalog::TerritoryId;
        use crate::domain::stack::LayeredUnitStacks;
        use crate::domain::state::GameState;

        let loaded = sustain_sea_loaded();
        let catalogs = &loaded.catalogs;
        let mut state = GameState::from_loaded(catalogs, &loaded.ruleset);
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let battleship = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(0)));
        let sea = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(0)));

        state.add_stack(sea, UnitStack::new(red, battleship, 1)).unwrap();
        state.add_stack(sea, UnitStack::new(blue, battleship, 1)).unwrap();
        let mut battle = ActiveBattle::new(sea, BattleKind::Regular, blue);
        battle.attacker_hits = hits_any(1);
        state.active_battle = Some(battle);

        let damage = LayeredUnitStacks::from_layer(BoardLayer::Default, UnitStacks::single(UnitStack::new(blue, battleship, 1)));
        let stacks = state.active_battle_stacks_owned().unwrap();
        crate::action::combat::casualties::apply_defender(&mut state, &stacks, &damage).unwrap();

        let after_damage: Vec<_> = state.stacks_in(sea.id).iter().filter(|s| s.power.id == blue.id).cloned().collect();
        assert_eq!(after_damage.len(), 1);
        assert_eq!(after_damage[0].abilities.sustain_damage, Some(true));
        assert_eq!(after_damage[0].count, 1);

        state.active_battle.as_mut().unwrap().attacker_hits = hits_any(1);
        let destroy = LayeredUnitStacks::from_layer(
            BoardLayer::Default,
            UnitStacks::single(UnitStack::new(blue, battleship, 1).with_sustain_damage(true)),
        );
        let stacks = state.active_battle_stacks_owned().unwrap();
        crate::action::combat::casualties::apply_defender(&mut state, &stacks, &destroy).unwrap();

        assert!(!state.stacks_in(sea.id).iter().any(|s| s.power.id == blue.id));
    }
}
