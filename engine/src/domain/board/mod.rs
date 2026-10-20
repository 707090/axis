use super::catalog::TerritoryId;

/// Control-gated sea passage overlaying an undirected adjacency edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canal {
    pub id: String,
    pub name: String,
    a: TerritoryId,
    b: TerritoryId,
    pub controllers: Vec<TerritoryId>,
}

impl Canal {
    pub fn new(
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

    pub fn endpoints(&self) -> (TerritoryId, TerritoryId) {
        (self.a, self.b)
    }

    pub fn connects(&self, x: TerritoryId, y: TerritoryId) -> bool {
        (self.a == x && self.b == y) || (self.a == y && self.b == x)
    }
}

/// Owned canal endpoints/controllers used while assembling a ruleset before rules exist.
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

    pub fn into_canal(&self) -> Canal {
        Canal {
            id: self.id.clone(),
            name: self.name.clone(),
            a: self.a,
            b: self.b,
            controllers: self.controllers.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::api::openapi_gen::Territory as ApiTerritory;
    use crate::domain::catalog::test::{RED, UNIT_INFANTRY, alliances_axis, powers_red};
    use crate::domain::catalog::{TerritoryId, UnitId};
    use crate::domain::rules::{Board, Rules, empty_techs};
    use std::collections::BTreeMap;

    fn tid(n: u16) -> TerritoryId {
        TerritoryId::new(n)
    }

    fn board_with_n_lands(n: usize, edges: &[(u16, u16)]) -> Board {
        let territories: BTreeMap<_, _> = (0..n)
            .map(|i| {
                (
                    TerritoryId::from(u16::try_from(i).expect("catalog exceeds u16::MAX")),
                    ApiTerritory::land(1, RED),
                )
            })
            .collect();
        let units = BTreeMap::from([(UnitId::new(0), UNIT_INFANTRY.clone())]);
        let edge_ids: Vec<_> = edges.iter().copied().map(|(a, b)| (TerritoryId::new(a), TerritoryId::new(b))).collect();
        Rules::from_maps(
            &alliances_axis(),
            &powers_red(),
            &units,
            &territories,
            &BTreeMap::new(),
            empty_techs(),
            edge_ids,
            &[],
            crate::domain::rules::Victory::default(),
            None,
        )
        .expect("rules")
        .board
    }

    #[test]
    fn territories_within_single_node_yields_origin_only() {
        let board = board_with_n_lands(1, &[]);
        let reached: Vec<_> = board.territories_within(tid(0), 2).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0)]);
    }

    #[test]
    fn territories_within_line_graph_distances() {
        let board = board_with_n_lands(4, &[(0, 1), (1, 2), (2, 3)]);
        let reached: Vec<_> = board.territories_within(tid(0), 2).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1), (tid(2), 2)]);
    }

    #[test]
    fn territories_within_respects_max_distance() {
        let board = board_with_n_lands(4, &[(0, 1), (1, 2), (2, 3)]);
        let reached: Vec<_> = board.territories_within(tid(0), 1).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1)]);
    }

    #[test]
    fn territories_within_cycle_within_range() {
        let board = board_with_n_lands(3, &[(0, 1), (1, 2), (2, 0)]);
        let mut reached: Vec<_> = board.territories_within(tid(0), 2).map(|(t, d)| (t.id, d)).collect();
        reached.sort_by_key(|(id, _)| id.get());
        assert_eq!(reached, [(tid(0), 0), (tid(1), 1), (tid(2), 1)]);
    }

    #[test]
    fn territories_within_zero_distance_is_origin_only() {
        let board = board_with_n_lands(3, &[(0, 1), (1, 2)]);
        let reached: Vec<_> = board.territories_within(tid(0), 0).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0)]);
    }

    #[test]
    fn territories_within_skips_impassable_neighbors() {
        use crate::domain::api::openapi_gen::TerritoryTrait;

        let territories = BTreeMap::from([
            (tid(0), ApiTerritory::land(1, RED)),
            (
                tid(1),
                ApiTerritory::land_neutral(0).with_trait(TerritoryTrait::Impassable).with_trait(TerritoryTrait::Neutral),
            ),
            (tid(2), ApiTerritory::land(1, RED)),
        ]);
        let units = BTreeMap::from([(UnitId::new(0), UNIT_INFANTRY.clone())]);
        let board = Rules::from_maps(
            &alliances_axis(),
            &powers_red(),
            &units,
            &territories,
            &BTreeMap::new(),
            empty_techs(),
            [(tid(0), tid(1)), (tid(1), tid(2))],
            &[],
            crate::domain::rules::Victory::default(),
            None,
        )
        .expect("rules")
        .board;

        let reached: Vec<_> = board.territories_within(tid(0), 4).map(|(t, d)| (t.id, d)).collect();
        assert_eq!(reached, [(tid(0), 0)]);
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
