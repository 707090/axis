use std::collections::{BTreeMap, HashSet, VecDeque};

use crate::domain::api::openapi_gen::TerritoryTrait;
use crate::domain::board::Canal;
use crate::domain::catalog::{Territory, TerritoryId};

/// Board under domain [`Rules`](super::Rules): owned territories, undirected adjacency, and canals.
///
/// Lookups resolve from [`Self::territories`] (no embedded catalog arc).
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub territories: BTreeMap<TerritoryId, Territory>,
    adjacency: BTreeMap<TerritoryId, Vec<TerritoryId>>,
    canals: Vec<Canal>,
}

/// BFS iterator over territories reachable within a hop limit from an origin.
pub struct TerritoriesWithinRange<'b> {
    board: &'b Board,
    max_distance: u16,
    queue: VecDeque<(TerritoryId, u16)>,
    visited: HashSet<TerritoryId>,
}

impl Iterator for TerritoriesWithinRange<'_> {
    type Item = (Territory, u16);

    fn next(&mut self) -> Option<Self::Item> {
        let (current, distance) = self.queue.pop_front()?;
        if distance < self.max_distance {
            for &neighbor in self.board.neighbors(current) {
                let territory = *self.board.expect_territory(neighbor);
                if territory.has_trait(TerritoryTrait::Impassable) {
                    continue;
                }
                if self.visited.insert(neighbor) {
                    self.queue.push_back((neighbor, distance + 1));
                }
            }
        }
        Some((*self.board.expect_territory(current), distance))
    }
}

impl Board {
    /// Build adjacency for every territory in `territories`, adding undirected `edges`.
    ///
    /// Unknown endpoint ids and self-loops are skipped (wire validation rejects them first).
    pub fn new<E, A, B>(territories: BTreeMap<TerritoryId, Territory>, edges: E) -> Self
    where
        E: IntoIterator<Item = (A, B)>,
        A: Into<TerritoryId>,
        B: Into<TerritoryId>,
    {
        let mut adjacency: BTreeMap<TerritoryId, Vec<TerritoryId>> = territories.keys().copied().map(|id| (id, Vec::new())).collect();
        for (a, b) in edges {
            let a = a.into();
            let b = b.into();
            if a == b {
                continue;
            }
            if !adjacency.contains_key(&a) || !adjacency.contains_key(&b) {
                continue;
            }
            let neighbors_a = adjacency.get_mut(&a).expect("territory present");
            if neighbors_a.contains(&b) {
                continue;
            }
            neighbors_a.push(b);
            adjacency.get_mut(&b).expect("territory present").push(a);
        }
        Self {
            territories,
            adjacency,
            canals: Vec::new(),
        }
    }

    pub fn territory(&self, id: TerritoryId) -> Option<&Territory> {
        self.territories.get(&id)
    }

    pub fn expect_territory(&self, id: TerritoryId) -> &Territory {
        self.territory(id).unwrap_or_else(|| panic!("unknown territory `{id}`"))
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

    pub fn neighbors(&self, id: TerritoryId) -> &[TerritoryId] {
        self.adjacency.get(&id).map(Vec::as_slice).unwrap_or_else(|| panic!("unknown territory `{id}` after validation"))
    }

    pub fn is_adjacent(&self, a: TerritoryId, b: TerritoryId) -> bool {
        self.neighbors(a).contains(&b)
    }

    /// Iterate territories within `max_distance` hops of `origin` (inclusive), in BFS order.
    ///
    /// Does not enter [`TerritoryTrait::Impassable`] neighbors (they are neither visited nor yielded
    /// unless `origin` itself is impassable).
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

    pub fn iter_territories(&self) -> impl Iterator<Item = TerritoryId> + '_ {
        self.territories.keys().copied()
    }

    /// Undirected edge list reconstructed from adjacency (`a < b` per pair).
    pub fn edge_pairs(&self) -> Vec<(TerritoryId, TerritoryId)> {
        let mut edges = Vec::new();
        for (&a, neighbors) in &self.adjacency {
            for &b in neighbors {
                if a < b {
                    edges.push((a, b));
                }
            }
        }
        edges
    }
}
