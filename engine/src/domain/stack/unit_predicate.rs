use std::ops::{BitAnd, BitOr, Not};

use super::unit_stack::UnitStack;
use super::unit_stacks::UnitStacks;
use crate::domain::api::openapi_gen::{UnitAbility, UnitAbilityTag, UnitDomain};
use crate::domain::catalog::{AllianceId, PowerDef, PowerId};

/// Predicate over a [`UnitStack`] for filtering and direct checks.
pub trait UnitPred {
    fn matches(&self, stack: &UnitStack<'_>) -> bool;

    /// Adapter for `slice.iter().filter(pred.for_iter())`.
    fn for_iter(&self) -> impl Fn(&&UnitStack<'_>) -> bool + '_ {
        |s| self.matches(s)
    }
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
    fn matches(&self, stack: &UnitStack<'_>) -> bool {
        match &self.kind {
            UnitPredicateKind::FromPower(id) => stack.power.id == *id,
            UnitPredicateKind::InAllianceWith(alliance) => stack.power.alliance == *alliance,
            UnitPredicateKind::WithAbility(ability) => stack.unit.has_ability(ability.clone()),
            UnitPredicateKind::InDomain(domain) => stack.unit.domain == *domain,
        }
    }
}

impl Not for UnitPredicate {
    type Output = NotPredicate<UnitPredicate>;
    fn not(self) -> Self::Output {
        NotPredicate { inner: self }
    }
}

impl<Rhs: UnitPred> BitAnd<Rhs> for UnitPredicate {
    type Output = AndPredicate<UnitPredicate, Rhs>;
    fn bitand(self, rhs: Rhs) -> Self::Output {
        AndPredicate { left: self, right: rhs }
    }
}

impl<Rhs: UnitPred> BitOr<Rhs> for UnitPredicate {
    type Output = OrPredicate<UnitPredicate, Rhs>;
    fn bitor(self, rhs: Rhs) -> Self::Output {
        OrPredicate { left: self, right: rhs }
    }
}

impl<'a> From<PowerDef<'a>> for UnitPredicate {
    fn from(power: PowerDef<'a>) -> Self {
        UnitPredicate {
            kind: UnitPredicateKind::FromPower(power.id),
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

impl<'a> UnitPred for PowerDef<'a> {
    fn matches(&self, stack: &UnitStack<'_>) -> bool {
        stack.power.id == self.id
    }
}

impl<'a, Rhs: UnitPred> BitAnd<Rhs> for PowerDef<'a> {
    type Output = AndPredicate<PowerDef<'a>, Rhs>;
    fn bitand(self, rhs: Rhs) -> Self::Output {
        AndPredicate { left: self, right: rhs }
    }
}

impl<'a, Rhs: UnitPred> BitOr<Rhs> for PowerDef<'a> {
    type Output = OrPredicate<PowerDef<'a>, Rhs>;
    fn bitor(self, rhs: Rhs) -> Self::Output {
        OrPredicate { left: self, right: rhs }
    }
}

impl<'a> Not for PowerDef<'a> {
    type Output = NotPredicate<PowerDef<'a>>;
    fn not(self) -> Self::Output {
        NotPredicate { inner: self }
    }
}

impl UnitPred for AllianceId {
    fn matches(&self, stack: &UnitStack<'_>) -> bool {
        stack.power.alliance == *self
    }
}

impl<Rhs: UnitPred> BitAnd<Rhs> for AllianceId {
    type Output = AndPredicate<AllianceId, Rhs>;
    fn bitand(self, rhs: Rhs) -> Self::Output {
        AndPredicate { left: self, right: rhs }
    }
}

impl<Rhs: UnitPred> BitOr<Rhs> for AllianceId {
    type Output = OrPredicate<AllianceId, Rhs>;
    fn bitor(self, rhs: Rhs) -> Self::Output {
        OrPredicate { left: self, right: rhs }
    }
}

impl Not for AllianceId {
    type Output = NotPredicate<AllianceId>;
    fn not(self) -> Self::Output {
        NotPredicate { inner: self }
    }
}

impl UnitPred for UnitDomain {
    fn matches(&self, stack: &UnitStack<'_>) -> bool {
        stack.unit.domain == *self
    }
}

impl UnitPred for UnitAbilityTag {
    fn matches(&self, stack: &UnitStack<'_>) -> bool {
        stack.unit.has_ability(*self)
    }
}

impl UnitPred for UnitAbility {
    fn matches(&self, stack: &UnitStack<'_>) -> bool {
        stack.unit.has_ability(self.clone())
    }
}

/// Predicate: stack belongs to the given power.
pub fn from_power(power: PowerDef<'_>) -> UnitPredicate {
    UnitPredicate::from(power)
}

/// Predicate: stack's power shares an alliance with the given power.
pub fn in_alliance_with(power: PowerDef<'_>) -> UnitPredicate {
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

/// Negation of an inner [`UnitPred`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NotPredicate<P> {
    pub(crate) inner: P,
}

impl<P: UnitPred> UnitPred for NotPredicate<P> {
    fn matches(&self, stack: &UnitStack<'_>) -> bool {
        !self.inner.matches(stack)
    }
}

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

/// Conjunction of two [`UnitPred`]s.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AndPredicate<L, R> {
    pub(crate) left: L,
    pub(crate) right: R,
}

impl<L: UnitPred, R: UnitPred> UnitPred for AndPredicate<L, R> {
    fn matches(&self, stack: &UnitStack<'_>) -> bool {
        self.left.matches(stack) && self.right.matches(stack)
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

/// Disjunction of two [`UnitPred`]s.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OrPredicate<L, R> {
    pub(crate) left: L,
    pub(crate) right: R,
}

impl<L: UnitPred, R: UnitPred> UnitPred for OrPredicate<L, R> {
    fn matches(&self, stack: &UnitStack<'_>) -> bool {
        self.left.matches(stack) || self.right.matches(stack)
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

/// Filtered view of stacks matching a [`UnitPred`].
pub struct UnitFilter<'a, 's, P: UnitPred> {
    iter: std::slice::Iter<'s, UnitStack<'a>>,
    pred: P,
}

impl<'a, 's, P: UnitPred> UnitFilter<'a, 's, P> {
    pub fn new(stacks: &'s [UnitStack<'a>], pred: P) -> Self {
        Self { iter: stacks.iter(), pred }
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

    pub fn collect_stacks(self) -> UnitStacks<'a> {
        UnitStacks::from_vec(self.cloned().collect())
    }
}

impl<'a, 's, P: UnitPred> Iterator for UnitFilter<'a, 's, P> {
    type Item = &'s UnitStack<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        self.iter.find(|stack| self.pred.matches(stack))
    }
}

/// Extension methods for [`UnitStack`] slices and [`UnitStacks`].
pub trait UnitStackSlice<'a> {
    /// Filter stacks matching `pred`.
    fn filter_units<'s, P: UnitPred>(&'s self, pred: P) -> UnitFilter<'a, 's, P>;
}

impl<'a> UnitStackSlice<'a> for [UnitStack<'a>] {
    fn filter_units<'s, P: UnitPred>(&'s self, pred: P) -> UnitFilter<'a, 's, P> {
        UnitFilter::new(self, pred)
    }
}

impl<'a> UnitStackSlice<'a> for UnitStacks<'a> {
    fn filter_units<'s, P: UnitPred>(&'s self, pred: P) -> UnitFilter<'a, 's, P> {
        UnitFilter::new(self.as_slice(), pred)
    }
}
