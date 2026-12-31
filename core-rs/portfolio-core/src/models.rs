use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthInfo {
    pub status: String,
    pub engine: String,
    pub version: String,
    pub auth_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FireScenario {
    pub id: String,
    pub label: String,
    /// Monthly expense today in integer paise (e.g. 5_000_000 = ₹50,000.00).
    pub monthly_expense_paise: i64,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FireProfile {
    pub birth_date: String,
    pub target_retirement_age: u8,
    /// Safe withdrawal rate in basis points (e.g. 350 = 3.50%).
    pub swr_bps: u16,
    /// Expected real return rate in basis points (e.g. 600 = 6.00%).
    pub real_return_bps: u16,
    /// Monthly SIP / contribution in integer paise.
    pub monthly_contribution_paise: i64,
    pub next_review_date: String,
    pub scenarios: Vec<FireScenario>,
}

impl Default for FireProfile {
    fn default() -> Self {
        Self {
            birth_date: "1995-01-01".to_string(),
            target_retirement_age: 50,
            swr_bps: 350,
            real_return_bps: 600,
            monthly_contribution_paise: 5_000_000, // ₹50,000.00
            next_review_date: "2027-03-31".to_string(),
            scenarios: vec![FireScenario {
                id: "scen_1".to_string(),
                label: "Primary Expense Target".to_string(),
                monthly_expense_paise: 5_000_000,
                active: true,
            }],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BucketValuation {
    pub bucket_id: String,
    pub name: String,
    pub current_value_paise: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoSummary {
    pub is_demo: bool,
    pub currency: String,
    pub verdict: String,
    pub total_value_paise: i64,
    pub tax_free_ltcg_remaining_paise: i64,
    pub valuations: Vec<BucketValuation>,
}

impl DemoSummary {
    pub fn sample() -> Self {
        Self {
            is_demo: true,
            currency: "INR".to_string(),
            verdict: "Mostly balanced — next SIP can top up Mid Cap.".to_string(),
            total_value_paise: 125_000_000,            // ₹12,50,000.00
            tax_free_ltcg_remaining_paise: 12_500_000, // ₹1,25,000.00
            valuations: vec![
                BucketValuation {
                    bucket_id: "large_cap".to_string(),
                    name: "Large Cap".to_string(),
                    current_value_paise: 60_000_000, // 48%
                },
                BucketValuation {
                    bucket_id: "mid_cap".to_string(),
                    name: "Mid Cap".to_string(),
                    current_value_paise: 26_250_000, // 21%
                },
                BucketValuation {
                    bucket_id: "small_cap".to_string(),
                    name: "Small Cap".to_string(),
                    current_value_paise: 20_000_000, // 16%
                },
                BucketValuation {
                    bucket_id: "debt_arbitrage".to_string(),
                    name: "Debt / Arbitrage".to_string(),
                    current_value_paise: 18_750_000, // 15%
                },
            ],
        }
    }
}

/// Summary returned when rolling back a CSV/CAS import batch.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UndoImportResult {
    pub batch_id: String,
    pub deleted_transactions: usize,
}
