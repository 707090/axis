use std::collections::{BTreeSet, HashSet, VecDeque};

use super::catalog::TerritoryId;
use super::ruleset::ValidateError;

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

/// Adjacency-only board topology. Territory catalog data lives in [`Catalogs`](super::catalog::Catalogs).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BoardTopology {
    adjacency: Vec<Vec<TerritoryId>>,
    // TODO: canal / strait movement restrictions as their own field (Suez, Panama, Gibraltar, etc.).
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
        Self { adjacency }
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
