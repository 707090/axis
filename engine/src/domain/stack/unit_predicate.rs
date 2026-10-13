use crate::domain::catalog::Resolve;
use std::ops::{BitAnd, BitOr, Not};

use super::unit_stack::UnitStack;
use super::unit_stacks::UnitStacks;
use crate::domain::api::openapi_gen::{UnitAbility, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{AllianceId, Catalogs, Power, PowerId};

/// Predicate over a [`UnitStack`] for filtering and direct checks.
///
/// `matches` takes `catalogs` explicitly (rather than the predicate holding its own) so that bare
/// values like `UnitAbilityTag::FirstStrike` or a plain `PowerId` can keep implementing `UnitPred`
/// directly and compose via `&`/`|`/`!` without ever needing a catalog at construction time --
/// only `filter_units` (and any direct `.matches(catalogs, ..)` call) needs one.
pub trait UnitPred {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool;
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum UnitPredicateKind {
    FromPower(PowerId),
    InAllianceWith(AllianceId),
    WithAbility(UnitAbility),
    InDomain(UnitDomain),
}

/// Leaf stack predicate (power, alliance, ability, or domain).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitPredicate {
    kind: UnitPredicateKind,
}

impl UnitPred for UnitPredicate {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        match &self.kind {
            UnitPredicateKind::FromPower(id) => stack.power == *id,
            UnitPredicateKind::InAllianceWith(alliance) => stack.power.resolve(&catalogs).alliance == *alliance,
            UnitPredicateKind::WithAbility(ability) => stack.unit.resolve(&catalogs).has_ability(ability.clone()),
            UnitPredicateKind::InDomain(domain) => stack.unit.resolve(&catalogs).domain == *domain,
        }
    }
}

impl From<PowerId> for UnitPredicate {
    fn from(power: PowerId) -> Self {
        UnitPredicate {
            kind: UnitPredicateKind::FromPower(power),
        }
    }
}

impl From<AllianceId> for UnitPredicate {
    fn from(alliance: AllianceId) -> Self {
        UnitPredicate {
            kind: UnitPredicateKind::InAllianceWith(alliance),
        }
    }
}

impl From<UnitDomain> for UnitPredicate {
    fn from(domain: UnitDomain) -> Self {
        UnitPredicate {
            kind: UnitPredicateKind::InDomain(domain),
        }
    }
}

impl From<UnitAbilityTag> for UnitPredicate {
    fn from(tag: UnitAbilityTag) -> Self {
        UnitAbility::from(tag).into()
    }
}

impl From<UnitAbility> for UnitPredicate {
    fn from(ability: UnitAbility) -> Self {
        UnitPredicate {
            kind: UnitPredicateKind::WithAbility(ability),
        }
    }
}

impl UnitPred for AllianceId {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        stack.power.resolve(&catalogs).alliance == *self
    }
}

impl UnitPred for PowerId {
    fn matches(&self, _catalogs: &Catalogs, stack: &UnitStack) -> bool {
        stack.power == *self
    }
}

impl UnitPred for UnitDomain {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        stack.unit.resolve(&catalogs).domain == *self
    }
}

impl UnitPred for UnitAbilityTag {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        stack.unit.resolve(&catalogs).has_ability(*self)
    }
}

impl UnitPred for UnitAbility {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        stack.unit.resolve(&catalogs).has_ability(self.clone())
    }
}

/// Predicate: stack belongs to the given power.
pub fn from_power(power: PowerId) -> UnitPredicate {
    UnitPredicate::from(power)
}

/// Predicate: stack's power shares an alliance with the given power.
pub fn in_alliance_with(power: Power) -> UnitPredicate {
    UnitPredicate::from(power.alliance)
}

/// Predicate: stack unit has the given ability.
pub fn with_ability(ability: impl Into<UnitAbility>) -> UnitPredicate {
    UnitPredicate::from(ability.into())
}

/// Predicate: stack unit is in the given domain.
pub fn in_domain(domain: UnitDomain) -> UnitPredicate {
    UnitPredicate::from(domain)
}

/// Attacker or defender role in a battle (relative to the attacking power).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize, o2o::o2o)]
#[map(crate::domain::api::openapi_gen::BattleSide)]
pub enum BattleSide {
    Attacker,
    Defender,
}

/// [`BattleSide`] bound to the battle attacker for [`UnitPred`] filtering.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BattleSidePred {
    side: BattleSide,
    attacker: PowerId,
}

impl BattleSide {
    pub fn enemy(self) -> Self {
        match self {
            BattleSide::Attacker => BattleSide::Defender,
            BattleSide::Defender => BattleSide::Attacker,
        }
    }

    /// Stacks fighting as the attacker (`attacker`).
    pub fn attacking(attacker: PowerId) -> BattleSidePred {
        BattleSidePred {
            side: BattleSide::Attacker,
            attacker,
        }
    }

    /// Stacks fighting as defenders against `attacker`.
    pub fn defending(attacker: PowerId) -> BattleSidePred {
        BattleSidePred {
            side: BattleSide::Defender,
            attacker,
        }
    }

    /// Bind this side to `attacker` for filtering.
    pub fn relative_to(self, attacker: PowerId) -> BattleSidePred {
        match self {
            BattleSide::Attacker => Self::attacking(attacker),
            BattleSide::Defender => Self::defending(attacker),
        }
    }
}

impl BattleSidePred {
    pub fn side(self) -> BattleSide {
        self.side
    }

    pub fn attacker(self) -> PowerId {
        self.attacker
    }
}

impl UnitPred for Power {
    fn matches(&self, _catalogs: &Catalogs, stack: &UnitStack) -> bool {
        stack.power == self.id
    }
}

impl UnitPred for BattleSidePred {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        match self.side {
            BattleSide::Attacker => self.attacker.matches(catalogs, stack),
            BattleSide::Defender => !self.attacker.resolve(catalogs).alliance.matches(catalogs, stack),
        }
    }
}

/// Whether the enemy of `holder_side` has a given suppressor tag in `stacks`.
pub fn enemy_has_suppressor<'a>(stacks: &'a [UnitStack], attacker: Power, holder_side: BattleSide) -> impl Fn(&Catalogs, UnitAbilityTag) -> bool + 'a {
    move |catalogs, tag| stacks.filter_units(catalogs, holder_side.enemy().relative_to(attacker.id) & tag).has_any()
}

/// Ability is present on the stack and currently active (not suppressed by the enemy side).
///
/// Holder side is inferred per stack relative to `attacker` (attacker vs defender).
#[derive(Clone, Debug)]
pub struct ActiveAbilityPred<'a> {
    stacks: &'a [UnitStack],
    attacker: PowerId,
    ability: UnitAbility,
}

impl<'a> ActiveAbilityPred<'a> {
    pub fn new(stacks: &'a [UnitStack], attacker: Power, ability: UnitAbilityTag) -> Self {
        Self {
            stacks,
            attacker: attacker.id,
            ability: ability.into(),
        }
    }
}

/// FirstStrike present and not suppressed by the enemy side (e.g. ASW).
pub fn with_active_first_strike<'a>(stacks: &'a [UnitStack], attacker: Power) -> ActiveAbilityPred<'a> {
    ActiveAbilityPred::new(stacks, attacker, UnitAbilityTag::FirstStrike)
}

/// Submersible present and not suppressed by the enemy side (e.g. ASW).
pub fn with_active_submersible<'a>(stacks: &'a [UnitStack], attacker: Power) -> ActiveAbilityPred<'a> {
    ActiveAbilityPred::new(stacks, attacker, UnitAbilityTag::Submersible)
}

impl UnitPred for ActiveAbilityPred<'_> {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        let holder_side = if BattleSide::attacking(self.attacker).matches(catalogs, stack) {
            BattleSide::Attacker
        } else {
            BattleSide::Defender
        };
        match stack.unit.resolve(&catalogs).get_ability(self.ability.clone()) {
            None => false,
            Some(ability) => match ability.suppressed_by {
                Some(suppressor) => !self.stacks.filter_units(catalogs, holder_side.enemy().relative_to(self.attacker) & suppressor).has_any(),
                None => true,
            },
        }
    }
}

/// Negation of an inner [`UnitPred`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NotPredicate<P> {
    pub(crate) inner: P,
}

impl<P: UnitPred> UnitPred for NotPredicate<P> {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        !self.inner.matches(catalogs, stack)
    }
}

/// Conjunction of two [`UnitPred`]s.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AndPredicate<L, R> {
    pub(crate) left: L,
    pub(crate) right: R,
}

impl<L: UnitPred, R: UnitPred> UnitPred for AndPredicate<L, R> {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        self.left.matches(catalogs, stack) && self.right.matches(catalogs, stack)
    }
}

/// Disjunction of two [`UnitPred`]s.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OrPredicate<L, R> {
    pub(crate) left: L,
    pub(crate) right: R,
}

impl<L: UnitPred, R: UnitPred> UnitPred for OrPredicate<L, R> {
    fn matches(&self, catalogs: &Catalogs, stack: &UnitStack) -> bool {
        self.left.matches(catalogs, stack) || self.right.matches(catalogs, stack)
    }
}

// Orphan rules forbid `impl<T: UnitPred> Not/BitAnd/BitOr for T`. Ops are implemented as
// blankets over the local wrapper types, plus an explicit list of other UnitPred LHS types.

impl<P: UnitPred> Not for NotPredicate<P> {
    type Output = NotPredicate<NotPredicate<P>>;
    fn not(self) -> Self::Output {
        NotPredicate { inner: self }
    }
}

impl<P: UnitPred, Rhs: UnitPred> BitAnd<Rhs> for NotPredicate<P> {
    type Output = AndPredicate<NotPredicate<P>, Rhs>;
    fn bitand(self, rhs: Rhs) -> Self::Output {
        AndPredicate { left: self, right: rhs }
    }
}

impl<P: UnitPred, Rhs: UnitPred> BitOr<Rhs> for NotPredicate<P> {
    type Output = OrPredicate<NotPredicate<P>, Rhs>;
    fn bitor(self, rhs: Rhs) -> Self::Output {
        OrPredicate { left: self, right: rhs }
    }
}

impl<L: UnitPred, R: UnitPred> Not for AndPredicate<L, R> {
    type Output = NotPredicate<AndPredicate<L, R>>;
    fn not(self) -> Self::Output {
        NotPredicate { inner: self }
    }
}

impl<L: UnitPred, R: UnitPred, Rhs: UnitPred> BitAnd<Rhs> for AndPredicate<L, R> {
    type Output = AndPredicate<AndPredicate<L, R>, Rhs>;
    fn bitand(self, rhs: Rhs) -> Self::Output {
        AndPredicate { left: self, right: rhs }
    }
}

impl<L: UnitPred, R: UnitPred, Rhs: UnitPred> BitOr<Rhs> for AndPredicate<L, R> {
    type Output = OrPredicate<AndPredicate<L, R>, Rhs>;
    fn bitor(self, rhs: Rhs) -> Self::Output {
        OrPredicate { left: self, right: rhs }
    }
}

impl<L: UnitPred, R: UnitPred> Not for OrPredicate<L, R> {
    type Output = NotPredicate<OrPredicate<L, R>>;
    fn not(self) -> Self::Output {
        NotPredicate { inner: self }
    }
}

impl<L: UnitPred, R: UnitPred, Rhs: UnitPred> BitAnd<Rhs> for OrPredicate<L, R> {
    type Output = AndPredicate<OrPredicate<L, R>, Rhs>;
    fn bitand(self, rhs: Rhs) -> Self::Output {
        AndPredicate { left: self, right: rhs }
    }
}

impl<L: UnitPred, R: UnitPred, Rhs: UnitPred> BitOr<Rhs> for OrPredicate<L, R> {
    type Output = OrPredicate<OrPredicate<L, R>, Rhs>;
    fn bitor(self, rhs: Rhs) -> Self::Output {
        OrPredicate { left: self, right: rhs }
    }
}

macro_rules! impl_unit_pred_bitops {
    ($ty:ty) => {
        impl Not for $ty {
            type Output = NotPredicate<$ty>;
            fn not(self) -> Self::Output {
                NotPredicate { inner: self }
            }
        }

        impl<Rhs: UnitPred> BitAnd<Rhs> for $ty {
            type Output = AndPredicate<$ty, Rhs>;
            fn bitand(self, rhs: Rhs) -> Self::Output {
                AndPredicate { left: self, right: rhs }
            }
        }

        impl<Rhs: UnitPred> BitOr<Rhs> for $ty {
            type Output = OrPredicate<$ty, Rhs>;
            fn bitor(self, rhs: Rhs) -> Self::Output {
                OrPredicate { left: self, right: rhs }
            }
        }
    };
}

macro_rules! impl_unit_pred_bitops_lt {
    ($ty:ident) => {
        impl<'a> Not for $ty<'a> {
            type Output = NotPredicate<$ty<'a>>;
            fn not(self) -> Self::Output {
                NotPredicate { inner: self }
            }
        }

        impl<'a, Rhs: UnitPred> BitAnd<Rhs> for $ty<'a> {
            type Output = AndPredicate<$ty<'a>, Rhs>;
            fn bitand(self, rhs: Rhs) -> Self::Output {
                AndPredicate { left: self, right: rhs }
            }
        }

        impl<'a, Rhs: UnitPred> BitOr<Rhs> for $ty<'a> {
            type Output = OrPredicate<$ty<'a>, Rhs>;
            fn bitor(self, rhs: Rhs) -> Self::Output {
                OrPredicate { left: self, right: rhs }
            }
        }
    };
}

impl_unit_pred_bitops!(UnitPredicate);
impl_unit_pred_bitops!(AllianceId);
impl_unit_pred_bitops!(PowerId);
impl_unit_pred_bitops!(Power);
impl_unit_pred_bitops!(UnitDomain);
impl_unit_pred_bitops!(UnitAbilityTag);
impl_unit_pred_bitops!(BattleSidePred);
impl_unit_pred_bitops_lt!(ActiveAbilityPred);

/// Filtered view of stacks matching a [`UnitPred`].
pub struct UnitFilter<'s, P: UnitPred> {
    catalogs: &'s Catalogs,
    iter: std::slice::Iter<'s, UnitStack>,
    pred: P,
}

impl<'s, P: UnitPred> UnitFilter<'s, P> {
    pub fn new(catalogs: &'s Catalogs, stacks: &'s [UnitStack], pred: P) -> Self {
        Self {
            catalogs,
            iter: stacks.iter(),
            pred,
        }
    }

    pub fn has_any(mut self) -> bool {
        self.next().is_some()
    }

    pub fn count_stacks(self) -> usize {
        self.count()
    }

    pub fn count_units(self) -> u16 {
        self.fold(0u16, |acc, stack| acc.saturating_add(stack.count))
    }

    pub fn collect_stacks(self) -> UnitStacks {
        UnitStacks::from_vec(self.cloned().collect())
    }
}

impl<'s, P: UnitPred> Iterator for UnitFilter<'s, P> {
    type Item = &'s UnitStack;

    fn next(&mut self) -> Option<Self::Item> {
        let catalogs = self.catalogs;
        let pred = &self.pred;
        self.iter.find(|stack| pred.matches(catalogs, stack))
    }
}

/// Extension methods for [`UnitStack`] slices and [`UnitStacks`].
pub trait UnitStackSlice {
    /// Filter stacks matching `pred`.
    fn filter_units<'s, P: UnitPred>(&'s self, catalogs: &'s Catalogs, pred: P) -> UnitFilter<'s, P>;
}

impl UnitStackSlice for [UnitStack] {
    fn filter_units<'s, P: UnitPred>(&'s self, catalogs: &'s Catalogs, pred: P) -> UnitFilter<'s, P> {
        UnitFilter::new(catalogs, self, pred)
    }
}

impl UnitStackSlice for UnitStacks {
    fn filter_units<'s, P: UnitPred>(&'s self, catalogs: &'s Catalogs, pred: P) -> UnitFilter<'s, P> {
        UnitFilter::new(catalogs, self.as_slice(), pred)
    }
}
