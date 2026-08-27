use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::board::Board;
use crate::dto::stack::{
    AircraftStackIds, CarrierStackIds, GenericStackIds, PlacedUnitStacksIds, UnitStackIds,
    UnitStacksIds,
};
use crate::ids::{AllianceId, PowerId, TerritoryId, UnitId};
use crate::power::{Alliance, Power};
use crate::stack::{
    AircraftStack, CarrierStack, GenericStack, PlacedUnitStacks, UnitStack, UnitStacks,
};
use crate::territory::{Territory, TerritoryKind};
use crate::unit::{Unit, UnitDomain};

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
        stack: UnitStackIds,
    },
    /// Two setup stacks in the same territory (or carrier cargo) would merge at runtime.
    MergibleSetupStacks {
        territory: TerritoryId,
        a: UnitStackIds,
        b: UnitStackIds,
    },
    /// `geometry.labels` length must match the territory catalog.
    GeometryLabelCount {
        labels: usize,
        territories: usize,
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
                    stack.unit(),
                    stack.power(),
                )
            }
            ValidateError::MergibleSetupStacks { territory, a, b } => {
                write!(
                    f,
                    "mergible setup stacks in `{territory}`: `{}`×{} and `{}`×{} for power `{}` (combine into one placement)",
                    a.unit(),
                    a.count(),
                    b.unit(),
                    b.count(),
                    a.power(),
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
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BoardGeometry {
    /// Sibling SVG filename relative to the ruleset JSON (e.g. `"aa_1942.svg"`).
    pub svg: String,
    /// SVG `viewBox` attribute value (e.g. `"0 0 2400 1400"`).
    pub view_box: String,
    /// Label anchors, dense by [`TerritoryId`].
    pub labels: Vec<[f64; 2]>,
}

/// On-disk / wire shape for a ruleset: catalogs, adjacency edges, and starting stacks.
///
/// [`crate::board::Board`] adjacency is rebuilt from `edges` on load; it is not stored separately.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RulesetFile {
    pub name: String,
    pub alliances: Vec<Alliance>,
    pub powers: Vec<Power>,
    pub units: Vec<Unit>,
    pub territories: Vec<Territory>,
    pub edges: Vec<[u16; 2]>,
    pub setup: Vec<SetupPlacement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<BoardGeometry>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SetupPlacement {
    pub territory: TerritoryId,
    pub stack: UnitStackIds,
}

impl RulesetFile {
    pub fn from_ruleset(ruleset: &Ruleset) -> Self {
        let mut edges = Vec::new();
        let mut seen = BTreeSet::new();
        for (a, _) in ruleset.board.iter() {
            for &b in ruleset.board.neighbors(a) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                if seen.insert((lo, hi)) {
                    edges.push([lo.get(), hi.get()]);
                }
            }
        }
        let mut setup = Vec::new();
        for (territory, stacks) in &ruleset.setup {
            for stack in stacks.iter() {
                setup.push(SetupPlacement {
                    territory: *territory,
                    stack: stack.clone(),
                });
            }
        }
        Self {
            name: ruleset.name.clone(),
            alliances: ruleset.alliances.clone(),
            powers: ruleset.powers.clone(),
            units: ruleset.units.clone(),
            territories: ruleset.board.territories.clone(),
            edges,
            setup,
            geometry: ruleset.geometry.clone(),
        }
    }

    pub fn into_ruleset(self) -> Result<Ruleset, Vec<ValidateError>> {
        let mut ruleset = Ruleset::from_catalogs(
            self.name,
            self.alliances,
            self.powers,
            self.units,
            self.territories,
            self.edges
                .into_iter()
                .map(|[a, b]| (TerritoryId::new(a), TerritoryId::new(b))),
            self.setup
                .into_iter()
                .map(|placement| (placement.territory, placement.stack)),
        )?;
        if let Some(ref geometry) = self.geometry {
            let territories = ruleset.board.territories.len();
            let labels = geometry.labels.len();
            if labels != territories {
                return Err(vec![ValidateError::GeometryLabelCount {
                    labels,
                    territories,
                }]);
            }
        }
        ruleset.geometry = self.geometry;
        Ok(ruleset)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ruleset {
    pub name: String,
    pub alliances: Vec<Alliance>,
    pub powers: Vec<Power>,
    pub units: Vec<Unit>,
    pub board: Board,
    pub setup: BTreeMap<TerritoryId, UnitStacksIds>,
    pub geometry: Option<BoardGeometry>,
}

impl Ruleset {
    pub fn from_json(json: &str) -> Result<Self, RulesetLoadError> {
        let file: RulesetFile = serde_json::from_str(json)?;
        file.into_ruleset().map_err(RulesetLoadError::Invalid)
    }

    pub fn from_json_slice(json: &[u8]) -> Result<Self, RulesetLoadError> {
        let file: RulesetFile = serde_json::from_slice(json)?;
        file.into_ruleset().map_err(RulesetLoadError::Invalid)
    }

    pub fn from_json_path(path: impl AsRef<std::path::Path>) -> Result<Self, RulesetLoadError> {
        let json = std::fs::read_to_string(path)?;
        Self::from_json(&json)
    }

    pub fn to_file(&self) -> RulesetFile {
        RulesetFile::from_ruleset(self)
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
        P: IntoIterator<Item = (T, UnitStackIds)>,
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

        let mut setup: BTreeMap<TerritoryId, UnitStacksIds> = BTreeMap::new();
        for (territory, stack) in stacks {
            setup.entry(territory.into()).or_default().push(stack);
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

    /// Resolve an id-based stack into lifetime-resolved catalog references.
    pub fn resolve_stack<'a>(&'a self, ids: &UnitStackIds) -> Result<UnitStack<'a>, ValidateError> {
        Ok(match ids {
            UnitStackIds::Generic(stack) => UnitStack::Generic(GenericStack {
                power: self.power(stack.power)?,
                unit: self.unit(stack.unit)?,
                count: stack.count,
                moved: stack.moved,
            }),
            UnitStackIds::Carrier(stack) => UnitStack::Carrier(CarrierStack {
                power: self.power(stack.power)?,
                unit: self.unit(stack.unit)?,
                cargo: self.resolve_stacks(&stack.cargo)?,
                moved: stack.moved,
            }),
            UnitStackIds::Aircraft(stack) => UnitStack::Aircraft(AircraftStack {
                stack: GenericStack {
                    power: self.power(stack.stack.power)?,
                    unit: self.unit(stack.stack.unit)?,
                    count: stack.stack.count,
                    moved: stack.stack.moved,
                },
                fuel: stack.fuel,
            }),
        })
    }

    /// Resolve id-based stacks into lifetime-resolved catalog references.
    pub fn resolve_stacks<'a>(
        &'a self,
        ids: &UnitStacksIds,
    ) -> Result<UnitStacks<'a>, ValidateError> {
        let mut stacks = UnitStacks::new();
        for stack_ids in ids.iter() {
            stacks.push(self.resolve_stack(stack_ids)?);
        }
        Ok(stacks)
    }

    /// Encode a lifetime-resolved stack as catalog IDs.
    pub fn stack_ids(&self, stack: &UnitStack<'_>) -> UnitStackIds {
        match stack {
            UnitStack::Generic(s) => UnitStackIds::Generic(GenericStackIds {
                power: self.power_id(s.power),
                unit: self.unit_id(s.unit),
                count: s.count,
                moved: s.moved,
            }),
            UnitStack::Carrier(s) => UnitStackIds::Carrier(CarrierStackIds {
                power: self.power_id(s.power),
                unit: self.unit_id(s.unit),
                cargo: self.stacks_ids(&s.cargo),
                moved: s.moved,
            }),
            UnitStack::Aircraft(s) => UnitStackIds::Aircraft(AircraftStackIds {
                stack: GenericStackIds {
                    power: self.power_id(s.stack.power),
                    unit: self.unit_id(s.stack.unit),
                    count: s.stack.count,
                    moved: s.stack.moved,
                },
                fuel: s.fuel,
            }),
        }
    }

    /// Encode lifetime-resolved stacks as catalog IDs.
    pub fn stacks_ids(&self, stacks: &UnitStacks<'_>) -> UnitStacksIds {
        UnitStacksIds::from_vec(stacks.iter().map(|s| self.stack_ids(s)).collect())
    }

    /// Resolve id-based territory placements into catalog references.
    pub fn resolve_placed_stacks<'a>(
        &'a self,
        ids: &PlacedUnitStacksIds,
    ) -> Result<PlacedUnitStacks<'a>, ValidateError> {
        let mut placed = PlacedUnitStacks::new();
        for (territory_id, stacks_ids) in ids.iter() {
            // Ensure the territory id is valid before accepting placements there.
            let _ = self.territory(territory_id)?;
            let stacks = self.resolve_stacks(stacks_ids)?;
            for stack in stacks {
                placed.merge(territory_id, stack);
            }
        }
        Ok(placed)
    }

    /// Encode lifetime-resolved territory placements as catalog IDs.
    pub fn placed_stacks_ids(&self, placed: &PlacedUnitStacks<'_>) -> PlacedUnitStacksIds {
        PlacedUnitStacksIds::from_map(
            placed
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

    fn geometry_errors(&self) -> Vec<ValidateError> {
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
            if !self.has_alliance(power.alliance) {
                errors.push(ValidateError::UnknownAlliance {
                    power: power_id,
                    alliance: power.alliance,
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
            collect_mergible_setup_errors(*territory_id, stacks.as_slice(), &mut errors);
            for stack in stacks {
                if stack.count() == 0 {
                    errors.push(ValidateError::ZeroStackCount {
                        territory: *territory_id,
                        stack: stack.clone(),
                    });
                }
                if !self.has_power(stack.power()) {
                    errors.push(ValidateError::UnknownPower(stack.power()));
                }
                let Ok(unit) = self.unit(stack.unit()) else {
                    errors.push(ValidateError::UnknownUnit(stack.unit()));
                    continue;
                };
                let Ok(territory) = self.territory(*territory_id) else {
                    errors.push(ValidateError::UnknownTerritory(*territory_id));
                    continue;
                };
                if !unit.domain.allowed_on(territory.kind()) {
                    errors.push(ValidateError::DomainMismatch {
                        unit: stack.unit(),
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
        use crate::unit::{CombatStats, HitConstraint, UnitAbility};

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
                    [UnitAbility::Transport { capacity: 2 }],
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
                (EASTLAND, UnitStackIds::new(RED, INFANTRY, 3)),
                (EASTLAND, UnitStackIds::new(RED, FIGHTER, 1)),
                (WESTLAND, UnitStackIds::new(BLUE, INFANTRY, 2)),
                (NARROW_SEA, UnitStackIds::new(BLUE, TRANSPORT, 1)),
            ],
        )
        .expect("example ruleset must be valid")
    }
}

/// Reject pairs of stacks that [`UnitStackIds`] addition would merge.
fn collect_mergible_setup_errors(
    territory: TerritoryId,
    stacks: &[UnitStackIds],
    errors: &mut Vec<ValidateError>,
) {
    for (i, stack) in stacks.iter().enumerate() {
        if let UnitStackIds::Carrier(carrier) = stack {
            collect_mergible_setup_errors(territory, carrier.cargo.as_slice(), errors);
        }
        for other in &stacks[i + 1..] {
            if std::ops::Add::add(stack, other).is_ok() {
                errors.push(ValidateError::MergibleSetupStacks {
                    territory,
                    a: stack.clone(),
                    b: other.clone(),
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
        let Territory::Land { traits, .. } = ruleset.board.territory(TerritoryId::new(0)).unwrap()
        else {
            panic!("eastland should be land");
        };
        assert!(traits.contains(&TerritoryTrait::VictoryCity));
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
        assert!(ruleset
            .board
            .iter()
            .any(|(_, t)| t.name() == "Germany" && t.has_trait(TerritoryTrait::Capital)));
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
            Vec::<(u16, UnitStackIds)>::new(),
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::NoValues { .. })));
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
            Vec::<(u16, UnitStackIds)>::new(),
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::UnknownAlliance { .. })));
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
            Vec::<(u16, UnitStackIds)>::new(),
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::SelfAdjacency(_))));
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::UnknownTerritory(_))));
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
            vec![(SEA, UnitStackIds::new(RED, INFANTRY, 1))],
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::DomainMismatch { .. })));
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
            vec![(HOME, UnitStackIds::new(RED, TRANSPORT, 1))],
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::DomainMismatch { .. })));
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
                (HOME, UnitStackIds::new(RED, FIGHTER, 1)),
                (SEA, UnitStackIds::new(RED, FIGHTER, 1)),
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
            Vec::<(u16, UnitStackIds)>::new(),
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::DuplicateName { .. })));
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
            Vec::<(u16, UnitStackIds)>::new(),
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::DuplicateConnection { .. })));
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
                (HOME, UnitStackIds::new(9u16, INFANTRY, 1)),
                (HOME, UnitStackIds::new(RED, 9u16, 1)),
                (9u16, UnitStackIds::new(RED, INFANTRY, 1)),
            ],
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::UnknownPower(_))));
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::UnknownUnit(_))));
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::UnknownTerritory(_))));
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
                (HOME, UnitStackIds::new(RED, INFANTRY, 2)),
                (HOME, UnitStackIds::new(RED, INFANTRY, 3)),
            ],
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|e| matches!(e, ValidateError::MergibleSetupStacks { .. })));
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
                    UnitStackIds::carrier(RED, TRANSPORT, UnitStacksIds::new()),
                ),
                (
                    HOME,
                    UnitStackIds::carrier(RED, TRANSPORT, UnitStacksIds::new()),
                ),
            ],
        )
        .expect("carriers are not mergible");
        ruleset.validate().unwrap();
    }
}
