use super::catalog::TerritoryId;
use crate::openapi_gen::Territory;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Board {
    /// Dense catalog: index is `TerritoryId`.
    pub territories: Vec<Territory>,
    adjacency: Vec<Vec<TerritoryId>>,
    // TODO: canal / strait movement restrictions as their own field (Suez, Panama, Gibraltar, etc.).
}

impl Board {
    pub fn new<E, A, B>(territories: Vec<Territory>, edges: E) -> Self
    where
        E: IntoIterator<Item = (A, B)>,
        A: Into<TerritoryId>,
        B: Into<TerritoryId>,
    {
        let n = territories.len();
        let mut adjacency = vec![Vec::new(); n];
        for (a, b) in edges {
            let a = a.into();
            let b = b.into();
            let ai = a.as_usize();
            let bi = b.as_usize();
            if ai < n && bi < n && a != b && !adjacency[ai].contains(&b) {
                adjacency[ai].push(b);
                adjacency[bi].push(a);
            }
        }
        Self {
            territories,
            adjacency,
        }
    }

    pub fn has_territory(&self, id: TerritoryId) -> bool {
        id.as_usize() < self.territories.len()
    }

    pub fn territory(&self, id: TerritoryId) -> Option<&Territory> {
        self.territories.get(id.as_usize())
    }

    pub fn iter(&self) -> impl Iterator<Item = (TerritoryId, &Territory)> {
        self.territories
            .iter()
            .enumerate()
            .map(|(index, territory)| (TerritoryId::from_index(index), territory))
    }

    pub fn neighbors(&self, id: TerritoryId) -> &[TerritoryId] {
        self.adjacency
            .get(id.as_usize())
            .map(Vec::as_slice)
            .unwrap_or_else(|| panic!("unknown territory `{id}` after validation"))
    }
}
