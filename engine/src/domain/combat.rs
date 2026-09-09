use std::collections::BTreeMap;

use super::catalog::{PowerDef, TerritoryDef, UnitDef, UnitId};
use super::stack::{UnitStack, UnitStacks, from_power, not_in_alliance_with, with_ability};
use crate::action::CombatError;
use crate::domain::api::openapi_gen::{HitConstraint, UnitAbilityTag, UnitDomain};

use crate::random::roll_hits;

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
    for stack in BattleSide::Defender.stacks_for_side(stacks, attacker) {
        match best {
            None => best = Some(stack.power),
            Some(current) if stack.power.id < current.id => best = Some(stack.power),
            Some(_) => {}
        }
    }
    best.ok_or(CombatError::NoDefenderActor)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BattleSide {
    Attacker,
    Defender,
}

impl BattleSide {
    pub fn enemy(self) -> Self {
        match self {
            BattleSide::Attacker => BattleSide::Defender,
            BattleSide::Defender => BattleSide::Attacker,
        }
    }

    pub fn includes(self, stack: &UnitStack<'_>, attacker: PowerDef<'_>) -> bool {
        match self {
            BattleSide::Attacker => from_power(attacker)(stack),
            BattleSide::Defender => not_in_alliance_with(attacker)(stack),
        }
    }

    pub fn stacks_for_side<'a, 'b>(self, stacks: &'a [UnitStack<'b>], attacker: PowerDef<'a>) -> impl Iterator<Item = &'a UnitStack<'b>> + 'a {
        stacks.iter().filter(move |s| self.includes(s, attacker))
    }
}

/// True when any stack on `side` has the given ability tag (catalog presence).
pub fn side_has_ability_tag<'a>(stacks: &[UnitStack<'a>], attacker: PowerDef<'a>, side: BattleSide, tag: UnitAbilityTag) -> bool {
    side.stacks_for_side(stacks, attacker).any(|s| s.unit.has_ability(tag))
}

fn enemy_has_suppressor<'a>(stacks: &'a [UnitStack<'_>], attacker: PowerDef<'a>, holder_side: BattleSide) -> impl Fn(UnitAbilityTag) -> bool + 'a {
    move |tag| side_has_ability_tag(stacks, attacker, holder_side.enemy(), tag)
}

/// Eligible submersible stacks for `side` when Submersible is active (not suppressed by enemy ASW).
pub fn eligible_submerge<'a>(stacks: &[UnitStack<'a>], attacker: PowerDef<'a>, side: BattleSide) -> UnitStacks<'a> {
    let enemy_has = enemy_has_suppressor(stacks, attacker, side);
    UnitStacks::from_vec(side.stacks_for_side(stacks, attacker).filter(|s| s.unit.ability_active(UnitAbilityTag::Submersible, &enemy_has)).cloned().collect())
}

/// Eligible submerge selection for the current attacker/defender submerge phase (Default layer).
///
/// Empty outside submerge phases or when no active battle / no eligible subs.
pub fn eligible_submerge_stacks<'a>(state: &'a crate::domain::state::GameState<'a>) -> crate::domain::stack::LayeredUnitStacks<'a> {
    use crate::action::TurnPhase;
    use crate::domain::board_layer::BoardLayer;
    use crate::domain::stack::LayeredUnitStacks;

    let side = match state.phase {
        TurnPhase::CombatAttackerSubmerge => BattleSide::Attacker,
        TurnPhase::CombatDefenderSubmerge => BattleSide::Defender,
        _ => return LayeredUnitStacks::new(),
    };
    let Some(battle_stacks) = state.active_battle_stacks() else {
        return LayeredUnitStacks::new();
    };
    LayeredUnitStacks::from_layer(BoardLayer::Default, eligible_submerge(battle_stacks, state.current_power(), side))
}

/// Stacks whose FirstStrike ability is currently active against the enemy side.
pub fn with_active_first_strike<'a>(stacks: &'a [UnitStack<'_>], attacker: PowerDef<'a>) -> impl Fn(&UnitStack<'_>) -> bool + 'a {
    move |stack| {
        let holder_side = if BattleSide::Attacker.includes(stack, attacker) {
            BattleSide::Attacker
        } else {
            BattleSide::Defender
        };
        let enemy_has = enemy_has_suppressor(stacks, attacker, holder_side);
        stack.unit.ability_active(UnitAbilityTag::FirstStrike, &enemy_has)
    }
}

/// Stacks that should fire in general combat (FirstStrike absent or currently suppressed).
pub fn without_active_first_strike<'a>(stacks: &'a [UnitStack<'_>], attacker: PowerDef<'a>) -> impl Fn(&UnitStack<'_>) -> bool + 'a {
    let active = with_active_first_strike(stacks, attacker);
    move |stack| !active(stack)
}

/// True when defending AAA can fire: before round-1 combat, AAA present, and attacking air present.
pub fn aaa_can_fire<'a>(stacks: &[UnitStack<'a>], attacker: PowerDef<'a>, round: u16) -> bool {
    round == 1
        && stacks.iter().filter(|s| not_in_alliance_with(attacker)(s)).filter(|s| with_ability(UnitAbilityTag::AntiAircraft)(s)).next().is_some()
        && stacks.iter().filter(|s| from_power(attacker)(s)).filter(|s| s.unit.domain == UnitDomain::Air).next().is_some()
}

/// AAA opening fire: each gun rolls up to 3 dice, total dice capped by attacking air.
///
/// Hits are recorded per AAA firer unit id as defender hits (against the attacker).
/// AAA casualty phases restrict assignment to air units; do not rely on firer hit_constraint.
pub fn roll_aaa<'a>(stacks: &[UnitStack<'a>], seed: &mut u64, attacker: PowerDef<'a>) -> CombatHits {
    let attacking_aircraft: u16 = stacks.iter().filter(|s| from_power(attacker)(s)).filter(|s| s.unit.domain == UnitDomain::Air).map(|s| s.count).sum();
    let aaa_stacks: Vec<_> =
        stacks.iter().filter(|s| not_in_alliance_with(attacker)(s)).filter(|s| with_ability(UnitAbilityTag::AntiAircraft)(s)).cloned().collect();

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

fn add_unit_hits(hits: &mut CombatHits, unit: UnitId, count: u16) {
    if count == 0 {
        return;
    }
    *hits.by_unit.entry(unit).or_insert(0) += count;
}

pub fn roll_side<'a>(stacks: &[UnitStack<'a>], seed: &mut u64, attacker: PowerDef<'a>, side: BattleSide) -> CombatHits {
    let mut hits = CombatHits::default();
    let side_stacks: Vec<&UnitStack<'a>> = side.stacks_for_side(stacks, attacker).collect();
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

pub fn eligible_casualties<'a>(stacks: &[UnitStack<'a>], attacker: PowerDef<'a>, side: BattleSide) -> UnitStacks<'a> {
    UnitStacks::from_vec(side.stacks_for_side(stacks, attacker).cloned().collect())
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
        let eligible = eligible_casualties(layer_stacks, attacker, required.side);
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
    let eligible_stacks: Vec<_> = eligible_casualties(stacks, attacker, BattleSide::Defender).iter().cloned().collect();
    let mut eligible = UnitStacks::from_vec(eligible_stacks);
    let mut slots = Vec::new();
    for stack in casualties {
        if from_power(attacker)(stack) || stack.power.alliance == attacker.alliance {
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
    let eligible_stacks: Vec<_> = eligible_casualties(stacks, attacker, BattleSide::Attacker)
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
    fn eligible_submerge_without_enemy_asw() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let fighter = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(FIGHTER)));
        let stacks = vec![UnitStack::new(red, fighter, 1), UnitStack::new(blue, sub, 1)];

        let eligible = eligible_submerge(&stacks, red, BattleSide::Defender);
        assert_eq!(eligible.len(), 1);
        assert_eq!(eligible.iter().next().unwrap().unit.id, UnitId::new(SUB));
    }

    #[test]
    fn eligible_submerge_blocked_by_enemy_asw() {
        let loaded = asw_battle_loaded();
        let catalogs = &loaded.catalogs;
        let red = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(RED)));
        let blue = PowerDef::expect_from_wire(&catalogs, &(PowerId::new(BLUE)));
        let destroyer = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(DESTROYER)));
        let sub = UnitDef::expect_from_wire(&catalogs, &(UnitId::new(SUB)));
        let stacks = vec![UnitStack::new(red, destroyer, 1), UnitStack::new(blue, sub, 1)];

        assert!(eligible_submerge(&stacks, red, BattleSide::Defender).is_empty());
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

        assert!(!with_active_first_strike(&stacks, red)(&stacks[1]));
        assert!(without_active_first_strike(&stacks, red)(&stacks[1]));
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

        assert!(with_active_first_strike(&stacks, red)(&stacks[1]));
        assert!(!without_active_first_strike(&stacks, red)(&stacks[1]));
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

        assert!(with_active_first_strike(&stacks, red)(&stacks[1]));
        assert!(!without_active_first_strike(&stacks, red)(&stacks[1]));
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
        let side: Vec<_> = BattleSide::Attacker.stacks_for_side(&stacks, red).collect();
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
        let side: Vec<_> = BattleSide::Defender.stacks_for_side(&stacks, red).collect();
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
        let side: Vec<_> = BattleSide::Attacker.stacks_for_side(&stacks, red).collect();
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
