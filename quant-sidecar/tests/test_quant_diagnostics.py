import numpy as np
import pandas as pd

from quant_diagnostics import (
    compute_rolling_attribution,
    compute_skfolio_diagnostics,
    detect_zscore_anomalies,
    run_circular_block_bootstrap_fire,
)


def test_skfolio_diagnostics_weights_sum_to_one():
    rng = np.random.default_rng(7)
    dates = pd.date_range("2023-01-01", periods=180, freq="B")
    df = pd.DataFrame(
        {
            "NIFTY_500": rng.normal(0.0005, 0.011, len(dates)),
            "FLEXI_CAP": rng.normal(0.0006, 0.010, len(dates)),
            "GOLD_SILVER_FOF": rng.normal(0.0003, 0.008, len(dates)),
            "LIQUID_BUFFER": rng.normal(0.00025, 0.0005, len(dates)),
        },
        index=dates,
    )
    res = compute_skfolio_diagnostics(df)
    assert abs(sum(res["hrp_weights"].values()) - 1.0) < 1e-4
    assert abs(sum(res["nco_weights"].values()) - 1.0) < 1e-4
    assert abs(sum(res["gerber_cvar95_weights"].values()) - 1.0) < 1e-4
    assert res["portfolio_cvar95_daily"] >= 0.0


def test_rolling_attribution_and_zscore_anomalies():
    rng = np.random.default_rng(11)
    bench = pd.Series(rng.normal(0.01, 0.03, 40))
    fund = bench + pd.Series(rng.normal(0.001, 0.002, 40))
    metrics = compute_rolling_attribution(fund, bench, rf_annual=0.065, window=36)
    assert metrics["tesd_annual"] >= 0.0
    assert 0.5 < metrics["beta_36m"] < 1.5

    series = [100.0 + ((-1) ** i) * 0.1 for i in range(35)]
    series[32] = 125.0  # clear spike
    anomalies = detect_zscore_anomalies(series, window=30, threshold=3.0)
    assert len(anomalies) >= 1
    assert anomalies[0]["index"] == 32


def test_circular_block_bootstrap_fire_3pct_vs_6pct():
    rng = np.random.default_rng(42)
    # 20 years of monthly Indian-like nominal returns (~10.5% ann) and CPI (~6.5% ann)
    rets = rng.normal(0.0085, 0.032, 240)
    cpis = rng.normal(0.0052, 0.002, 240)

    safe = run_circular_block_bootstrap_fire(
        initial_corpus=10_000_000,
        annual_withdrawal=300_000,  # 3.0% SWR
        monthly_portfolio_returns=rets,
        monthly_cpi=cpis,
        n_sims=300,
        apply_gk_guardrails=True,
    )
    risky = run_circular_block_bootstrap_fire(
        initial_corpus=10_000_000,
        annual_withdrawal=650_000,  # 6.5% SWR
        monthly_portfolio_returns=rets,
        monthly_cpi=cpis,
        n_sims=300,
        apply_gk_guardrails=True,
    )
    assert safe["survival_probability"] > risky["survival_probability"]
    assert "cut_frequency_avg" in safe
    assert "worst_single_step_cut" in safe
    assert "peak_to_trough_real_spending_decline_p95" in safe
