use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::board::BoardTopology;
use super::catalog::Catalogs;
use super::catalog::TerritoryId;
use super::ruleset::{Ruleset, ValidateError};
use crate::dto::{Alliance, Power, Structure, Territory, Unit};
use crate::openapi_gen;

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

#[derive(Clone, Debug, PartialEq)]
pub struct LoadedRuleset {
    pub catalogs: Catalogs,
    pub ruleset: Ruleset,
}

impl LoadedRuleset {
    pub fn from_openapi(file: openapi_gen::RulesetFile) -> Result<Self, Vec<ValidateError>> {
        Self::from_file(file)
    }

    pub fn from_json(json: &str) -> Result<Self, RulesetLoadError> {
        let file: openapi_gen::RulesetFile = serde_json::from_str(json)?;
        Self::from_file(file).map_err(RulesetLoadError::Invalid)
    }

    pub fn from_json_slice(json: &[u8]) -> Result<Self, RulesetLoadError> {
        let file: openapi_gen::RulesetFile = serde_json::from_slice(json)?;
        Self::from_file(file).map_err(RulesetLoadError::Invalid)
    }

    pub fn from_json_path(path: impl AsRef<std::path::Path>) -> Result<Self, RulesetLoadError> {
        let json = std::fs::read_to_string(path)?;
        Self::from_json(&json)
    }

    pub fn to_file(&self) -> openapi_gen::RulesetFile {
        let mut edges = Vec::new();
        let mut seen = BTreeSet::new();
        for index in 0..self.catalogs.territories.len() {
            let territory = TerritoryId::from_index(index);
            for &neighbor in self.ruleset.board.neighbors(territory) {
                let (lo, hi) = if territory <= neighbor {
                    (territory, neighbor)
                } else {
                    (neighbor, territory)
                };
                if seen.insert((lo, hi)) {
                    edges.push(vec![lo.get(), hi.get()]);
                }
            }
        }
        let mut unit_setup = Vec::new();
        for (territory, stacks) in &self.ruleset.unit_setup {
            for stack in stacks {
                unit_setup.push(openapi_gen::UnitSetupPlacement {
                    territory: territory.get(),
                    stack: stack.clone(),
                });
            }
        }
        openapi_gen::RulesetFile {
            catalogs: openapi_gen::Catalogs {
                alliances: self.catalogs.alliances.clone(),
                powers: self.catalogs.powers.clone(),
                units: self.catalogs.units.clone(),
                territories: self.catalogs.territories.clone(),
                structures: self.catalogs.structures.clone(),
            },
            ruleset: openapi_gen::Ruleset {
                name: self.ruleset.name.clone(),
                board: openapi_gen::BoardTopology { edges },
                unit_setup,
                structure_setup: self.ruleset.structure_setup.clone(),
                geometry: self.ruleset.geometry.clone(),
            },
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&self.to_file())
    }

    pub fn validate(&self) -> Result<(), Vec<ValidateError>> {
        let mut errors = Vec::new();
        if let Err(mut catalog_errors) = self.catalogs.validate() {
            errors.append(&mut catalog_errors);
        }
        if let Err(mut ruleset_errors) = self.ruleset.validate(&self.catalogs) {
            errors.append(&mut ruleset_errors);
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub fn from_parts<E, A, B, P, T, S>(
        name: impl Into<String>,
        alliances: Vec<Alliance>,
        powers: Vec<Power>,
        units: Vec<Unit>,
        territories: Vec<Territory>,
        structures: Vec<Structure>,
        edges: E,
        stacks: P,
        structure_setup: S,
    ) -> Result<Self, Vec<ValidateError>>
    where
        E: IntoIterator<Item = (A, B)>,
        A: Into<TerritoryId>,
        B: Into<TerritoryId>,
        P: IntoIterator<Item = (T, openapi_gen::UnitStack)>,
        T: Into<TerritoryId>,
        S: IntoIterator<Item = openapi_gen::StructureSetupPlacement>,
    {
        let edges: Vec<(TerritoryId, TerritoryId)> = edges
            .into_iter()
            .map(|(a, b)| (a.into(), b.into()))
            .collect();
        let mut errors = Vec::new();
        errors.extend(BoardTopology::validate_edges(territories.len(), &edges));

        let catalogs = match Catalogs::from_parts(alliances, powers, units, territories, structures)
        {
            Ok(catalogs) => catalogs,
            Err(mut catalog_errors) => {
                errors.append(&mut catalog_errors);
                return Err(errors);
            }
        };

        let mut unit_setup: BTreeMap<TerritoryId, openapi_gen::UnitStacks> = BTreeMap::new();
        for (territory, stack) in stacks {
            if crate::api_convert::wire_stack_count(&stack) > 0 {
                unit_setup
                    .entry(territory.into())
                    .or_default()
                    .push(Box::new(stack));
            }
        }

        let ruleset = Ruleset {
            name: name.into(),
            board: BoardTopology::new(catalogs.territories.len(), edges),
            unit_setup,
            structure_setup: structure_setup.into_iter().collect(),
            geometry: None,
        };

        if let Err(mut ruleset_errors) = ruleset.validate(&catalogs) {
            errors.append(&mut ruleset_errors);
        }
        if errors.is_empty() {
            Ok(Self { catalogs, ruleset })
        } else {
            Err(errors)
        }
    }

    /// Tiny fictional board for examples and tests — not an official map.
    pub fn example_tiny() -> Self {
        use crate::dto::{CombatStats, HitConstraint, TerritoryTrait, UnitAbility, UnitDomain};
        use crate::openapi_gen::{CargoLayout, CargoSlot, CargoUnitFilter, CargoUnitFilterInclude};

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

        Self::from_parts(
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
                    [UnitAbility::cargo([CargoLayout {
                        slots: vec![
                            CargoSlot {
                                min: 0,
                                max: 1,
                                filter: CargoUnitFilter::CargoUnitFilterInclude(
                                    CargoUnitFilterInclude {
                                        include: vec![INFANTRY],
                                    },
                                ),
                            },
                            CargoSlot {
                                min: 0,
                                max: 1,
                                filter: CargoUnitFilter::CargoUnitFilterInclude(
                                    CargoUnitFilterInclude {
                                        include: vec![INFANTRY],
                                    },
                                ),
                            },
                        ],
                    }])],
                ),
            ],
            vec![
                Territory::land("Eastland", 3, RED)
                    .with_trait(TerritoryTrait::VictoryCity)
                    .with_trait(TerritoryTrait::Capital),
                Territory::land("Westland", 2, BLUE).with_trait(TerritoryTrait::Capital),
                Territory::sea("Narrow Sea"),
            ],
            vec![crate::test_support::industrial_complex()],
            vec![(EASTLAND, NARROW_SEA), (WESTLAND, NARROW_SEA)],
            vec![
                (
                    EASTLAND,
                    crate::api_convert::wire_stack_new(RED, INFANTRY, 3),
                ),
                (
                    EASTLAND,
                    crate::api_convert::wire_stack_aircraft(RED, FIGHTER, 1, 4),
                ),
                (
                    WESTLAND,
                    crate::api_convert::wire_stack_new(BLUE, INFANTRY, 2),
                ),
                (
                    NARROW_SEA,
                    crate::api_convert::wire_stack_carrier(BLUE, TRANSPORT, Vec::new()),
                ),
            ],
            vec![openapi_gen::StructureSetupPlacement {
                territory: EASTLAND,
                structure: 0,
            }],
        )
        .expect("example ruleset must be valid")
    }

    fn from_file(file: openapi_gen::RulesetFile) -> Result<Self, Vec<ValidateError>> {
        let mut errors = Vec::new();
        let edges = pairs_from_openapi_edges(&file.ruleset.board.edges, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }

        let unit_setup: Vec<(TerritoryId, openapi_gen::UnitStack)> = file
            .ruleset
            .unit_setup
            .iter()
            .map(|placement| {
                (
                    TerritoryId::new(placement.territory),
                    placement.stack.as_ref().clone(),
                )
            })
            .collect();

        let loaded = Self::from_parts(
            file.ruleset.name,
            file.catalogs.alliances,
            file.catalogs.powers,
            file.catalogs.units,
            file.catalogs.territories,
            file.catalogs.structures,
            edges,
            unit_setup,
            file.ruleset.structure_setup,
        )?;

        if let Some(geometry) = file.ruleset.geometry {
            errors.extend(validate_geometry_labels(&geometry));
            if !errors.is_empty() {
                return Err(errors);
            }
            let mut ruleset = loaded.ruleset;
            ruleset.geometry = Some(geometry);
            errors.extend(ruleset.geometry_errors(&loaded.catalogs));
            if !errors.is_empty() {
                return Err(errors);
            }
            Ok(Self {
                catalogs: loaded.catalogs,
                ruleset,
            })
        } else {
            Ok(loaded)
        }
    }
}

fn pairs_from_openapi_edges(
    edges: &[Vec<openapi_gen::TerritoryId>],
    errors: &mut Vec<ValidateError>,
) -> Vec<(TerritoryId, TerritoryId)> {
    let mut out = Vec::new();
    for (index, pair) in edges.iter().enumerate() {
        if pair.len() != 2 {
            errors.push(ValidateError::EdgeLength {
                index,
                len: pair.len(),
            });
            continue;
        }
        out.push((TerritoryId::new(pair[0]), TerritoryId::new(pair[1])));
    }
    out
}

fn validate_geometry_labels(geometry: &openapi_gen::BoardGeometry) -> Vec<ValidateError> {
    geometry
        .labels
        .iter()
        .enumerate()
        .filter_map(|(index, pair)| {
            if pair.len() == 2 {
                None
            } else {
                Some(ValidateError::GeometryLabelLength {
                    index,
                    len: pair.len(),
                })
            }
        })
        .collect()
}
