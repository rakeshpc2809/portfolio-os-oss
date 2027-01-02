use serde::{Deserialize, Serialize};

/// Total basis points in 100.00%.
pub const BPS_TOTAL: u16 = 10_000;

/// Supported tax regimes. `None` disables tax-specific UI/logic for global users.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TaxJurisdiction {
    #[default]
    In,
    None,
}

/// Decoupled tax classification enum (separate from AMC exit-load days).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TaxCategory {
    #[default]
    EquityDomestic,
    HybridMid,
    Debt50Aa,
    GoldSilverFof,
    OverseasFof,
    Custom,
    Unmapped,
}

/// Controls whether a bucket participates in target allocation drift math.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BucketRole {
    /// Included in active corpus and target weights (must sum to 10,000 bps).
    #[default]
    Active,
    /// Held for gradual exit; excluded from target allocation denominator.
    LegacyPhaseOut,
    /// Emergency funds, ELSS lock-ins, or unmapped items excluded from drift.
    Excluded,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DriftMode {
    #[default]
    AbsoluteBand,
    RelativeBand,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SchemeRule {
    pub isin: String,
    pub name: String,
    /// Intra-bucket target weight in basis points (0..=10_000).
    pub weight_bps: u16,
    /// Optional intra-bucket lower tolerance band in basis points (0..=10_000).
    #[serde(default)]
    pub band_lower_bps: u16,
    /// Optional intra-bucket upper tolerance band in basis points (0..=10_000).
    #[serde(default)]
    pub band_upper_bps: u16,
    pub tax_category: TaxCategory,
    /// Exit load window in days (decoupled from LTCG holding period).
    pub exit_load_days: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BucketConfig {
    pub id: String,
    pub name: String,
    /// Optional hex color token (e.g. "#7DCFFF").
    pub color: String,
    pub role: BucketRole,
    /// Target portfolio weight in basis points (Active buckets must sum to 10,000).
    pub target_bps: u16,
    /// Lower tolerance band in basis points (e.g. 500 = 5.00%).
    pub band_lower_bps: u16,
    /// Upper tolerance band in basis points (e.g. 500 = 5.00%).
    pub band_upper_bps: u16,
    pub is_liquid_sink: bool,
    pub schemes: Vec<SchemeRule>,
}

fn default_liquid_hard_cap_bps() -> u16 {
    1_500 // 15.00% terminal ceiling for liquid/arbitrage sink
}

fn default_taxable_trim_fraction_bps() -> u16 {
    5_000 // 100% trim while ₹0 tax; 50% of remaining excess once taxable
}

fn default_marginal_slab_bps() -> u16 {
    3_000 // 30.00% default Indian marginal income tax slab
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RebalanceTriggers {
    pub mode: DriftMode,
    /// Relative tolerance band in bps (used when mode is RelativeBand or Both; e.g. 2500 = 25%).
    pub relative_band_bps: u16,
    /// Minimum days between suggested full sell-side rebalances.
    pub cooldown_days: u16,
    /// Dust filter in integer paise (e.g. 100_000 = ₹1,000.00).
    pub min_trade_paise: i64,
    /// Prevents harvesting red lots when there are no taxable gains to offset.
    pub harmful_loss_harvest_guard: bool,
    /// Tax-aware harvest months (1..=12), e.g. [3] for March.
    pub scheduled_harvest_months: Vec<u8>,
    /// Hard ceiling for the liquid/arbitrage sink bucket (default 15.00% = 1500 bps).
    #[serde(default = "default_liquid_hard_cap_bps")]
    pub liquid_hard_cap_bps: u16,
    /// Fraction of remaining excess to trim once taxable (default 50.00% = 5000 bps).
    #[serde(default = "default_taxable_trim_fraction_bps")]
    pub taxable_trim_fraction_bps: u16,
    /// User's marginal income tax slab rate in basis points (default 3000 = 30%).
    #[serde(default = "default_marginal_slab_bps")]
    pub marginal_slab_bps: u16,
}

impl Default for RebalanceTriggers {
    fn default() -> Self {
        Self {
            mode: DriftMode::AbsoluteBand,
            relative_band_bps: 2_500,
            cooldown_days: 30,
            min_trade_paise: 100_000, // ₹1,000.00
            harmful_loss_harvest_guard: true,
            scheduled_harvest_months: vec![3],
            liquid_hard_cap_bps: default_liquid_hard_cap_bps(),
            taxable_trim_fraction_bps: default_taxable_trim_fraction_bps(),
            marginal_slab_bps: default_marginal_slab_bps(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PolicyConfig {
    pub preset_id: Option<String>,
    pub base_currency: String,
    pub tax_jurisdiction: TaxJurisdiction,
    pub buckets: Vec<BucketConfig>,
    pub triggers: RebalanceTriggers,
}

impl PolicyConfig {
    pub fn preset_balanced() -> Self {
        Self {
            preset_id: Some("balanced".to_string()),
            base_currency: "INR".to_string(),
            tax_jurisdiction: TaxJurisdiction::In,
            buckets: vec![
                BucketConfig {
                    id: "large_cap".to_string(),
                    name: "Large Cap".to_string(),
                    color: "#7DCFFF".to_string(),
                    role: BucketRole::Active,
                    target_bps: 4_500,
                    band_lower_bps: 500,
                    band_upper_bps: 500,
                    is_liquid_sink: false,
                    schemes: vec![],
                },
                BucketConfig {
                    id: "mid_cap".to_string(),
                    name: "Mid Cap".to_string(),
                    color: "#9D7CD8".to_string(),
                    role: BucketRole::Active,
                    target_bps: 2_500,
                    band_lower_bps: 500,
                    band_upper_bps: 500,
                    is_liquid_sink: false,
                    schemes: vec![],
                },
                BucketConfig {
                    id: "small_cap".to_string(),
                    name: "Small Cap".to_string(),
                    color: "#E0AF68".to_string(),
                    role: BucketRole::Active,
                    target_bps: 1_500,
                    band_lower_bps: 500,
                    band_upper_bps: 500,
                    is_liquid_sink: false,
                    schemes: vec![],
                },
                BucketConfig {
                    id: "debt_arbitrage".to_string(),
                    name: "Debt / Arbitrage".to_string(),
                    color: "#73DAC6".to_string(),
                    role: BucketRole::Active,
                    target_bps: 1_500,
                    band_lower_bps: 500,
                    band_upper_bps: 500,
                    is_liquid_sink: true,
                    schemes: vec![],
                },
            ],
            triggers: RebalanceTriggers::default(),
        }
    }

    pub fn preset_simple_two_fund() -> Self {
        Self {
            preset_id: Some("two_fund".to_string()),
            base_currency: "INR".to_string(),
            tax_jurisdiction: TaxJurisdiction::In,
            buckets: vec![
                BucketConfig {
                    id: "equity_index".to_string(),
                    name: "Equity Index".to_string(),
                    color: "#7DCFFF".to_string(),
                    role: BucketRole::Active,
                    target_bps: 8_000,
                    band_lower_bps: 500,
                    band_upper_bps: 500,
                    is_liquid_sink: false,
                    schemes: vec![],
                },
                BucketConfig {
                    id: "debt_liquid".to_string(),
                    name: "Debt / Liquid".to_string(),
                    color: "#73DAC6".to_string(),
                    role: BucketRole::Active,
                    target_bps: 2_000,
                    band_lower_bps: 500,
                    band_upper_bps: 500,
                    is_liquid_sink: true,
                    schemes: vec![],
                },
            ],
            triggers: RebalanceTriggers::default(),
        }
    }

    pub fn preset_conservative() -> Self {
        Self {
            preset_id: Some("conservative".to_string()),
            base_currency: "INR".to_string(),
            tax_jurisdiction: TaxJurisdiction::In,
            buckets: vec![
                BucketConfig {
                    id: "large_cap".to_string(),
                    name: "Large Cap".to_string(),
                    color: "#7DCFFF".to_string(),
                    role: BucketRole::Active,
                    target_bps: 4_000,
                    band_lower_bps: 400,
                    band_upper_bps: 400,
                    is_liquid_sink: false,
                    schemes: vec![],
                },
                BucketConfig {
                    id: "mid_cap".to_string(),
                    name: "Mid Cap".to_string(),
                    color: "#9D7CD8".to_string(),
                    role: BucketRole::Active,
                    target_bps: 1_500,
                    band_lower_bps: 400,
                    band_upper_bps: 400,
                    is_liquid_sink: false,
                    schemes: vec![],
                },
                BucketConfig {
                    id: "debt_arbitrage".to_string(),
                    name: "Debt / Arbitrage".to_string(),
                    color: "#73DAC6".to_string(),
                    role: BucketRole::Active,
                    target_bps: 4_500,
                    band_lower_bps: 400,
                    band_upper_bps: 400,
                    is_liquid_sink: true,
                    schemes: vec![],
                },
            ],
            triggers: RebalanceTriggers::default(),
        }
    }

    pub fn all_presets() -> Vec<Self> {
        vec![
            Self::preset_balanced(),
            Self::preset_simple_two_fund(),
            Self::preset_conservative(),
        ]
    }

    /// Strict validation using exact integer basis points (zero float rounding bugs).
    pub fn validate(&self) -> Result<(), String> {
        let active: Vec<&BucketConfig> = self
            .buckets
            .iter()
            .filter(|b| b.role == BucketRole::Active)
            .collect();

        if active.is_empty() {
            return Err("At least one active bucket is required.".to_string());
        }

        let mut seen_ids = std::collections::HashSet::new();
        let mut seen_isins = std::collections::HashSet::new();
        let mut total_bps: u32 = 0;

        for bucket in &self.buckets {
            if bucket.id.trim().is_empty() || bucket.name.trim().is_empty() {
                return Err("Every bucket must have a non-empty id and name.".to_string());
            }
            if !seen_ids.insert(&bucket.id) {
                return Err(format!("Duplicate bucket id: {}", bucket.id));
            }
            if bucket.role == BucketRole::Active {
                total_bps += u32::from(bucket.target_bps);
                if bucket.band_lower_bps > BPS_TOTAL || bucket.band_upper_bps > BPS_TOTAL {
                    return Err(format!(
                        "Drift bands for '{}' must be between 0 and 10,000 bps.",
                        bucket.name
                    ));
                }
            }
            // Enforce strict 1 scheme -> 1 bucket mapping in v1.0.
            let mut scheme_weight_sum: u32 = 0;
            for scheme in &bucket.schemes {
                if !seen_isins.insert(&scheme.isin) {
                    return Err(format!(
                        "Scheme {} is assigned to more than one bucket.",
                        scheme.isin
                    ));
                }
                if scheme.weight_bps > BPS_TOTAL {
                    return Err(format!(
                        "Weight for scheme {} must be between 0 and 10,000 bps.",
                        scheme.isin
                    ));
                }
                if scheme.band_lower_bps > BPS_TOTAL || scheme.band_upper_bps > BPS_TOTAL {
                    return Err(format!(
                        "Drift bands for scheme {} must be between 0 and 10,000 bps.",
                        scheme.isin
                    ));
                }
                scheme_weight_sum += u32::from(scheme.weight_bps);
            }
            if scheme_weight_sum > u32::from(BPS_TOTAL) {
                return Err(format!(
                    "Fund weights inside bucket '{}' sum to {} bps (cannot exceed 10,000 bps).",
                    bucket.name, scheme_weight_sum
                ));
            }
        }

        if total_bps != u32::from(BPS_TOTAL) {
            return Err(format!(
                "Active bucket targets must sum to 100.00% (10,000 bps), got {} bps.",
                total_bps
            ));
        }

        if self.triggers.min_trade_paise < 0 {
            return Err("Minimum trade amount cannot be negative.".to_string());
        }
        if self.triggers.marginal_slab_bps > 5_000 {
            return Err("Marginal slab rate must be between 0 and 5,000 bps (50%).".to_string());
        }
        if self.triggers.liquid_hard_cap_bps > BPS_TOTAL {
            return Err("Liquid hard cap must be between 0 and 10,000 bps.".to_string());
        }
        if self.triggers.taxable_trim_fraction_bps > BPS_TOTAL {
            return Err("Taxable trim fraction must be between 0 and 10,000 bps.".to_string());
        }

        for m in &self.triggers.scheduled_harvest_months {
            if !(1..=12).contains(m) {
                return Err(format!("Invalid harvest month: {m}. Expected 1..=12."));
            }
        }

        Ok(())
    }
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self::preset_balanced()
    }
}
