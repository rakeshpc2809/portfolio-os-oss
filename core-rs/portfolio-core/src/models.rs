use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthInfo {
    pub status: String,
    pub engine: String,
    pub version: String,
    pub auth_enabled: bool,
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
