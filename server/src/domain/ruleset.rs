use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::board::Board;
use crate::catalog::{AllianceId, PowerId, TerritoryId, UnitId};
use crate::openapi_gen;
use crate::power::{Alliance, Power};
use crate::stack::{
    AircraftStack, CarrierStack, GenericStack, PlacedUnitStacks, UnitStack, UnitStacks,
};
use crate::territory::{Territory, TerritoryKind};
use crate::unit::{Unit, UnitDomain, ability_transport};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogKind {
    Alliance,
    Power,
    Unit,
    Territory,
}

impl fmt::Display for CatalogKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            CatalogKind::Alliance => "alliance",
            CatalogKind::Power => "power",
            CatalogKind::Unit => "unit",
            CatalogKind::Territory => "territory",
        };
        f.write_str(label)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValidateError {
    NoValues {
        kind: CatalogKind,
    },
    DuplicateName {
        kind: CatalogKind,
        name: String,
    },
    UnknownAlliance {
        power: PowerId,
        alliance: AllianceId,
    },
    UnknownAllianceId(AllianceId),
    UnknownOriginalOwner {
        territory: TerritoryId,
        power: PowerId,
    },
    UnknownTerritory(TerritoryId),
    UnknownPower(PowerId),
    UnknownUnit(UnitId),
    SelfAdjacency(TerritoryId),
    DuplicateConnection {
        a: TerritoryId,
        b: TerritoryId,
    },
    DomainMismatch {
        unit: UnitId,
        domain: UnitDomain,
        territory: TerritoryId,
        kind: TerritoryKind,
    },
    ZeroStackCount {
        territory: TerritoryId,
        stack: openapi_gen::UnitStack,
    },
    /// Two setup stacks in the same territory (or carrier cargo) would merge at runtime.
    MergibleSetupStacks {
        territory: TerritoryId,
        a: openapi_gen::UnitStack,
        b: openapi_gen::UnitStack,
    },
    /// `geometry.labels` length must match the territory catalog.
    GeometryLabelCount {
        labels: usize,
        territories: usize,
    },
    GeometryLabelLength {
        index: usize,
        len: usize,
    },
    EdgeLength {
        index: usize,
        len: usize,
    },
    ValueOutOfRange {
        field: &'static str,
        value: u16,
    },
}

impl fmt::Display for ValidateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValidateError::NoValues { kind } => {
                write!(f, "no {kind} values provided")
            }
            ValidateError::DuplicateName { kind, name } => {
                write!(f, "duplicate {kind} name `{name}`")
            }
            ValidateError::UnknownAlliance { power, alliance } => {
                write!(
                    f,
                    "power `{power}` references unknown alliance `{alliance}`"
                )
            }
            ValidateError::UnknownAllianceId(id) => write!(f, "unknown alliance `{id}`"),
            ValidateError::UnknownOriginalOwner { territory, power } => {
                write!(
                    f,
                    "territory `{territory}` has unknown original owner `{power}`"
                )
            }
            ValidateError::UnknownTerritory(id) => {
                write!(f, "unknown territory `{id}`")
            }
            ValidateError::UnknownPower(id) => write!(f, "unknown power `{id}`"),
            ValidateError::UnknownUnit(id) => write!(f, "unknown unit type `{id}`"),
            ValidateError::SelfAdjacency(id) => {
                write!(f, "territory `{id}` cannot be adjacent to itself")
            }
            ValidateError::DuplicateConnection { a, b } => {
                write!(f, "duplicate connection between `{a}` and `{b}`")
            }
            ValidateError::DomainMismatch {
                unit,
                domain,
                territory,
                kind,
            } => {
                write!(
                    f,
                    "{domain:?} unit `{unit}` cannot be placed on {kind:?} territory `{territory}`"
                )
            }
            ValidateError::ZeroStackCount { territory, stack } => {
                write!(
                    f,
                    "stack of `{}` for `{}` in `{territory}` has count 0",
                    crate::api_convert::wire_stack_unit(stack),
                    crate::api_convert::wire_stack_power(stack),
                )
            }
            ValidateError::MergibleSetupStacks { territory, a, b } => {
                write!(
                    f,
                    "mergible setup stacks in `{territory}`: `{}`×{} and `{}`×{} for power `{}` (combine into one placement)",
                    crate::api_convert::wire_stack_unit(a),
                    crate::api_convert::wire_stack_count(a),
                    crate::api_convert::wire_stack_unit(b),
                    crate::api_convert::wire_stack_count(b),
                    crate::api_convert::wire_stack_power(a),
                )
            }
            ValidateError::GeometryLabelCount {
                labels,
                territories,
            } => {
                write!(
                    f,
                    "geometry has {labels} label(s) but {territories} territor(ies)"
                )
            }
            ValidateError::GeometryLabelLength { index, len } => {
                write!(
                    f,
                    "geometry label {index} must be a pair, got {len} entries"
                )
            }
            ValidateError::EdgeLength { index, len } => {
                write!(f, "edge {index} must be a pair, got {len} entries")
            }
            ValidateError::ValueOutOfRange { field, value } => {
                write!(f, "catalog field `{field}` value {value} exceeds u8::MAX")
            }
        }
    }
}

impl std::error::Error for ValidateError {}

#[derive(Debug)]
pub enum RulesetLoadError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Invalid(Vec<ValidateError>),
}

impl fmt::Display for RulesetLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RulesetLoadError::Io(err) => write!(f, "failed to read ruleset file: {err}"),
            RulesetLoadError::Json(err) => write!(f, "failed to parse ruleset JSON: {err}"),
            RulesetLoadError::Invalid(errors) => {
                write!(f, "ruleset failed validation ({} errors)", errors.len())?;
                for err in errors {
                    write!(f, "\n  - {err}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for RulesetLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RulesetLoadError::Io(err) => Some(err),
            RulesetLoadError::Json(err) => Some(err),
            RulesetLoadError::Invalid(_) => None,
        }
    }
}

impl From<std::io::Error> for RulesetLoadError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for RulesetLoadError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

/// Presentation layout for the board map (ignored by game rules).
pub use crate::openapi_gen::BoardGeometry;

#[derive(Clone, Debug, PartialEq)]
pub struct Ruleset {
    pub name: String,
    pub alliances: Vec<Alliance>,
    pub powers: Vec<Power>,
    pub units: Vec<Unit>,
    pub board: Board,
    pub setup: BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
    pub geometry: Option<BoardGeometry>,
}

impl Ruleset {
    pub fn from_json(json: &str) -> Result<Self, RulesetLoadError> {
        let file: openapi_gen::RulesetFile = serde_json::from_str(json)?;
        crate::api_convert::ruleset_from_openapi(file).map_err(RulesetLoadError::Invalid)
    }

    pub fn from_json_slice(json: &[u8]) -> Result<Self, RulesetLoadError> {
        let file: openapi_gen::RulesetFile = serde_json::from_slice(json)?;
        crate::api_convert::ruleset_from_openapi(file).map_err(RulesetLoadError::Invalid)
    }

    pub fn from_json_path(path: impl AsRef<std::path::Path>) -> Result<Self, RulesetLoadError> {
        let json = std::fs::read_to_string(path)?;
        Self::from_json(&json)
    }

    pub fn to_file(&self) -> openapi_gen::RulesetFile {
        crate::api_convert::ruleset_to_openapi(self)
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&self.to_file())
    }

    pub fn from_catalogs<E, A, B, P, T>(
        name: impl Into<String>,
        alliances: Vec<Alliance>,
        powers: Vec<Power>,
        units: Vec<Unit>,
        territories: Vec<Territory>,
        edges: E,
        stacks: P,
    ) -> Result<Self, Vec<ValidateError>>
    where
        E: IntoIterator<Item = (A, B)>,
        A: Into<TerritoryId>,
        B: Into<TerritoryId>,
        P: IntoIterator<Item = (T, openapi_gen::UnitStack)>,
        T: Into<TerritoryId>,
    {
        let mut errors = Vec::new();
        let edges: Vec<(TerritoryId, TerritoryId)> = edges
            .into_iter()
            .map(|(a, b)| (a.into(), b.into()))
            .collect();
        if alliances.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Alliance,
            });
        }
        if powers.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Power,
            });
        }
        if units.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Unit,
            });
        }
        if territories.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Territory,
            });
        }
        check_unique_names(
            CatalogKind::Alliance,
            alliances.iter().map(|alliance| alliance.name.as_str()),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Power,
            powers.iter().map(|power| power.name.as_str()),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Unit,
            units.iter().map(|unit| unit.name.as_str()),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Territory,
            territories.iter().map(Territory::name),
            &mut errors,
        );
        errors.extend(edge_errors(territories.len(), &edges));

        let mut setup: BTreeMap<TerritoryId, openapi_gen::UnitStacks> = BTreeMap::new();
        for (territory, stack) in stacks {
            if crate::api_convert::wire_stack_count(&stack) > 0 {
                setup
                    .entry(territory.into())
                    .or_default()
                    .push(Box::new(stack));
            }
        }

        let ruleset = Self {
            name: name.into(),
            alliances,
            powers,
            units,
            board: Board::new(territories, edges),
            setup,
            geometry: None,
        };

        errors.extend(ruleset.reference_errors());
        if errors.is_empty() {
            Ok(ruleset)
        } else {
            Err(errors)
        }
    }

    pub fn validate(&self) -> Result<(), Vec<ValidateError>> {
        let mut errors = Vec::new();
        if self.alliances.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Alliance,
            });
        }
        if self.powers.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Power,
            });
        }
        if self.units.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Unit,
            });
        }
        if self.board.territories.is_empty() {
            errors.push(ValidateError::NoValues {
                kind: CatalogKind::Territory,
            });
        }
        check_unique_names(
            CatalogKind::Alliance,
            self.alliances.iter().map(|alliance| alliance.name.as_str()),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Power,
            self.powers.iter().map(|power| power.name.as_str()),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Unit,
            self.units.iter().map(|unit| unit.name.as_str()),
            &mut errors,
        );
        check_unique_names(
            CatalogKind::Territory,
            self.board.territories.iter().map(Territory::name),
            &mut errors,
        );
        errors.extend(self.reference_errors());
        errors.extend(self.geometry_errors());
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub fn iter_alliances(&self) -> impl Iterator<Item = (AllianceId, &Alliance)> {
        self.alliances
            .iter()
            .enumerate()
            .map(|(index, alliance)| (AllianceId::from_index(index), alliance))
    }

    pub fn iter_powers(&self) -> impl Iterator<Item = (PowerId, &Power)> {
        self.powers
            .iter()
            .enumerate()
            .map(|(index, power)| (PowerId::from_index(index), power))
    }

    pub fn iter_units(&self) -> impl Iterator<Item = (UnitId, &Unit)> {
        self.units
            .iter()
            .enumerate()
            .map(|(index, unit)| (UnitId::from_index(index), unit))
    }

    pub fn alliance(&self, id: AllianceId) -> Result<&Alliance, ValidateError> {
        self.alliances
            .get(id.as_usize())
            .ok_or(ValidateError::UnknownAllianceId(id))
    }

    pub fn power(&self, id: PowerId) -> Result<&Power, ValidateError> {
        self.powers
            .get(id.as_usize())
            .ok_or(ValidateError::UnknownPower(id))
    }

    pub fn unit(&self, id: UnitId) -> Result<&Unit, ValidateError> {
        self.units
            .get(id.as_usize())
            .ok_or(ValidateError::UnknownUnit(id))
    }

    pub fn territory(&self, id: TerritoryId) -> Result<&Territory, ValidateError> {
        self.board
            .territory(id)
            .ok_or(ValidateError::UnknownTerritory(id))
    }

    /// Infallible catalog access for ids already known to belong to this ruleset
    /// (engine-originated or previously resolved). Panics on a bad id.
    pub fn power_at(&self, id: PowerId) -> &Power {
        self.powers
            .get(id.as_usize())
            .unwrap_or_else(|| panic!("unknown power `{id}` after validation"))
    }

    pub fn unit_at(&self, id: UnitId) -> &Unit {
        self.units
            .get(id.as_usize())
            .unwrap_or_else(|| panic!("unknown unit `{id}` after validation"))
    }

    pub fn territory_at(&self, id: TerritoryId) -> &Territory {
        self.board
            .territory(id)
            .unwrap_or_else(|| panic!("unknown territory `{id}` after validation"))
    }

    /// Recover the catalog id for a territory borrowed from this ruleset.
    pub fn territory_id(&self, territory: &Territory) -> TerritoryId {
        self.board
            .territories
            .iter()
            .position(|entry| std::ptr::eq(entry, territory))
            .map(TerritoryId::from_index)
            .expect("territory reference is not from this ruleset")
    }

    /// Recover the catalog id for a unit type borrowed from this ruleset.
    pub fn unit_id(&self, unit: &Unit) -> UnitId {
        self.units
            .iter()
            .position(|entry| std::ptr::eq(entry, unit))
            .map(UnitId::from_index)
            .expect("unit reference is not from this ruleset")
    }

    /// Recover the catalog id for a power borrowed from this ruleset.
    pub fn power_id(&self, power: &Power) -> PowerId {
        self.powers
            .iter()
            .position(|entry| std::ptr::eq(entry, power))
            .map(PowerId::from_index)
            .expect("power reference is not from this ruleset")
    }

    /// The next power in catalog order after `power`, wrapping to the first.
    pub fn next_power_after(&self, power: &Power) -> &Power {
        let next = (self.power_id(power).as_usize() + 1) % self.powers.len();
        &self.powers[next]
    }

    /// Resolve a wire stack into lifetime-resolved catalog references.
    pub fn resolve_stack<'a>(
        &'a self,
        stack: &openapi_gen::UnitStack,
    ) -> Result<UnitStack<'a>, ValidateError> {
        Ok(match stack {
            openapi_gen::UnitStack::UnitStackGeneric(stack) => UnitStack::Generic(GenericStack {
                power: self.power(PowerId::new(stack.power))?,
                unit: self.unit(UnitId::new(stack.unit))?,
                count: stack.count,
                moved: stack.moved.unwrap_or(false),
            }),
            openapi_gen::UnitStack::UnitStackCarrier(stack) => UnitStack::Carrier(CarrierStack {
                power: self.power(PowerId::new(stack.power))?,
                unit: self.unit(UnitId::new(stack.unit))?,
                cargo: self.resolve_stacks(stack.cargo.as_ref())?,
                moved: stack.moved.unwrap_or(false),
            }),
            openapi_gen::UnitStack::UnitStackAircraft(stack) => {
                UnitStack::Aircraft(AircraftStack {
                    stack: GenericStack {
                        power: self.power(PowerId::new(stack.stack.power))?,
                        unit: self.unit(UnitId::new(stack.stack.unit))?,
                        count: stack.stack.count,
                        moved: stack.stack.moved.unwrap_or(false),
                    },
                    fuel: stack.fuel,
                })
            }
        })
    }

    /// Resolve wire stacks into lifetime-resolved catalog references.
    pub fn resolve_stacks<'a>(
        &'a self,
        stacks: &openapi_gen::UnitStacks,
    ) -> Result<UnitStacks<'a>, ValidateError> {
        let mut out = UnitStacks::new();
        for stack in stacks.iter() {
            if crate::api_convert::wire_stack_count(stack) > 0 {
                out.push(self.resolve_stack(stack)?);
            }
        }
        Ok(out)
    }

    /// Encode a lifetime-resolved stack as a wire model.
    pub fn stack_to_wire(&self, stack: &UnitStack<'_>) -> openapi_gen::UnitStack {
        match stack {
            UnitStack::Generic(s) => {
                openapi_gen::UnitStack::UnitStackGeneric(openapi_gen::UnitStackGeneric {
                    power: self.power_id(s.power).get(),
                    unit: self.unit_id(s.unit).get(),
                    count: s.count,
                    moved: Some(s.moved),
                })
            }
            UnitStack::Carrier(s) => {
                openapi_gen::UnitStack::UnitStackCarrier(Box::new(openapi_gen::UnitStackCarrier {
                    power: self.power_id(s.power).get(),
                    unit: self.unit_id(s.unit).get(),
                    cargo: Box::new(self.stacks_ids(&s.cargo)),
                    moved: Some(s.moved),
                }))
            }
            UnitStack::Aircraft(s) => {
                openapi_gen::UnitStack::UnitStackAircraft(openapi_gen::UnitStackAircraft {
                    stack: openapi_gen::GenericStack {
                        power: self.power_id(s.stack.power).get(),
                        unit: self.unit_id(s.stack.unit).get(),
                        count: s.stack.count,
                        moved: Some(s.stack.moved),
                    },
                    fuel: s.fuel,
                })
            }
        }
    }

    /// Encode lifetime-resolved stacks as wire models.
    pub fn stacks_ids(&self, stacks: &UnitStacks<'_>) -> openapi_gen::UnitStacks {
        stacks
            .iter()
            .filter(|stack| stack.count() > 0)
            .map(|stack| Box::new(self.stack_to_wire(stack)))
            .collect()
    }

    /// Resolve wire-format territory placements into catalog references.
    pub fn resolve_placed_stacks<'a>(
        &'a self,
        placements: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
    ) -> Result<PlacedUnitStacks<'a>, ValidateError> {
        let mut placed = PlacedUnitStacks::new();
        for (territory_id, stacks) in placements {
            // Ensure the territory id is valid before accepting placements there.
            let _ = self.territory(*territory_id)?;
            let stacks = self.resolve_stacks(stacks)?;
            for stack in stacks {
                placed.merge(*territory_id, stack);
            }
        }
        Ok(placed)
    }

    /// Encode lifetime-resolved territory placements as wire-format stacks.
    pub fn placed_stacks_ids(
        &self,
        placed: &PlacedUnitStacks<'_>,
    ) -> openapi_gen::MobilizationActionPlacements {
        crate::api_convert::mobilization_placements_to_openapi(
            &placed
                .iter()
                .map(|(territory, stacks)| (territory, self.stacks_ids(stacks)))
                .collect(),
        )
    }

    fn has_alliance(&self, id: AllianceId) -> bool {
        self.alliance(id).is_ok()
    }

    fn has_power(&self, id: PowerId) -> bool {
        self.power(id).is_ok()
    }

    pub(crate) fn geometry_errors(&self) -> Vec<ValidateError> {
        let Some(geometry) = &self.geometry else {
            return Vec::new();
        };
        let territories = self.board.territories.len();
        let labels = geometry.labels.len();
        if labels != territories {
            vec![ValidateError::GeometryLabelCount {
                labels,
                territories,
            }]
        } else {
            Vec::new()
        }
    }

    fn reference_errors(&self) -> Vec<ValidateError> {
        let mut errors = Vec::new();

        for (power_id, power) in self.iter_powers() {
            let alliance = AllianceId::new(power.alliance);
            if !self.has_alliance(alliance) {
                errors.push(ValidateError::UnknownAlliance {
                    power: power_id,
                    alliance,
                });
            }
        }

        for (territory_id, territory) in self.board.iter() {
            if let Some(owner) = territory.original_owner() {
                if !self.has_power(owner) {
                    errors.push(ValidateError::UnknownOriginalOwner {
                        territory: territory_id,
                        power: owner,
                    });
                }
            }
        }

        for (territory_id, stacks) in &self.setup {
            collect_mergible_setup_errors(*territory_id, stacks, &mut errors);
            for stack in stacks.iter() {
                if crate::api_convert::wire_stack_count(stack) == 0 {
                    errors.push(ValidateError::ZeroStackCount {
                        territory: *territory_id,
                        stack: stack.as_ref().clone(),
                    });
                }
                let power = crate::api_convert::wire_stack_power(stack);
                if !self.has_power(power) {
                    errors.push(ValidateError::UnknownPower(power));
                }
                let unit_id = crate::api_convert::wire_stack_unit(stack);
                let Ok(unit) = self.unit(unit_id) else {
                    errors.push(ValidateError::UnknownUnit(unit_id));
                    continue;
                };
                let Ok(territory) = self.territory(*territory_id) else {
                    errors.push(ValidateError::UnknownTerritory(*territory_id));
                    continue;
                };
                if !unit.domain.allowed_on(territory.kind()) {
                    errors.push(ValidateError::DomainMismatch {
                        unit: unit_id,
                        domain: unit.domain,
                        territory: *territory_id,
                        kind: territory.kind(),
                    });
                }
            }
        }

        errors
    }

    /// Tiny fictional board for examples and tests — not an official map.
    pub fn example_tiny() -> Self {
        use crate::territory::TerritoryTrait;
        use crate::unit::{CombatStats, HitConstraint};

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

        Self::from_catalogs(
            "tiny",
            vec![Alliance::new("Axis"), Alliance::new("Allies")],
            vec![
                Power::new("Red Empire", AXIS, 20),
                Power::new("Blue Republic", ALLIES, 18),
            ],
            vec![
                Unit::new(
                    "Infantry",
                    UnitDomain::Land,
                    CombatStats::new(1, 2, 1, 3),
                    HitConstraint::Any,
                    [],
                ),
                Unit::new(
                    "Fighter",
                    UnitDomain::Air,
                    CombatStats::new(3, 4, 4, 10),
                    HitConstraint::NonSubmersible,
                    [],
                ),
                Unit::new(
                    "Transport",
                    UnitDomain::Sea,
                    CombatStats::new(0, 0, 2, 7),
                    HitConstraint::Any,
                    [ability_transport(2)],
                ),
            ],
            vec![
                Territory::land("Eastland", 3, RED)
                    .with_trait(TerritoryTrait::VictoryCity)
                    .with_trait(TerritoryTrait::Capital),
                Territory::land("Westland", 2, BLUE).with_trait(TerritoryTrait::Capital),
                Territory::sea("Narrow Sea"),
            ],
            vec![(EASTLAND, NARROW_SEA), (WESTLAND, NARROW_SEA)],
            vec![
                (
                    EASTLAND,
                    crate::api_convert::wire_stack_new(RED, INFANTRY, 3),
                ),
                (
                    EASTLAND,
                    crate::api_convert::wire_stack_new(RED, FIGHTER, 1),
                ),
                (
                    WESTLAND,
                    crate::api_convert::wire_stack_new(BLUE, INFANTRY, 2),
                ),
                (
                    NARROW_SEA,
                    crate::api_convert::wire_stack_new(BLUE, TRANSPORT, 1),
                ),
            ],
        )
        .expect("example ruleset must be valid")
    }
}

/// Reject pairs of wire stacks that would merge at runtime.
fn collect_mergible_setup_errors(
    territory: TerritoryId,
    stacks: &openapi_gen::UnitStacks,
    errors: &mut Vec<ValidateError>,
) {
    for (i, stack) in stacks.iter().enumerate() {
        if let Some(cargo) = crate::api_convert::wire_stack_cargo(stack) {
            collect_mergible_setup_errors(territory, cargo, errors);
        }
        for other in &stacks[i + 1..] {
            if crate::api_convert::wire_stack_try_add(stack, other).is_ok() {
                errors.push(ValidateError::MergibleSetupStacks {
                    territory,
                    a: stack.as_ref().clone(),
                    b: other.as_ref().clone(),
                });
            }
        }
    }
}

fn edge_errors(territory_count: usize, edges: &[(TerritoryId, TerritoryId)]) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    for &(a, b) in edges {
        if a == b {
            errors.push(ValidateError::SelfAdjacency(a));
            continue;
        }
        if a.as_usize() >= territory_count {
            errors.push(ValidateError::UnknownTerritory(a));
        }
        if b.as_usize() >= territory_count {
            errors.push(ValidateError::UnknownTerritory(b));
        }
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        if !seen.insert((a, b)) {
            errors.push(ValidateError::DuplicateConnection { a, b });
        }
    }
    errors
}

fn check_unique_names<'a>(
    kind: CatalogKind,
    names: impl Iterator<Item = &'a str>,
    errors: &mut Vec<ValidateError>,
) {
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            errors.push(ValidateError::DuplicateName {
                kind: kind.clone(),
                name: name.to_string(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::territory::TerritoryTrait;
    use crate::unit::{CombatStats, HitConstraint};

    const AXIS: u16 = 0;
    const RED: u16 = 0;
    const INFANTRY: u16 = 0;
    const FIGHTER: u16 = 0;
    const TRANSPORT: u16 = 0;
    const HOME: u16 = 0;
    const SEA: u16 = 1;

    fn infantry() -> Unit {
        Unit::new(
            "Infantry",
            UnitDomain::Land,
            CombatStats::new(1, 2, 1, 3),
            HitConstraint::Any,
            [],
        )
    }

    fn transport() -> Unit {
        Unit::new(
            "Transport",
            UnitDomain::Sea,
            CombatStats::new(0, 0, 2, 7),
            HitConstraint::Any,
            [],
        )
    }

    fn fighter() -> Unit {
        Unit::new(
            "Fighter",
            UnitDomain::Air,
            CombatStats::new(3, 4, 4, 10),
            HitConstraint::NonSubmersible,
            [],
        )
    }

    #[test]
    fn example_tiny_is_valid() {
        let ruleset = Ruleset::example_tiny();
        ruleset.validate().expect("tiny example should validate");
        assert_eq!(ruleset.board.territories.len(), 3);
        assert_eq!(ruleset.board.neighbors(TerritoryId::new(0)).len(), 1);
        let eastland = ruleset.board.territory(TerritoryId::new(0)).unwrap();
        assert!(eastland.has_trait(TerritoryTrait::VictoryCity));
    }

    #[test]
    fn example_tiny_json_roundtrip() {
        let ruleset = Ruleset::example_tiny();
        let json = ruleset.to_json_pretty().expect("serialize");
        let loaded = Ruleset::from_json(&json).expect("deserialize");
        assert_eq!(loaded, ruleset);
    }

    #[test]
    fn loads_aa_1942_config() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/aa_1942.json");
        let ruleset = Ruleset::from_json_path(&path).expect("load aa_1942");
        ruleset.validate().expect("aa_1942 should validate");
        assert_eq!(ruleset.name, "Axis & Allies 1942 Second Edition");
        assert_eq!(ruleset.powers.len(), 5);
        assert_eq!(ruleset.units.len(), 12);
        assert_eq!(ruleset.board.territories.len(), 161);
        assert_eq!(ruleset.powers[0].name, "Soviet Union");
        assert_eq!(ruleset.powers[0].starting_ipc, 24);
        assert!(
            ruleset
                .board
                .iter()
                .any(|(_, t)| t.name() == "Germany" && t.has_trait(TerritoryTrait::Capital))
        );
    }

    #[test]
    fn loads_tiny_config() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/tiny.json");
        let loaded = Ruleset::from_json_path(&path).expect("load tiny");
        assert_eq!(loaded, Ruleset::example_tiny());
    }

    #[test]
    fn rejects_no_values() {
        let errors = Ruleset::from_catalogs(
            "bad",
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::NoValues { .. }))
        );
    }

    #[test]
    fn rejects_unknown_alliance() {
        let errors = Ruleset::from_catalogs(
            "bad",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", 9u16, 0)],
            vec![infantry()],
            vec![Territory::land("Home", 1, RED)],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::UnknownAlliance { .. }))
        );
    }

    #[test]
    fn rejects_self_adjacency_and_missing_territory() {
        let errors = Ruleset::from_catalogs(
            "bad",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 0)],
            vec![infantry()],
            vec![Territory::land("Home", 1, RED)],
            vec![(HOME, HOME), (HOME, 9u16)],
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::SelfAdjacency(_)))
        );
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::UnknownTerritory(_)))
        );
    }

    #[test]
    fn rejects_land_unit_on_sea() {
        let errors = Ruleset::from_catalogs(
            "bad",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 0)],
            vec![infantry()],
            vec![
                Territory::land("Home", 1, RED),
                Territory::sea("Sea Zone 1"),
            ],
            Vec::<(u16, u16)>::new(),
            vec![(SEA, crate::api_convert::wire_stack_new(RED, INFANTRY, 1))],
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::DomainMismatch { .. }))
        );
    }

    #[test]
    fn rejects_sea_unit_on_land() {
        let errors = Ruleset::from_catalogs(
            "bad",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 0)],
            vec![transport()],
            vec![Territory::land("Home", 1, RED)],
            Vec::<(u16, u16)>::new(),
            vec![(HOME, crate::api_convert::wire_stack_new(RED, TRANSPORT, 1))],
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::DomainMismatch { .. }))
        );
    }

    #[test]
    fn allows_air_on_land_and_sea() {
        let ruleset = Ruleset::from_catalogs(
            "ok",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 0)],
            vec![fighter()],
            vec![
                Territory::land("Home", 1, RED),
                Territory::sea("Sea Zone 1"),
            ],
            vec![(HOME, SEA)],
            vec![
                (HOME, crate::api_convert::wire_stack_new(RED, FIGHTER, 1)),
                (SEA, crate::api_convert::wire_stack_new(RED, FIGHTER, 1)),
            ],
        )
        .expect("air units may start on land or sea");
        ruleset.validate().unwrap();
    }

    #[test]
    fn rejects_duplicate_names() {
        let errors = Ruleset::from_catalogs(
            "bad",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 0), Power::new("Red", AXIS, 0)],
            vec![infantry()],
            vec![Territory::land("Home", 1, RED)],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::DuplicateName { .. }))
        );
    }

    #[test]
    fn rejects_duplicate_connection() {
        let errors = Ruleset::from_catalogs(
            "bad",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 0)],
            vec![infantry()],
            vec![Territory::land("A", 1, RED), Territory::land("B", 1, RED)],
            vec![(0u16, 1u16), (1u16, 0u16)],
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::DuplicateConnection { .. }))
        );
    }

    #[test]
    fn rejects_unknown_placement_refs() {
        let errors = Ruleset::from_catalogs(
            "bad",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 0)],
            vec![infantry()],
            vec![Territory::land("Home", 1, RED)],
            Vec::<(u16, u16)>::new(),
            vec![
                (HOME, crate::api_convert::wire_stack_new(9u16, INFANTRY, 1)),
                (HOME, crate::api_convert::wire_stack_new(RED, 9u16, 1)),
                (9u16, crate::api_convert::wire_stack_new(RED, INFANTRY, 1)),
            ],
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::UnknownPower(_)))
        );
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::UnknownUnit(_)))
        );
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::UnknownTerritory(_)))
        );
    }

    #[test]
    fn rejects_mergible_setup_stacks() {
        let errors = Ruleset::from_catalogs(
            "bad",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 0)],
            vec![infantry()],
            vec![Territory::land("Home", 1, RED)],
            Vec::<(u16, u16)>::new(),
            vec![
                (HOME, crate::api_convert::wire_stack_new(RED, INFANTRY, 2)),
                (HOME, crate::api_convert::wire_stack_new(RED, INFANTRY, 3)),
            ],
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| matches!(e, ValidateError::MergibleSetupStacks { .. }))
        );
    }

    #[test]
    fn allows_non_mergible_carrier_duplicates() {
        let ruleset = Ruleset::from_catalogs(
            "ok",
            vec![Alliance::new("Axis")],
            vec![Power::new("Red", AXIS, 0)],
            vec![transport()],
            vec![Territory::sea("Ocean")],
            Vec::<(u16, u16)>::new(),
            vec![
                (
                    HOME,
                    crate::api_convert::wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
                (
                    HOME,
                    crate::api_convert::wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
            ],
        )
        .expect("carriers are not mergible");
        ruleset.validate().unwrap();
    }
}
