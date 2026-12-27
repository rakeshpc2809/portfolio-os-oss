use serde::{Deserialize, Serialize};

/// Auto-suggested bucket classification derived from a mutual fund's scheme name.
/// Users always have the final say in the setup triage screen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BucketSuggestion {
    pub suggested_bucket_id: String,
    pub suggested_label: String,
    pub reason: String,
    pub confidence: String,
}

pub fn suggest_bucket(scheme_name: &str) -> BucketSuggestion {
    let lower = scheme_name.to_lowercase();

    if lower.contains("elss") || lower.contains("tax saver") {
        return BucketSuggestion {
            suggested_bucket_id: "excluded_elss".to_string(),
            suggested_label: "ELSS (Lock-in / Review)".to_string(),
            reason: "ELSS funds carry a 3-year statutory lock-in.".to_string(),
            confidence: "high".to_string(),
        };
    }

    if lower.contains("arbitrage")
        || lower.contains("liquid")
        || lower.contains("overnight")
        || lower.contains("money market")
        || lower.contains("ultra short")
        || lower.contains("debt")
        || lower.contains("gilt")
        || lower.contains("corporate bond")
        || lower.contains("short duration")
    {
        return BucketSuggestion {
            suggested_bucket_id: "debt_arbitrage".to_string(),
            suggested_label: "Debt / Arbitrage".to_string(),
            reason: "Matched defensive/liquid debt fund keywords.".to_string(),
            confidence: "high".to_string(),
        };
    }

    if lower.contains("small cap") || lower.contains("smallcap") {
        return BucketSuggestion {
            suggested_bucket_id: "small_cap".to_string(),
            suggested_label: "Small Cap".to_string(),
            reason: "Matched small-cap fund name.".to_string(),
            confidence: "high".to_string(),
        };
    }

    if lower.contains("mid cap") || lower.contains("midcap") || lower.contains("mid-cap") {
        return BucketSuggestion {
            suggested_bucket_id: "mid_cap".to_string(),
            suggested_label: "Mid Cap".to_string(),
            reason: "Matched mid-cap fund name.".to_string(),
            confidence: "high".to_string(),
        };
    }

    if lower.contains("nifty 50")
        || lower.contains("nifty50")
        || lower.contains("sensex")
        || lower.contains("large cap")
        || lower.contains("largecap")
        || lower.contains("largemidcap")
        || lower.contains("flexi cap")
        || lower.contains("flexicap")
        || lower.contains("index")
        || lower.contains("bluechip")
    {
        return BucketSuggestion {
            suggested_bucket_id: "large_cap".to_string(),
            suggested_label: "Large Cap".to_string(),
            reason: "Matched core large-cap / index / flexi-cap keywords.".to_string(),
            confidence: "high".to_string(),
        };
    }

    if lower.contains("regular") {
        return BucketSuggestion {
            suggested_bucket_id: "legacy_phase_out".to_string(),
            suggested_label: "Legacy / Phase Out".to_string(),
            reason: "Regular-plan fund detected — review for gradual switch to Direct.".to_string(),
            confidence: "medium".to_string(),
        };
    }

    BucketSuggestion {
        suggested_bucket_id: "unassigned".to_string(),
        suggested_label: "Needs Assignment".to_string(),
        reason: "Could not confidently classify from scheme name.".to_string(),
        confidence: "low".to_string(),
    }
}
