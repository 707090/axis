use std::collections::{BTreeSet, HashSet, VecDeque};

use super::catalog::{CatalogResolved, Catalogs, TerritoryDef, TerritoryId};
use super::ruleset::ValidateError;
use crate::domain::api::openapi_gen::TerritoryKind;

/// BFS iterator over territories reachable within a hop limit from an origin.
pub struct TerritoriesWithinRange<'b, 'a> {
    board: &'b BoardTopology<'a>,
    max_distance: u16,
    queue: VecDeque<(TerritoryId, u16)>,
    visited: HashSet<TerritoryId>,
}

impl<'b, 'a> Iterator for TerritoriesWithinRange<'b, 'a> {
    type Item = (TerritoryDef<'a>, u16);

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
pub struct Canal<'a> {
    pub id: String,
    pub name: String,
    a: TerritoryDef<'a>,
    b: TerritoryDef<'a>,
    pub controllers: Vec<TerritoryDef<'a>>,
}

impl<'a> Canal<'a> {
    pub fn new(
        catalogs: &'a Catalogs,
        id: impl Into<String>,
        name: impl Into<String>,
        a: impl Into<TerritoryId>,
        b: impl Into<TerritoryId>,
        controllers: impl IntoIterator<Item = impl Into<TerritoryId>>,
    ) -> Self {
        let a = TerritoryDef::expect_from_wire(catalogs, &a.into());
        let b = TerritoryDef::expect_from_wire(catalogs, &b.into());
        let (a, b) = if a.id <= b.id { (a, b) } else { (b, a) };
        Self {
            id: id.into(),
            name: name.into(),
            a,
            b,
            controllers: controllers.into_iter().map(|id| TerritoryDef::expect_from_wire(catalogs, &id.into())).collect(),
        }
    }

    pub fn endpoints(&self) -> (TerritoryDef<'a>, TerritoryDef<'a>) {
        (self.a, self.b)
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

    pub fn resolve<'a>(&self, catalogs: &'a Catalogs) -> Canal<'a> {
        Canal::new(catalogs, self.id.clone(), self.name.clone(), self.a, self.b, self.controllers.iter().copied())
    }
}

#[cfg(any(test, feature = "test-support"))]
impl CanalSpec {
    pub fn new(
        name: impl Into<String>,
        a: impl Into<TerritoryId>,
        b: impl Into<TerritoryId>,
        controllers: impl IntoIterator<Item = impl Into<TerritoryId>>,
    ) -> Self {
        let name = name.into();
        let id = canal_slug_from_name(&name);
        Self::with_id(id, name, a, b, controllers)
    }
}

/// Derive a canal slug from a display name for test builders (`Panama Canal` → `panama_canal`).
#[cfg(any(test, feature = "test-support"))]
fn canal_slug_from_name(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('_') {
            slug.push('_');
        }
    }
    while slug.ends_with('_') {
        slug.pop();
    }
    if slug.is_empty() || !slug.as_bytes()[0].is_ascii_lowercase() {
        slug.insert(0, 'c');
    }
    slug
}

/// Board topology: undirected adjacency plus optional control-gated sea passages.
///
/// Built from [`Catalogs`] so neighbors and canal endpoints are [`TerritoryDef`]s.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardTopology<'a> {
    catalogs: &'a Catalogs,
    adjacency: Vec<Vec<TerritoryDef<'a>>>,
    canals: Vec<Canal<'a>>,
}

impl<'a> BoardTopology<'a> {
    pub fn new<E, A, B>(catalogs: &'a Catalogs, edges: E) -> Self
    where
        E: IntoIterator<Item = (A, B)>,
        A: Into<TerritoryId>,
        B: Into<TerritoryId>,
    {
        let span = catalogs.territory_index_span();
        let mut adjacency = vec![Vec::new(); span];
        for (a, b) in edges {
            let a = a.into();
            let b = b.into();
            let ai = a.as_usize();
            let bi = b.as_usize();
            if catalogs.territories.contains_key(&a)
                && catalogs.territories.contains_key(&b)
                && a != b
                && ai < span
                && bi < span
                && !adjacency[ai].iter().any(|n: &TerritoryDef<'a>| n.id == b)
            {
                let a_def = TerritoryDef::expect_from_wire(catalogs, &a);
                let b_def = TerritoryDef::expect_from_wire(catalogs, &b);
                adjacency[ai].push(b_def);
                adjacency[bi].push(a_def);
            }
        }
        Self {
            catalogs,
            adjacency,
            canals: Vec::new(),
        }
    }

    pub fn catalogs(&self) -> &'a Catalogs {
        self.catalogs
    }

    pub fn territory(&self, id: TerritoryId) -> TerritoryDef<'a> {
        TerritoryDef::expect_from_wire(self.catalogs, &id)
    }

    pub fn canals(&self) -> &[Canal<'a>] {
        &self.canals
    }

    pub fn set_canals(&mut self, canals: Vec<Canal<'a>>) {
        self.canals = canals;
    }

    pub fn canal_between(&self, a: TerritoryId, b: TerritoryId) -> Option<&Canal<'a>> {
        self.canals.iter().find(|canal| canal.connects(a, b))
    }

    pub fn territory_count(&self) -> usize {
        self.catalogs.territories.len()
    }

    pub fn has_territory(&self, id: TerritoryId) -> bool {
        self.catalogs.territories.contains_key(&id)
    }

    pub fn neighbors(&self, id: TerritoryId) -> &[TerritoryDef<'a>] {
        self.adjacency.get(id.as_usize()).map(Vec::as_slice).unwrap_or_else(|| panic!("unknown territory `{id}` after validation"))
    }

    pub fn is_adjacent(&self, a: TerritoryId, b: TerritoryId) -> bool {
        self.neighbors(a).iter().any(|n| n.id == b)
    }

    /// Iterate territories within `max_distance` hops of `origin` (inclusive), in BFS order.
    ///
    /// Yields `(territory, distance)` starting with `origin` at distance `0`.
    pub fn territories_within<'b>(&'b self, origin: TerritoryId, max_distance: u16) -> TerritoriesWithinRange<'b, 'a> {
        let visited = HashSet::from([origin]);
        let queue = VecDeque::from([(origin, 0)]);
        TerritoriesWithinRange {
            board: self,
            max_distance,
            queue,
            visited,
        }
    }

    pub(crate) fn validate_canals(&self) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let mut seen_edges = BTreeSet::new();
        for canal in &self.canals {
            if canal.name.is_empty() {
                errors.push(ValidateError::EmptyCanalName);
            }
            if canal.a.id == canal.b.id {
                errors.push(ValidateError::CanalEndpointsNotDistinct { name: canal.name.clone() });
            }
            if canal.controllers.is_empty() {
                errors.push(ValidateError::EmptyCanalControllers { name: canal.name.clone() });
            }

            let mut seen_controllers = BTreeSet::new();
            for &controller in &canal.controllers {
                if controller.kind != TerritoryKind::Land {
                    errors.push(ValidateError::CanalControllerNotLand {
                        name: canal.name.clone(),
                        territory: controller.id,
                    });
                }
                if !seen_controllers.insert(controller.id) {
                    errors.push(ValidateError::DuplicateCanalController {
                        name: canal.name.clone(),
                        territory: controller.id,
                    });
                }
            }

            for endpoint in [canal.a, canal.b] {
                if endpoint.kind != TerritoryKind::Sea {
                    errors.push(ValidateError::CanalEndpointNotSea {
                        name: canal.name.clone(),
                        territory: endpoint.id,
                    });
                }
            }

            if canal.a.id != canal.b.id && !self.is_adjacent(canal.a.id, canal.b.id) {
                errors.push(ValidateError::CanalEndpointsNotAdjacent {
                    name: canal.name.clone(),
                    a: canal.a.id,
                    b: canal.b.id,
                });
            }

            if canal.a.id != canal.b.id && !seen_edges.insert((canal.a.id, canal.b.id)) {
                errors.push(ValidateError::DuplicateCanal { a: canal.a.id, b: canal.b.id });
            }
        }
        errors
    }
}

#[cfg(any(test, feature = "test-support"))]
impl BoardTopology<'_> {
    pub(crate) fn validate_edges(catalogs: &Catalogs, edges: &[(TerritoryId, TerritoryId)]) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let mut seen = BTreeSet::new();
        for &(a, b) in edges {
            if a == b {
                errors.push(ValidateError::SelfAdjacency(a));
                continue;
            }
            if !catalogs.territories.contains_key(&a) {
                errors.push(ValidateError::UnknownTerritory(a));
            }
            if !catalogs.territories.contains_key(&b) {
                errors.push(ValidateError::UnknownTerritory(b));
            }
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            if !seen.insert((a, b)) {
                errors.push(ValidateError::DuplicateConnection { a, b });
            }
        }
        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::catalogs::test::{UNIT_INFANTRY, alliances_axis, powers_red};
    use crate::domain::catalog::ids::test::RED;

    fn tid(n: u16) -> TerritoryId {
        TerritoryId::new(n)
    }

    fn catalogs_with_n_lands(n: usize) -> Catalogs {
        let territories: Vec<_> = (0..n).map(|_i| Territory::land(1, RED)).collect();
        Catalogs::from_parts(alliances_axis(), powers_red(), vec![UNIT_INFANTRY.unit.clone()], territories, vec![]).expect("catalogs")
    }

    #[test]
    fn territories_within_single_node_yields_origin_only() {
        let catalogs = catalogs_with_n_lands(1);
        let board = BoardTopology::new(&catalogs, [] as [(u16, u16); 0]);
        let reached: Vec<_> = board.territories_within(tid(0), 2).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0)]);
    }

    #[test]
    fn territories_within_line_graph_distances() {
        let catalogs = catalogs_with_n_lands(4);
        let board = BoardTopology::new(&catalogs, [(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)]);
        let reached: Vec<_> = board.territories_within(tid(0), 2).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1), (tid(2), 2)]);
    }

    #[test]
    fn territories_within_respects_max_distance() {
        let catalogs = catalogs_with_n_lands(4);
        let board = BoardTopology::new(&catalogs, [(0u16, 1u16), (1u16, 2u16), (2u16, 3u16)]);
        let reached: Vec<_> = board.territories_within(tid(0), 1).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1)]);
    }

    #[test]
    fn territories_within_cycle_within_range() {
        let catalogs = catalogs_with_n_lands(3);
        let board = BoardTopology::new(&catalogs, [(0u16, 1u16), (1u16, 2u16), (2u16, 0u16)]);
        let mut reached: Vec<_> = board.territories_within(tid(0), 2).map(|(t, d)| (t.id, d)).collect();
        reached.sort_by_key(|(id, _)| id.get());
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1), (tid(2), 1)]);
    }

    #[test]
    fn territories_within_zero_distance_is_origin_only() {
        let catalogs = catalogs_with_n_lands(3);
        let board = BoardTopology::new(&catalogs, [(0u16, 1u16), (1u16, 2u16)]);
        let reached: Vec<_> = board.territories_within(tid(0), 0).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0)]);
    }
}
