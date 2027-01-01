use serde::{Deserialize, Serialize};

use crate::fifo::SECTION_112A_EXEMPTION_PAISE;
use crate::policy::BPS_TOTAL;
use crate::rebalance::{CESS_MULTIPLIER_BPS, EQUITY_LTCG_BASE_BPS};

const SCALE: i128 = 1_000_000_000;
const MAX_HORIZON_YEARS: u8 = 40;
const MAX_CAGR_BPS: u16 = 4_000;
const MAX_INFLATION_BPS: u16 = 2_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SipScenarioKind {
    ContinueCurrent,
    StepUp {
        annual_step_up_bps: u16,
    },
    StopAfterYears {
        stop_after_years: u8,
    },
    StopNow,
    Custom {
        monthly_sip_paise: i64,
        annual_step_up_bps: u16,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SipScenario {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub kind: SipScenarioKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectionRequest {
    pub current_corpus_paise: i64,
    pub current_cost_basis_paise: i64,
    pub base_monthly_sip_paise: i64,
    pub horizon_years: u8,
    pub expected_cagr_bps: u16,
    pub inflation_bps: u16,
    #[serde(default)]
    pub annual_ltcg_harvest: bool,
    pub scenarios: Vec<SipScenario>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectionYearPoint {
    pub year: u8,
    pub invested_paise: i64,
    pub nominal_value_paise: i64,
    pub real_value_paise: i64,
    pub est_post_tax_value_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScenarioProjection {
    pub id: String,
    pub label: String,
    pub points: Vec<ProjectionYearPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectionResult {
    pub horizon_years: u8,
    pub expected_cagr_bps: u16,
    pub inflation_bps: u16,
    pub annual_ltcg_harvest: bool,
    pub scenarios: Vec<ScenarioProjection>,
}

/// Converts annual CAGR in basis points to a scaled monthly compounding factor (`SCALE = 10^9`).
fn monthly_factor_scaled(annual_bps: u16) -> i128 {
    let annual = 1.0 + f64::from(annual_bps) / f64::from(BPS_TOTAL);
    let monthly = annual.powf(1.0 / 12.0);
    (monthly * SCALE as f64).round() as i128
}

/// Computes estimated post-tax corpus value in integer paise assuming equity LTCG
/// (12.5% + 4% cess, excl. surcharge) on embedded gains above the ₹1.25L Sec 112A exemption.
fn est_post_tax_value(nominal_paise: i64, cost_basis_paise: i64) -> i64 {
    let gain = (nominal_paise - cost_basis_paise).max(0);
    let taxable = (gain - SECTION_112A_EXEMPTION_PAISE).max(0);
    if taxable <= 0 {
        return nominal_paise;
    }
    let tax = ((taxable as i128) * EQUITY_LTCG_BASE_BPS * CESS_MULTIPLIER_BPS
        / (i128::from(BPS_TOTAL) * i128::from(BPS_TOTAL))) as i64;
    nominal_paise.saturating_sub(tax)
}

/// Computes deterministic multi-scenario portfolio growth projections using
/// fixed-point `i128` monthly compounding.
pub fn run_sip_projection(req: &ProjectionRequest) -> Result<ProjectionResult, String> {
    if req.horizon_years == 0 || req.horizon_years > MAX_HORIZON_YEARS {
        return Err(format!(
            "Horizon must be between 1 and {MAX_HORIZON_YEARS} years."
        ));
    }
    if req.expected_cagr_bps > MAX_CAGR_BPS {
        return Err("Expected CAGR must be between 0% and 40%.".to_string());
    }
    if req.inflation_bps > MAX_INFLATION_BPS {
        return Err("Inflation assumption must be between 0% and 20%.".to_string());
    }
    if req.current_corpus_paise < 0 || req.current_cost_basis_paise < 0 {
        return Err("Corpus and cost basis must be non-negative.".to_string());
    }
    if req.base_monthly_sip_paise < 0 {
        return Err("Monthly SIP must be non-negative.".to_string());
    }
    if req.scenarios.len() > 20 {
        return Err("Maximum 20 scenarios allowed per projection.".to_string());
    }
    for scen in &req.scenarios {
        match scen.kind {
            SipScenarioKind::StepUp { annual_step_up_bps }
            | SipScenarioKind::Custom {
                annual_step_up_bps, ..
            } if annual_step_up_bps > 5_000 => {
                return Err("Annual step-up must be between 0% and 50%.".to_string());
            }
            SipScenarioKind::Custom {
                monthly_sip_paise, ..
            } if monthly_sip_paise < 0 => {
                return Err("Custom monthly SIP must be non-negative.".to_string());
            }
            _ => {}
        }
    }

    let m_factor = monthly_factor_scaled(req.expected_cagr_bps);
    let inf_factor = SCALE + (i128::from(req.inflation_bps) * SCALE) / i128::from(BPS_TOTAL);
    let start_corpus = req.current_corpus_paise;
    let start_basis = req.current_cost_basis_paise;

    let mut out_scenarios = Vec::with_capacity(req.scenarios.len());

    for scen in &req.scenarios {
        let mut corpus: i128 = i128::from(start_corpus);
        let mut invested: i128 = i128::from(start_basis);
        let mut tax_basis: i128 = i128::from(start_basis);
        let mut deflator: i128 = SCALE;

        let (initial_sip, step_up_bps, stop_after_years) = match scen.kind {
            SipScenarioKind::ContinueCurrent => (req.base_monthly_sip_paise, 0u16, None),
            SipScenarioKind::StepUp { annual_step_up_bps } => {
                (req.base_monthly_sip_paise, annual_step_up_bps, None)
            }
            SipScenarioKind::StopAfterYears { stop_after_years } => {
                (req.base_monthly_sip_paise, 0u16, Some(stop_after_years))
            }
            SipScenarioKind::StopNow => (0i64, 0u16, Some(0)),
            SipScenarioKind::Custom {
                monthly_sip_paise,
                annual_step_up_bps,
            } => (monthly_sip_paise.max(0), annual_step_up_bps, None),
        };

        let mut current_sip: i128 = i128::from(initial_sip);
        let mut points = Vec::with_capacity(usize::from(req.horizon_years) + 1);

        points.push(ProjectionYearPoint {
            year: 0,
            invested_paise: start_basis,
            nominal_value_paise: start_corpus,
            real_value_paise: start_corpus,
            est_post_tax_value_paise: est_post_tax_value(start_corpus, start_basis),
        });

        for yr in 1..=req.horizon_years {
            let contributing = stop_after_years.is_none_or(|stop| yr <= stop);
            let month_sip = if contributing { current_sip } else { 0 };

            for _ in 0..12 {
                corpus = (corpus.saturating_mul(m_factor)) / SCALE;
                if month_sip > 0 {
                    corpus = corpus.saturating_add(month_sip);
                    invested = invested.saturating_add(month_sip);
                    tax_basis = tax_basis.saturating_add(month_sip);
                }
            }

            deflator = (deflator.saturating_mul(inf_factor)) / SCALE;
            let nom = corpus.clamp(0, i128::from(i64::MAX)) as i64;
            let inv = invested.clamp(0, i128::from(i64::MAX)) as i64;
            let basis_before_harvest = tax_basis.clamp(0, i128::from(i64::MAX)) as i64;
            let real = ((corpus.saturating_mul(SCALE)) / deflator.max(1))
                .clamp(0, i128::from(i64::MAX)) as i64;

            // Evaluate post-tax liquidation using pre-harvest basis (no double-exemption in same year).
            points.push(ProjectionYearPoint {
                year: yr,
                invested_paise: inv,
                nominal_value_paise: nom,
                real_value_paise: real,
                est_post_tax_value_paise: est_post_tax_value(nom, basis_before_harvest),
            });

            // Optional annual March ₹1.25L tax-free cost-basis step-up carries into next year.
            if req.annual_ltcg_harvest && corpus > tax_basis {
                let embedded_gain = corpus - tax_basis;
                let step = embedded_gain.min(i128::from(SECTION_112A_EXEMPTION_PAISE));
                tax_basis = tax_basis.saturating_add(step);
            }

            if step_up_bps > 0 && contributing {
                current_sip = (current_sip
                    .saturating_mul(i128::from(BPS_TOTAL) + i128::from(step_up_bps)))
                    / i128::from(BPS_TOTAL);
            }
        }

        out_scenarios.push(ScenarioProjection {
            id: scen.id.clone(),
            label: scen.label.clone(),
            points,
        });
    }

    Ok(ProjectionResult {
        horizon_years: req.horizon_years,
        expected_cagr_bps: req.expected_cagr_bps,
        inflation_bps: req.inflation_bps,
        annual_ltcg_harvest: req.annual_ltcg_harvest,
        scenarios: out_scenarios,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_req(annual_ltcg_harvest: bool) -> ProjectionRequest {
        ProjectionRequest {
            current_corpus_paise: 100_000_000,    // ₹10L
            current_cost_basis_paise: 80_000_000, // ₹8L
            base_monthly_sip_paise: 2_500_000,    // ₹25k/mo
            horizon_years: 10,
            expected_cagr_bps: 1_200, // 12%
            inflation_bps: 600,       // 6%
            annual_ltcg_harvest,
            scenarios: vec![
                SipScenario {
                    id: "stop".into(),
                    label: "Stop SIP Now".into(),
                    kind: SipScenarioKind::StopNow,
                },
                SipScenario {
                    id: "coast".into(),
                    label: "Stop After 5Y".into(),
                    kind: SipScenarioKind::StopAfterYears {
                        stop_after_years: 5,
                    },
                },
                SipScenario {
                    id: "cont".into(),
                    label: "Continue Current".into(),
                    kind: SipScenarioKind::ContinueCurrent,
                },
                SipScenario {
                    id: "step".into(),
                    label: "Step-Up 10%/yr".into(),
                    kind: SipScenarioKind::StepUp {
                        annual_step_up_bps: 1_000,
                    },
                },
            ],
        }
    }

    #[test]
    fn scenario_ordering_and_real_discounting_hold() {
        let res = run_sip_projection(&base_req(false)).unwrap();
        let last = |id: &str| {
            res.scenarios
                .iter()
                .find(|s| s.id == id)
                .unwrap()
                .points
                .last()
                .unwrap()
                .clone()
        };

        let stop = last("stop");
        let coast = last("coast");
        let cont = last("cont");
        let step = last("step");

        assert!(stop.nominal_value_paise < coast.nominal_value_paise);
        assert!(coast.nominal_value_paise < cont.nominal_value_paise);
        assert!(cont.nominal_value_paise < step.nominal_value_paise);
        assert!(step.real_value_paise < step.nominal_value_paise);
        assert!(step.est_post_tax_value_paise < step.nominal_value_paise);
        assert_eq!(stop.invested_paise, 80_000_000);
        assert_eq!(coast.invested_paise, 80_000_000 + 2_500_000 * 60);
        assert_eq!(cont.invested_paise, 80_000_000 + 2_500_000 * 120);
    }

    #[test]
    fn annual_ltcg_harvest_reduces_terminal_tax_drag() {
        let no_h = run_sip_projection(&base_req(false)).unwrap();
        let yes_h = run_sip_projection(&base_req(true)).unwrap();
        let cont_no = no_h.scenarios[2].points.last().unwrap();
        let cont_yes = yes_h.scenarios[2].points.last().unwrap();
        assert_eq!(cont_no.nominal_value_paise, cont_yes.nominal_value_paise);
        assert!(cont_yes.est_post_tax_value_paise > cont_no.est_post_tax_value_paise);
    }

    #[test]
    fn rejects_out_of_bounds_inputs() {
        let mut r = base_req(false);
        r.horizon_years = 0;
        assert!(run_sip_projection(&r).is_err());
        r.horizon_years = 41;
        assert!(run_sip_projection(&r).is_err());
    }

    #[test]
    fn underwater_basis_is_preserved_and_no_year1_double_exemption() {
        let req = ProjectionRequest {
            current_corpus_paise: 85_000_000,      // ₹8.5L current
            current_cost_basis_paise: 100_000_000, // ₹10L invested
            base_monthly_sip_paise: 0,
            horizon_years: 1,
            expected_cagr_bps: 0,
            inflation_bps: 0,
            annual_ltcg_harvest: true,
            scenarios: vec![SipScenario {
                id: "stop".into(),
                label: "Stop".into(),
                kind: SipScenarioKind::StopNow,
            }],
        };
        let res = run_sip_projection(&req).unwrap();
        assert_eq!(res.scenarios[0].points[0].invested_paise, 100_000_000);
        assert_eq!(res.scenarios[0].points[1].invested_paise, 100_000_000);

        // Year 1 with ₹3L gain: only ONE ₹1.25L exemption applies (not ₹2.50L).
        let req2 = ProjectionRequest {
            current_corpus_paise: 130_000_000,
            current_cost_basis_paise: 100_000_000,
            base_monthly_sip_paise: 0,
            horizon_years: 1,
            expected_cagr_bps: 0,
            inflation_bps: 0,
            annual_ltcg_harvest: true,
            scenarios: vec![SipScenario {
                id: "s".into(),
                label: "S".into(),
                kind: SipScenarioKind::StopNow,
            }],
        };
        let no_h = run_sip_projection(&ProjectionRequest {
            annual_ltcg_harvest: false,
            ..req2.clone()
        })
        .unwrap();
        let yes_h = run_sip_projection(&req2).unwrap();
        assert_eq!(
            no_h.scenarios[0].points[1].est_post_tax_value_paise,
            yes_h.scenarios[0].points[1].est_post_tax_value_paise
        );
    }
}
