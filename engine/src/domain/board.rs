use std::collections::{BTreeSet, HashSet, VecDeque};

use super::catalog::{CatalogResolved, Catalogs, TerritoryDef, TerritoryId};
use super::ruleset::ValidateError;
use crate::domain::api::openapi_gen::TerritoryKind;

/// BFS iterator over territories reachable within a hop limit from an origin.
pub struct TerritoriesWithinRange<'a> {
    board: &'a BoardTopology,
    max_distance: u16,
    queue: VecDeque<(TerritoryId, u16)>,
    visited: HashSet<TerritoryId>,
}

impl Iterator for TerritoriesWithinRange<'_> {
    type Item = (TerritoryId, u16);

    fn next(&mut self) -> Option<Self::Item> {
        let (current, distance) = self.queue.pop_front()?;
        if distance < self.max_distance {
            for &neighbor in self.board.neighbors(current) {
                if self.visited.insert(neighbor) {
                    self.queue.push_back((neighbor, distance + 1));
                }
            }
        }
        Some((current, distance))
    }
}

/// Control-gated sea passage overlaying an undirected adjacency edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canal {
    pub name: String,
    a: TerritoryId,
    b: TerritoryId,
    pub controllers: Vec<TerritoryId>,
}

impl Canal {
    pub fn new(
        name: impl Into<String>,
        a: impl Into<TerritoryId>,
        b: impl Into<TerritoryId>,
        controllers: impl IntoIterator<Item = impl Into<TerritoryId>>,
    ) -> Self {
        let a = a.into();
        let b = b.into();
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        Self {
            name: name.into(),
            a,
            b,
            controllers: controllers.into_iter().map(Into::into).collect(),
        }
    }

    pub fn endpoints(&self) -> (TerritoryId, TerritoryId) {
        (self.a, self.b)
    }

    pub fn connects(&self, x: TerritoryId, y: TerritoryId) -> bool {
        (self.a == x && self.b == y) || (self.a == y && self.b == x)
    }
}

/// Board topology: undirected adjacency plus optional control-gated sea passages.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BoardTopology {
    adjacency: Vec<Vec<TerritoryId>>,
    canals: Vec<Canal>,
}

impl BoardTopology {
    pub fn new<E, A, B>(territory_count: usize, edges: E) -> Self
    where
        E: IntoIterator<Item = (A, B)>,
        A: Into<TerritoryId>,
        B: Into<TerritoryId>,
    {
        let mut adjacency = vec![Vec::new(); territory_count];
        for (a, b) in edges {
            let a = a.into();
            let b = b.into();
            let ai = a.as_usize();
            let bi = b.as_usize();
            if ai < territory_count && bi < territory_count && a != b && !adjacency[ai].contains(&b) {
                adjacency[ai].push(b);
                adjacency[bi].push(a);
            }
        }
        Self { adjacency, canals: Vec::new() }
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
        id.as_usize() < self.adjacency.len()
    }

    pub fn neighbors(&self, id: TerritoryId) -> &[TerritoryId] {
        self.adjacency.get(id.as_usize()).map(Vec::as_slice).unwrap_or_else(|| panic!("unknown territory `{id}` after validation"))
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

    pub(crate) fn validate_edges(territory_count: usize, edges: &[(TerritoryId, TerritoryId)]) -> Vec<ValidateError> {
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

    pub(crate) fn validate_canals(&self, catalogs: &Catalogs) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let mut seen_edges = BTreeSet::new();
        for canal in &self.canals {
            if canal.name.is_empty() {
                errors.push(ValidateError::EmptyCanalName);
            }
            if canal.a == canal.b {
                errors.push(ValidateError::CanalEndpointsNotDistinct { name: canal.name.clone() });
            }
            if canal.controllers.is_empty() {
                errors.push(ValidateError::EmptyCanalControllers { name: canal.name.clone() });
            }

            let mut seen_controllers = BTreeSet::new();
            for &controller in &canal.controllers {
                match TerritoryDef::from_wire(&catalogs, &(controller)) {
                    Err(_) => errors.push(ValidateError::UnknownTerritory(controller)),
                    Ok(territory) if territory.kind != TerritoryKind::Land => {
                        errors.push(ValidateError::CanalControllerNotLand {
                            name: canal.name.clone(),
                            territory: controller,
                        });
                    }
                    Ok(_) => {}
                }
                if !seen_controllers.insert(controller) {
                    errors.push(ValidateError::DuplicateCanalController {
                        name: canal.name.clone(),
                        territory: controller,
                    });
                }
            }

            for endpoint in [canal.a, canal.b] {
                match TerritoryDef::from_wire(&catalogs, &(endpoint)) {
                    Err(_) => errors.push(ValidateError::UnknownTerritory(endpoint)),
                    Ok(territory) if territory.kind != TerritoryKind::Sea => {
                        errors.push(ValidateError::CanalEndpointNotSea {
                            name: canal.name.clone(),
                            territory: endpoint,
                        });
                    }
                    Ok(_) => {}
                }
            }

            if canal.a != canal.b
                && !self.neighbors(canal.a).contains(&canal.b)
                && TerritoryDef::from_wire(&catalogs, &(canal.a)).is_ok()
                && TerritoryDef::from_wire(&catalogs, &(canal.b)).is_ok()
            {
                errors.push(ValidateError::CanalEndpointsNotAdjacent {
                    name: canal.name.clone(),
                    a: canal.a,
                    b: canal.b,
                });
            }

            if canal.a != canal.b && !seen_edges.insert((canal.a, canal.b)) {
                errors.push(ValidateError::DuplicateCanal { a: canal.a, b: canal.b });
            }
        }
        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tid(n: u16) -> TerritoryId {
        TerritoryId::new(n)
    }

    #[test]
    fn territories_within_single_node_yields_origin_only() {
        let board = BoardTopology::new(1, [] as [(u16, u16); 0]);
        let reached: Vec<_> = board.territories_within(tid(0), 2).collect();
        assert_eq!(reached, [(tid(0), 0)]);
    }

    #[test]
    fn territories_within_line_graph_distances() {
        let board = BoardTopology::new(4, [(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)]);
        let reached: Vec<_> = board.territories_within(tid(0), 2).collect();
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1), (tid(2), 2)]);
    }

    #[test]
    fn territories_within_respects_max_distance() {
        let board = BoardTopology::new(4, [(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)]);
        let reached: Vec<_> = board.territories_within(tid(0), 1).collect();
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1)]);
    }

    #[test]
    fn territories_within_cycle_within_range() {
        let board = BoardTopology::new(3, [(0u16, 1u16), (1u16, 2u16), (2u16, 0u16)]);
        let mut reached: Vec<_> = board.territories_within(tid(0), 2).collect();
        reached.sort_by_key(|(id, _)| id.get());
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1), (tid(2), 1)]);
    }

    #[test]
    fn territories_within_zero_distance_is_origin_only() {
        let board = BoardTopology::new(3, [(0u16, 1u16), (1u16, 2u16)]);
        let reached: Vec<_> = board.territories_within(tid(0), 0).collect();
        assert_eq!(reached, [(tid(0), 0)]);
    }
}
