use std::collections::BTreeMap;

use super::catalog::{CatalogResolved, Catalogs, TechDef, TechId, UnitDef, UnitId};
use super::ruleset::{CatalogKind, ValidateError};
use crate::domain::api::openapi_gen;

/// Resolved research tables from [`openapi_gen::ResearchRules`]
/// (`optional_rules.research`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResearchRules<'a> {
    pub dice_cost: u16,
    /// Success when the die face is greater than or equal to this value.
    pub success_threshold: u16,
    /// Breakthrough charts; breakthrough picks uniformly among unowned entries.
    pub charts: Vec<Vec<TechDef<'a>>>,
    /// Improved Shipyards IPC discount per unit (subtracted from purchase cost).
    pub shipyard_discounts: BTreeMap<UnitDef<'a>, u16>,
}

impl<'a> CatalogResolved<'a> for ResearchRules<'a> {
    type Input = openapi_gen::ResearchRules;
    type Output = ResearchRules<'a>;

    fn from_wire(catalogs: &Catalogs<'a>, wire: &openapi_gen::ResearchRules) -> Result<ResearchRules<'a>, ValidateError> {
        let mut charts = Vec::with_capacity(wire.charts.len());
        for (chart_idx, chart) in wire.charts.iter().enumerate() {
            let chart_idx = u16::try_from(chart_idx).unwrap_or(u16::MAX);
            let mut techs = Vec::with_capacity(chart.len());
            for (entry_idx, &tech_raw) in chart.iter().enumerate() {
                let index = u16::try_from(entry_idx).unwrap_or(u16::MAX);
                let tech_id = TechId::new(tech_raw);
                let tech = TechDef::from_wire(catalogs, &tech_id).map_err(|_| ValidateError::UnknownResearchChartTech {
                    chart: chart_idx,
                    index,
                    tech: tech_id,
                })?;
                techs.push(tech);
            }
            charts.push(techs);
        }
        let mut shipyard_discounts = BTreeMap::new();
        if let Some(discounts) = wire.shipyard_discounts.as_ref() {
            for (key, &discount) in &discounts.additional_properties {
                let Ok(raw) = key.parse::<u16>() else {
                    return Err(ValidateError::InvalidCatalogKey {
                        kind: CatalogKind::Unit,
                        key: key.clone(),
                    });
                };
                let unit_id = UnitId::new(raw);
                let unit = UnitDef::from_wire(catalogs, &unit_id).map_err(|_| ValidateError::UnknownShipyardDiscountUnit(unit_id))?;
                shipyard_discounts.insert(unit, discount);
            }
        }
        Ok(ResearchRules {
            dice_cost: wire.dice_cost,
            success_threshold: wire.success_threshold,
            charts,
            shipyard_discounts,
        })
    }

    fn to_wire(catalogs: &Catalogs<'_>, research: &ResearchRules<'_>) -> openapi_gen::ResearchRules {
        let charts = research.charts.iter().map(|chart| chart.iter().map(|tech| TechDef::to_wire(catalogs, tech).get()).collect()).collect();
        let shipyard_discounts = if research.shipyard_discounts.is_empty() {
            None
        } else {
            Some(openapi_gen::ResearchRulesShipyardDiscounts {
                additional_properties: research
                    .shipyard_discounts
                    .iter()
                    .map(|(unit, &discount)| (UnitDef::to_wire(catalogs, unit).get().to_string(), discount))
                    .collect(),
            })
        };
        openapi_gen::ResearchRules {
            dice_cost: research.dice_cost,
            success_threshold: research.success_threshold,
            charts,
            shipyard_discounts,
        }
    }
}
