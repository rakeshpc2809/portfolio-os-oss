#!/usr/bin/env python3
"""Portfolio OS Quant Diagnostics & Circular Block-Bootstrap FIRE Engine.

Provides diagnostic overlays (never automated overrides to 5/25 rebalance bands):
- skfolio HRP, NCO, and 95% CVaR (GerberCovariance) shadow weights
- 36-month rolling Sharpe, Sortino (vs 6.5% Rf), Beta, Alpha, and annualized TESD
- Rolling Z-score anomaly detection (NAV jumps, tracking error, TER hikes)
- Circular Block-Bootstrap Monte Carlo FIRE modeling (3.0%-3.5% India SWR)
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from typing import Any

import numpy as np
import pandas as pd


def compute_skfolio_diagnostics(returns_df: pd.DataFrame) -> dict[str, Any]:
    """Compute HRP, NCO, and 95% Gerber-CVaR Risk Budgeting shadow weights."""
    from skfolio import RiskMeasure
    from skfolio.moments import DenoiseCovariance, GerberCovariance
    from skfolio.optimization import (
        HierarchicalRiskParity,
        NestedClustersOptimization,
        RiskBudgeting,
    )
    from skfolio.prior import EmpiricalPrior

    if returns_df.empty or returns_df.shape[1] < 2:
        raise ValueError("returns_df must have at least 2 assets and non-empty rows.")

    hrp = HierarchicalRiskParity(
        risk_measure=RiskMeasure.VARIANCE,
    )
    hrp.fit(returns_df)

    nco = NestedClustersOptimization(
        inner_estimator=RiskBudgeting(
            risk_measure=RiskMeasure.VARIANCE,
            prior_estimator=EmpiricalPrior(covariance_estimator=DenoiseCovariance()),
        ),
        outer_estimator=RiskBudgeting(
            risk_measure=RiskMeasure.VARIANCE,
        ),
    )
    nco.fit(returns_df)

    gerber_cvar = RiskBudgeting(
        risk_measure=RiskMeasure.CVAR,
        cvar_beta=0.95,
        prior_estimator=EmpiricalPrior(covariance_estimator=GerberCovariance()),
        solver="SCS",
    )
    gerber_cvar.fit(returns_df)

    assets = list(returns_df.columns)
    return {
        "assets": assets,
        "hrp_weights": {a: round(float(w), 6) for a, w in zip(assets, hrp.weights_)},
        "nco_weights": {a: round(float(w), 6) for a, w in zip(assets, nco.weights_)},
        "gerber_cvar95_weights": {
            a: round(float(w), 6) for a, w in zip(assets, gerber_cvar.weights_)
        },
        "portfolio_cvar95_daily": round(float(gerber_cvar.predict(returns_df).cvar), 6),
    }


def compute_rolling_attribution(
    fund_returns: pd.Series,
    benchmark_returns: pd.Series,
    rf_annual: float = 0.065,
    window: int = 36,
    periods_per_year: int = 12,
) -> dict[str, float]:
    """Compute annualized TESD, Sharpe, Sortino (below 6.5% Rf), Beta, and Alpha."""
    aligned = pd.concat([fund_returns, benchmark_returns], axis=1).dropna()
    if len(aligned) < 2:
        raise ValueError("Need at least 2 aligned return observations.")

    tail = aligned.iloc[-window:] if len(aligned) >= window else aligned
    r_f = tail.iloc[:, 0].to_numpy(dtype=float)
    r_b = tail.iloc[:, 1].to_numpy(dtype=float)
    rf_period = (1.0 + rf_annual) ** (1.0 / periods_per_year) - 1.0

    active = r_f - r_b
    tesd = float(np.std(active, ddof=1) * math.sqrt(periods_per_year))

    excess_f = r_f - rf_period
    excess_b = r_b - rf_period

    mean_excess_ann = float(np.mean(excess_f) * periods_per_year)
    vol_ann = float(np.std(r_f, ddof=1) * math.sqrt(periods_per_year))
    sharpe = mean_excess_ann / vol_ann if vol_ann > 0 else 0.0

    downside = np.minimum(0.0, excess_f)
    downside_dev = float(np.sqrt(np.mean(downside**2)) * math.sqrt(periods_per_year))
    sortino = mean_excess_ann / downside_dev if downside_dev > 0 else 0.0

    var_b = float(np.var(excess_b, ddof=1))
    beta = float(np.cov(excess_f, excess_b, ddof=1)[0, 1] / var_b) if var_b > 0 else 0.0
    alpha_ann = float(
        (np.mean(excess_f) - beta * np.mean(excess_b)) * periods_per_year
    )

    return {
        "tesd_annual": round(tesd, 6),
        "sharpe_36m": round(sharpe, 4),
        "sortino_36m": round(sortino, 4),
        "beta_36m": round(beta, 4),
        "alpha_36m_annual": round(alpha_ann, 6),
    }


def detect_zscore_anomalies(
    values: list[float] | np.ndarray,
    window: int = 30,
    threshold: float = 3.0,
) -> list[dict[str, float | int]]:
    """Flag observations whose trailing rolling Z-score exceeds threshold."""
    arr = np.asarray(values, dtype=float)
    anomalies: list[dict[str, float | int]] = []
    if len(arr) <= window:
        return anomalies

    for idx in range(window, len(arr)):
        hist = arr[idx - window : idx]
        mu = float(np.mean(hist))
        sigma = float(np.std(hist, ddof=1))
        if sigma <= 1e-12:
            continue
        z = (float(arr[idx]) - mu) / sigma
        if abs(z) >= threshold:
            anomalies.append({"index": idx, "value": float(arr[idx]), "z_score": round(z, 4)})
    return anomalies


def run_circular_block_bootstrap_fire(
    initial_corpus: float,
    annual_withdrawal: float,
    monthly_portfolio_returns: list[float] | np.ndarray,
    monthly_cpi: list[float] | np.ndarray,
    years: int = 30,
    block_months: int = 12,
    n_sims: int = 2000,
    seed: int = 42,
    apply_gk_guardrails: bool = False,
) -> dict[str, Any]:
    """Run Circular Block-Bootstrap FIRE simulation over coupled return + CPI blocks."""
    rets = np.asarray(monthly_portfolio_returns, dtype=float)
    cpis = np.asarray(monthly_cpi, dtype=float)
    if len(rets) != len(cpis) or len(rets) < block_months:
        raise ValueError("Return and CPI series must have equal length >= block_months.")

    n_hist = len(rets)
    horizon_months = years * 12
    rng = np.random.default_rng(seed)

    initial_wr = annual_withdrawal / initial_corpus if initial_corpus > 0 else 0.0
    terminal_real_corpora = np.zeros(n_sims, dtype=float)
    survived = 0

    cut_counts: list[int] = []
    worst_single_cuts: list[float] = []
    peak_to_trough_declines: list[float] = []

    for sim in range(n_sims):
        # Sample contiguous blocks with circular wrap-around
        n_blocks = math.ceil(horizon_months / block_months)
        starts = rng.integers(0, n_hist, size=n_blocks)
        idx = np.concatenate([(s + np.arange(block_months)) % n_hist for s in starts])[
            :horizon_months
        ]
        sim_rets = rets[idx]
        sim_cpis = cpis[idx]

        corpus = initial_corpus
        real_spending_annual = annual_withdrawal
        cum_cpi = 1.0
        max_real_spend = real_spending_annual
        min_real_spend_after_peak = real_spending_annual
        sim_cuts = 0
        sim_worst_cut = 0.0
        prior_year_return = 0.0

        for m in range(horizon_months):
            if m % 12 == 0 and m > 0:
                if apply_gk_guardrails and corpus > 0:
                    # Capital preservation & prosperity rules (disabled in final 15 years for preservation)
                    remaining_years = years - (m // 12)
                    current_wr = (real_spending_annual * cum_cpi) / corpus
                    if prior_year_return < 0:
                        # Inflation freeze in real terms
                        real_spending_annual /= (1.0 + float(np.prod(1.0 + sim_cpis[m - 12 : m]) - 1.0))
                    if remaining_years > 15 and initial_wr > 0 and current_wr > 1.2 * initial_wr:
                        real_spending_annual *= 0.90
                        sim_cuts += 1
                        sim_worst_cut = max(sim_worst_cut, 0.10)
                    elif initial_wr > 0 and current_wr < 0.8 * initial_wr:
                        real_spending_annual *= 1.10

                max_real_spend = max(max_real_spend, real_spending_annual)
                min_real_spend_after_peak = min(min_real_spend_after_peak, real_spending_annual)

            cum_cpi *= 1.0 + float(sim_cpis[m])
            monthly_spend_nominal = (real_spending_annual * cum_cpi) / 12.0
            corpus = max(0.0, corpus - monthly_spend_nominal) * (1.0 + float(sim_rets[m]))

            if m % 12 == 11:
                prior_year_return = float(np.prod(1.0 + sim_rets[m - 11 : m + 1]) - 1.0)

            if corpus <= 0.0:
                corpus = 0.0
                break

        if corpus > 0.0:
            survived += 1
        terminal_real_corpora[sim] = corpus / cum_cpi if cum_cpi > 0 else 0.0
        cut_counts.append(sim_cuts)
        worst_single_cuts.append(sim_worst_cut)
        p2t = (max_real_spend - min_real_spend_after_peak) / max_real_spend if max_real_spend > 0 else 0.0
        peak_to_trough_declines.append(p2t)

    return {
        "initial_swr_pct": round(initial_wr * 100.0, 2),
        "n_sims": n_sims,
        "years": years,
        "survival_probability": round(survived / n_sims, 4),
        "median_terminal_real_corpus": round(float(np.median(terminal_real_corpora)), 2),
        "p10_terminal_real_corpus": round(float(np.percentile(terminal_real_corpora, 10)), 2),
        "gk_guardrails_enabled": apply_gk_guardrails,
        "cut_frequency_avg": round(float(np.mean(cut_counts)), 4),
        "worst_single_step_cut": round(float(np.max(worst_single_cuts)), 4),
        "peak_to_trough_real_spending_decline_p95": round(
            float(np.percentile(peak_to_trough_declines, 95)), 4
        ),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Portfolio OS Quant Diagnostics CLI")
    parser.add_argument("--mode", choices=["fire", "zscore"], required=True)
    parser.add_argument("--input", required=True, help="Path to JSON input payload")
    args = parser.parse_args()

    with open(args.input, "r", encoding="utf-8") as f:
        payload = json.load(f)

    if args.mode == "fire":
        out = run_circular_block_bootstrap_fire(**payload)
    else:
        out = {"anomalies": detect_zscore_anomalies(**payload)}

    json.dump(out, sys.stdout)
    sys.stdout.flush()


if __name__ == "__main__":
    main()
