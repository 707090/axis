use std::collections::{BTreeMap, HashSet, VecDeque};

use super::catalog::{Catalogs, Territory, TerritoryId};

/// BFS iterator over territories reachable within a hop limit from an origin.
pub struct TerritoriesWithinRange<'b> {
    board: &'b BoardTopology,
    max_distance: u16,
    queue: VecDeque<(TerritoryId, u16)>,
    visited: HashSet<TerritoryId>,
}

impl Iterator for TerritoriesWithinRange<'_> {
    type Item = (Territory, u16);

    fn next(&mut self) -> Option<Self::Item> {
        let (current, distance) = self.queue.pop_front()?;
        if distance < self.max_distance {
            for neighbor in self.board.neighbors(current) {
                if self.visited.insert(neighbor.id) {
                    self.queue.push_back((neighbor.id, distance + 1));
                }
            }
        }
        Some((self.board.territory(current), distance))
    }
}

/// Control-gated sea passage overlaying an undirected adjacency edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canal {
    pub id: String,
    pub name: String,
    a: Territory,
    b: Territory,
    pub controllers: Vec<Territory>,
}

impl Canal {
    pub fn new(
        catalogs: &Catalogs<'_>,
        id: impl Into<String>,
        name: impl Into<String>,
        a: impl Into<TerritoryId>,
        b: impl Into<TerritoryId>,
        controllers: impl IntoIterator<Item = impl Into<TerritoryId>>,
    ) -> Self {
        let a = catalogs.expect_territory(a.into()).clone();
        let b = catalogs.expect_territory(b.into()).clone();
        let (a, b) = if a.id <= b.id { (a, b) } else { (b, a) };
        Self {
            id: id.into(),
            name: name.into(),
            a,
            b,
            controllers: controllers.into_iter().map(|id| catalogs.expect_territory(id.into()).clone()).collect(),
        }
    }

    pub fn endpoints(&self) -> (Territory, Territory) {
        (self.a.clone(), self.b.clone())
    }

    pub fn connects(&self, x: TerritoryId, y: TerritoryId) -> bool {
        (self.a.id == x && self.b.id == y) || (self.a.id == y && self.b.id == x)
    }
}

/// Owned canal endpoints/controllers used while assembling a ruleset before catalogs exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanalSpec {
    pub id: String,
    pub name: String,
    pub a: TerritoryId,
    pub b: TerritoryId,
    pub controllers: Vec<TerritoryId>,
}

impl CanalSpec {
    pub fn with_id(
        id: impl Into<String>,
        name: impl Into<String>,
        a: impl Into<TerritoryId>,
        b: impl Into<TerritoryId>,
        controllers: impl IntoIterator<Item = impl Into<TerritoryId>>,
    ) -> Self {
        let a = a.into();
        let b = b.into();
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        Self {
            id: id.into(),
            name: name.into(),
            a,
            b,
            controllers: controllers.into_iter().map(Into::into).collect(),
        }
    }

    pub fn resolve(&self, catalogs: &Catalogs<'_>) -> Canal {
        Canal::new(catalogs, self.id.clone(), self.name.clone(), self.a, self.b, self.controllers.iter().copied())
    }
}

/// Board topology: undirected adjacency plus optional control-gated sea passages.
///
/// Built from [`Catalogs`] so neighbors and canal endpoints are [`Territory`]s.
/// Every catalog territory is a map key (with an empty neighbor list when isolated).
#[derive(Clone, Debug, PartialEq)]
pub struct BoardTopology {
    adjacency: BTreeMap<Territory, Vec<Territory>>,
    canals: Vec<Canal>,
}

impl BoardTopology {
    pub fn new<E, A, B>(catalogs: &Catalogs<'_>, edges: E) -> Self
    where
        E: IntoIterator<Item = (A, B)>,
        A: Into<TerritoryId>,
        B: Into<TerritoryId>,
    {
        let mut adjacency: BTreeMap<Territory, Vec<Territory>> =
            catalogs.iter_territories().map(|id| (catalogs.expect_territory(id).clone(), Vec::new())).collect();
        for (a, b) in edges {
            let a = a.into();
            let b = b.into();
            if a == b {
                continue;
            }
            let Some(a_def) = adjacency.get_key_value(&a).map(|(territory, _)| territory.clone()) else {
                continue;
            };
            let Some(b_def) = adjacency.get_key_value(&b).map(|(territory, _)| territory.clone()) else {
                continue;
            };
            let neighbors_a = adjacency.get_mut(&a).expect("territory present");
            if neighbors_a.iter().any(|neighbor| neighbor.id == b) {
                continue;
            }
            neighbors_a.push(b_def);
            adjacency.get_mut(&b).expect("territory present").push(a_def);
        }
        Self { adjacency, canals: Vec::new() }
    }

    pub fn territory(&self, id: TerritoryId) -> Territory {
        self.adjacency.get_key_value(&id).map(|(territory, _)| territory.clone()).unwrap_or_else(|| panic!("unknown territory `{id}` after validation"))
    }

    pub fn canals(&self) -> &[Canal] {
        &self.canals
    }

    pub fn set_canals(&mut self, canals: Vec<Canal>) {
        self.canals = canals;
    }

    pub fn canal_between(&self, a: TerritoryId, b: TerritoryId) -> Option<&Canal> {
        self.canals.iter().find(|canal| canal.connects(a, b))
    }

    pub fn territory_count(&self) -> usize {
        self.adjacency.len()
    }

    pub fn has_territory(&self, id: TerritoryId) -> bool {
        self.adjacency.contains_key(&id)
    }

    pub fn neighbors(&self, id: TerritoryId) -> &[Territory] {
        self.adjacency.get(&id).map(Vec::as_slice).unwrap_or_else(|| panic!("unknown territory `{id}` after validation"))
    }

    pub fn is_adjacent(&self, a: TerritoryId, b: TerritoryId) -> bool {
        self.neighbors(a).iter().any(|n| n.id == b)
    }

    /// Iterate territories within `max_distance` hops of `origin` (inclusive), in BFS order.
    ///
    /// Yields `(territory, distance)` starting with `origin` at distance `0`.
    pub fn territories_within(&self, origin: TerritoryId, max_distance: u16) -> TerritoriesWithinRange<'_> {
        let visited = HashSet::from([origin]);
        let queue = VecDeque::from([(origin, 0)]);
        TerritoriesWithinRange {
            board: self,
            max_distance,
            queue,
            visited,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::Territory as ApiTerritory;
    use crate::domain::catalog::test::{RED, UNIT_INFANTRY, alliances_axis, powers_red};

    fn tid(n: u16) -> TerritoryId {
        TerritoryId::new(n)
    }

    struct LandsFixture {
        alliances: std::collections::BTreeMap<crate::domain::catalog::AllianceId, crate::domain::api::openapi_gen::Alliance>,
        powers: std::collections::BTreeMap<crate::domain::catalog::PowerId, crate::domain::api::openapi_gen::Power>,
        units: std::collections::BTreeMap<crate::domain::catalog::UnitId, crate::domain::api::openapi_gen::Unit>,
        territories: std::collections::BTreeMap<TerritoryId, ApiTerritory>,
        structures: std::collections::BTreeMap<crate::domain::catalog::StructureId, crate::domain::api::openapi_gen::Structure>,
    }

    impl LandsFixture {
        fn with_n_lands(n: usize) -> Self {
            use crate::domain::catalog::UnitId;
            use std::collections::BTreeMap;
            Self {
                alliances: alliances_axis(),
                powers: powers_red(),
                units: BTreeMap::from([(UnitId::new(0), UNIT_INFANTRY.clone())]),
                territories: (0..n)
                    .map(|i| {
                        (
                            TerritoryId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")),
                            ApiTerritory::land(1, RED),
                        )
                    })
                    .collect(),
                structures: BTreeMap::new(),
            }
        }

        fn catalogs(&self) -> Catalogs<'_> {
            Catalogs::from_maps(
                &self.alliances,
                &self.powers,
                &self.units,
                &self.territories,
                &self.structures,
                Catalogs::empty_techs(),
            )
            .expect("catalogs")
        }
    }

    #[test]
    fn territories_within_single_node_yields_origin_only() {
        let fixture = LandsFixture::with_n_lands(1);
        let catalogs = fixture.catalogs();
        let board = BoardTopology::new(&catalogs, [] as [(u16, u16); 0]);
        let reached: Vec<_> = board.territories_within(tid(0), 2).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0)]);
    }

    #[test]
    fn territories_within_line_graph_distances() {
        let fixture = LandsFixture::with_n_lands(4);
        let catalogs = fixture.catalogs();
        let board = BoardTopology::new(&catalogs, [(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)]);
        let reached: Vec<_> = board.territories_within(tid(0), 2).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1), (tid(2), 2)]);
    }

    #[test]
    fn territories_within_respects_max_distance() {
        let fixture = LandsFixture::with_n_lands(4);
        let catalogs = fixture.catalogs();
        let board = BoardTopology::new(&catalogs, [(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)]);
        let reached: Vec<_> = board.territories_within(tid(0), 1).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1)]);
    }

    #[test]
    fn territories_within_cycle_within_range() {
        let fixture = LandsFixture::with_n_lands(3);
        let catalogs = fixture.catalogs();
        let board = BoardTopology::new(&catalogs, [(0u16, 1u16), (1u16, 2u16), (2u16, 0u16)]);
        let mut reached: Vec<_> = board.territories_within(tid(0), 2).map(|(t, d)| (t.id, d)).collect();
        reached.sort_by_key(|(id, _)| id.get());
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1), (tid(2), 1)]);
    }

    #[test]
    fn territories_within_zero_distance_is_origin_only() {
        let fixture = LandsFixture::with_n_lands(3);
        let catalogs = fixture.catalogs();
        let board = BoardTopology::new(&catalogs, [(0u16, 1u16), (1u16, 2u16)]);
        let reached: Vec<_> = board.territories_within(tid(0), 0).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0)]);
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
