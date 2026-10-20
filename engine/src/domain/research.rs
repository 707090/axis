use super::catalog::{CatalogResolved, Tech, TechId};
use super::rules::ValidateError;
use crate::domain::api::openapi_gen;
use crate::domain::rules::Rules;

/// Resolved research tables from [`openapi_gen::ResearchRules`]
/// (`rules.options.research`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResearchRules {
    pub dice_cost: u16,
    /// Combat-style hit threshold: success when face <= this value.
    pub success_threshold: u16,
    /// Breakthrough charts; breakthrough picks uniformly among unowned entries.
    pub charts: Vec<Vec<Tech>>,
}

impl CatalogResolved for ResearchRules {
    type Input = openapi_gen::ResearchRules;
    type Output = ResearchRules;

    fn from_wire(rules: &Rules, wire: &openapi_gen::ResearchRules) -> Result<ResearchRules, ValidateError> {
        let mut charts = Vec::with_capacity(wire.charts.len());
        for (chart_idx, chart) in wire.charts.iter().enumerate() {
            let chart_idx = u16::try_from(chart_idx).unwrap_or(u16::MAX);
            let mut techs = Vec::with_capacity(chart.len());
            for (entry_idx, &tech_raw) in chart.iter().enumerate() {
                let index = u16::try_from(entry_idx).unwrap_or(u16::MAX);
                let tech_id = TechId::new(tech_raw);
                let tech = rules.try_tech(tech_id).map_err(|_| ValidateError::UnknownResearchChartTech {
                    chart: chart_idx,
                    index,
                    tech: tech_id,
                })?;
                techs.push(tech.clone());
            }
            charts.push(techs);
        }
        Ok(ResearchRules {
            dice_cost: wire.dice_cost,
            success_threshold: wire.success_threshold,
            charts,
        })
    }

    fn to_wire(_catalogs: &Rules, research: &ResearchRules) -> openapi_gen::ResearchRules {
        let charts = research.charts.iter().map(|chart| chart.iter().map(|tech| tech.id.get()).collect()).collect();
        openapi_gen::ResearchRules {
            dice_cost: research.dice_cost,
            success_threshold: research.success_threshold,
            charts,
        }
    }
}
