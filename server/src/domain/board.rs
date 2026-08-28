use std::collections::BTreeSet;

use super::catalog::TerritoryId;
use super::ruleset::ValidateError;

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
            if ai < territory_count && bi < territory_count && a != b && !adjacency[ai].contains(&b)
            {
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
        self.adjacency
            .get(id.as_usize())
            .map(Vec::as_slice)
            .unwrap_or_else(|| panic!("unknown territory `{id}` after validation"))
    }

    pub(crate) fn validate_edges(
        territory_count: usize,
        edges: &[(TerritoryId, TerritoryId)],
    ) -> Vec<ValidateError> {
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
