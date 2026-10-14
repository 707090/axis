//! Domain projection of composed [`GameConfig.rules`](crate::domain::api::openapi_gen::Rules).
//!
//! Owns catalog maps, board (territories + adjacency + canals), victory thresholds, and options.
//! Starting placements stay on wire [`Setup`](crate::domain::api::openapi_gen::Setup) (init-only).

mod board;

pub use board::Board;

use std::collections::BTreeMap;

use crate::domain::api::openapi_gen::{self, Structure as ApiStructure, Tech as ApiTech, Territory as ApiTerritory, Unit as ApiUnit};
use crate::domain::board::CanalSpec;
use crate::domain::catalog::{Alliance, AllianceId, Catalogs, Power, PowerId, Structure, StructureId, Tech, TechId, Territory, TerritoryId, Unit, UnitId};
use crate::domain::ruleset::ValidateError;

/// Owned domain view of `GameConfig.rules` after catalog parse + board graph construction.
#[derive(Clone, Debug)]
pub struct Rules {
    pub alliances: BTreeMap<AllianceId, Alliance>,
    pub powers: BTreeMap<PowerId, Power>,
    pub units: BTreeMap<UnitId, Unit>,
    pub structures: BTreeMap<StructureId, Structure>,
    pub techs: BTreeMap<TechId, Tech>,
    pub board: Board,
    pub victory_cities_to_win: BTreeMap<AllianceId, u16>,
    pub options: Option<openapi_gen::Options>,
}

impl Rules {
    /// Parse and validate wire [`openapi_gen::Rules`] into an owned domain projection.
    pub fn try_from_wire(wire: &openapi_gen::Rules) -> Result<Self, Vec<ValidateError>> {
        let catalogs = Catalogs::from_rules(wire)?;
        wire.validate(&catalogs)?;
        let edges = pairs_from_openapi_edges(&wire.board.edges);
        let canals = canals_from_openapi(wire.board.canals.as_ref());
        let mut board = Board::new(catalogs.territories.clone(), edges.iter().copied());
        board.set_canals(canals.iter().map(CanalSpec::into_canal).collect());
        Ok(Self {
            alliances: catalogs.alliances,
            powers: catalogs.powers,
            units: catalogs.units,
            structures: catalogs.structures,
            techs: catalogs.techs,
            board,
            victory_cities_to_win: parse_victory_cities_to_win(&wire.victory_cities_to_win),
            options: wire.options.clone(),
        })
    }

    /// Build from owned catalog maps plus board edges/canals (test / builder staging).
    pub fn from_maps(
        alliances: &BTreeMap<AllianceId, openapi_gen::Alliance>,
        powers: &BTreeMap<PowerId, openapi_gen::Power>,
        units: &BTreeMap<UnitId, ApiUnit>,
        territories: &BTreeMap<TerritoryId, ApiTerritory>,
        structures: &BTreeMap<StructureId, ApiStructure>,
        techs: &BTreeMap<TechId, ApiTech>,
        edges: impl IntoIterator<Item = (TerritoryId, TerritoryId)>,
        canals: &[CanalSpec],
        victory_cities_to_win: &BTreeMap<AllianceId, u16>,
        options: Option<openapi_gen::Options>,
    ) -> Result<Self, Vec<ValidateError>> {
        let catalogs = Catalogs::from_maps(alliances, powers, units, territories, structures, techs)?;
        let mut board = Board::new(catalogs.territories.clone(), edges);
        board.set_canals(canals.iter().map(CanalSpec::into_canal).collect());
        Ok(Self {
            alliances: catalogs.alliances,
            powers: catalogs.powers,
            units: catalogs.units,
            structures: catalogs.structures,
            techs: catalogs.techs,
            board,
            victory_cities_to_win: victory_cities_to_win.clone(),
            options,
        })
    }

    /// Transitional catalog view for call sites that still take [`Catalogs`] (removed in PR4).
    pub fn to_catalogs(&self) -> Catalogs {
        Catalogs {
            alliances: self.alliances.clone(),
            powers: self.powers.clone(),
            units: self.units.clone(),
            territories: self.board.territories.clone(),
            structures: self.structures.clone(),
            techs: self.techs.clone(),
        }
    }

    pub fn alliance(&self, id: AllianceId) -> Option<&Alliance> {
        self.alliances.get(&id)
    }

    pub fn expect_alliance(&self, id: AllianceId) -> &Alliance {
        self.alliance(id).unwrap_or_else(|| panic!("unknown alliance `{id}`"))
    }

    pub fn try_alliance(&self, id: AllianceId) -> Result<&Alliance, ValidateError> {
        self.alliance(id).ok_or(ValidateError::UnknownAllianceId(id))
    }

    pub fn power(&self, id: PowerId) -> Option<&Power> {
        self.powers.get(&id)
    }

    pub fn expect_power(&self, id: PowerId) -> &Power {
        self.power(id).unwrap_or_else(|| panic!("unknown power `{id}`"))
    }

    pub fn try_power(&self, id: PowerId) -> Result<&Power, ValidateError> {
        self.power(id).ok_or(ValidateError::UnknownPower(id))
    }

    pub fn territory(&self, id: TerritoryId) -> Option<&Territory> {
        self.board.territory(id)
    }

    pub fn expect_territory(&self, id: TerritoryId) -> &Territory {
        self.board.expect_territory(id)
    }

    pub fn try_territory(&self, id: TerritoryId) -> Result<&Territory, ValidateError> {
        self.territory(id).ok_or(ValidateError::UnknownTerritory(id))
    }

    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.get(&id)
    }

    pub fn expect_unit(&self, id: UnitId) -> &Unit {
        self.unit(id).unwrap_or_else(|| panic!("unknown unit `{id}`"))
    }

    pub fn try_unit(&self, id: UnitId) -> Result<&Unit, ValidateError> {
        self.unit(id).ok_or(ValidateError::UnknownUnit(id))
    }

    pub fn structure(&self, id: StructureId) -> Option<&Structure> {
        self.structures.get(&id)
    }

    pub fn expect_structure(&self, id: StructureId) -> &Structure {
        self.structure(id).unwrap_or_else(|| panic!("unknown structure `{id}`"))
    }

    pub fn try_structure(&self, id: StructureId) -> Result<&Structure, ValidateError> {
        self.structure(id).ok_or(ValidateError::UnknownStructure(id))
    }

    pub fn tech(&self, id: TechId) -> Option<&Tech> {
        self.techs.get(&id)
    }

    pub fn expect_tech(&self, id: TechId) -> &Tech {
        self.tech(id).unwrap_or_else(|| panic!("unknown tech `{id}`"))
    }

    pub fn try_tech(&self, id: TechId) -> Result<&Tech, ValidateError> {
        self.tech(id).ok_or(ValidateError::UnknownTech(id))
    }

    pub fn iter_alliances(&self) -> impl Iterator<Item = AllianceId> + '_ {
        self.alliances.keys().copied()
    }

    pub fn iter_powers(&self) -> impl Iterator<Item = PowerId> + '_ {
        self.powers.keys().copied()
    }

    pub fn iter_units(&self) -> impl Iterator<Item = &Unit> + '_ {
        self.units.values()
    }

    pub fn iter_territories(&self) -> impl Iterator<Item = TerritoryId> + '_ {
        self.board.iter_territories()
    }

    pub fn iter_structures(&self) -> impl Iterator<Item = &Structure> + '_ {
        self.structures.values()
    }

    pub fn iter_techs(&self) -> impl Iterator<Item = &Tech> + '_ {
        self.techs.values()
    }

    /// The next power among present power ids sorted ascending, wrapping to the first.
    pub fn next_power_after(&self, power: PowerId) -> PowerId {
        let ids: Vec<PowerId> = self.powers.keys().copied().collect();
        let Some(pos) = ids.iter().position(|id| *id == power) else {
            panic!("unknown power `{power}` in next_power_after");
        };
        ids[(pos + 1) % ids.len()]
    }

    /// Highest power id plus one, or `0` when empty — used to size dense IPC wallets.
    pub fn power_index_span(&self) -> usize {
        self.powers.keys().next_back().map(|id| id.as_usize() + 1).unwrap_or(0)
    }
}

fn pairs_from_openapi_edges(edges: &[Vec<openapi_gen::TerritoryId>]) -> Vec<(TerritoryId, TerritoryId)> {
    edges.iter().filter(|pair| pair.len() == 2).map(|pair| (TerritoryId::new(pair[0]), TerritoryId::new(pair[1]))).collect()
}

fn parse_victory_cities_to_win(wire: &openapi_gen::RulesOverlayVictoryCitiesToWin) -> BTreeMap<AllianceId, u16> {
    wire.additional_properties.iter().filter_map(|(key, &threshold)| key.parse::<u16>().ok().map(|id| (AllianceId::new(id), threshold))).collect()
}

fn canals_from_openapi(canals: Option<&openapi_gen::BoardOverlayCanals>) -> Vec<CanalSpec> {
    let mut out = Vec::new();
    let Some(canals) = canals else {
        return out;
    };
    for (id, canal) in &canals.additional_properties {
        if canal.endpoints.len() != 2 {
            continue;
        }
        out.push(CanalSpec::with_id(
            id.clone(),
            canal.name.clone(),
            TerritoryId::new(canal.endpoints[0]),
            TerritoryId::new(canal.endpoints[1]),
            canal.controllers.iter().copied().map(TerritoryId::new),
        ));
    }
    out
}
