package com.portfolioos.core.common;

/**
 * System-wide operational parameters (non-tax law constants).
 */
public final class PortfolioConstants {

    public static final int ACTIVE_SIP_THRESHOLD_MONTHS = 3;

    public static final double DRAWDOWN_TIER_HIGH_VOLATILITY_PCT = 25.0;

    public static final int REBALANCE_COOLDOWN_DAYS = 30;
    public static final int GOLD_FLOOR_IDLE_MONTHS = 6;
    public static final double GOLD_FLOOR_UNDERWEIGHT_PTS = 2.0;
    public static final int GOLD_PRICE_MA_WINDOW_DAYS = 200;
    public static final double GOLD_PRICE_EXTENSION_CEILING_PCT = 20.0;

    public static final double GOLD_BUY_MULTIPLIER_CHEAP = 1.30;
    public static final double GOLD_BUY_MULTIPLIER_EXTENDED = 0.70;
    public static final double GOLD_SELL_MULTIPLIER_CHEAP = 0.60;
    public static final double GOLD_SELL_MULTIPLIER_EXTENDED = 1.40;

    public static final double DEFAULT_CORE_DRIFT_THRESHOLD_PCT = 5.0;
    public static final double DEFAULT_GOLD_DRIFT_THRESHOLD_PCT = 5.0;
    public static final double CORE_INTERNAL_RATIO_BAND = 0.06;

    public static double calculateDrawdownPct(java.math.BigDecimal currentVal, java.math.BigDecimal rollingHigh) {
        if (rollingHigh == null || rollingHigh.compareTo(java.math.BigDecimal.ZERO) <= 0 || currentVal == null || currentVal.compareTo(java.math.BigDecimal.ZERO) <= 0) {
            return 0.0;
        }
        if (currentVal.compareTo(rollingHigh) >= 0) {
            return 0.0;
        }
        return rollingHigh.subtract(currentVal)
            .multiply(new java.math.BigDecimal("100"))
            .divide(rollingHigh, 2, java.math.RoundingMode.HALF_UP)
            .doubleValue();
    }

    public static double requireValidDrawdownPct(java.math.BigDecimal currentVal, java.math.BigDecimal rollingHigh, String benchmarkContext) {
        if (rollingHigh == null || rollingHigh.compareTo(java.math.BigDecimal.ZERO) <= 0) {
            throw new IllegalStateException("CRITICAL BENCHMARK FAILURE: Missing or invalid 52-week peak for " + benchmarkContext);
        }
        if (currentVal == null || currentVal.compareTo(java.math.BigDecimal.ZERO) <= 0) {
            throw new IllegalStateException("CRITICAL BENCHMARK FAILURE: Missing or invalid live level for " + benchmarkContext);
        }
        return calculateDrawdownPct(currentVal, rollingHigh);
    }

    public static boolean isUrgentRebalance(double drawdownPct) {
        // Urgency threshold is sourced from bucket_targets.yaml (v3.0.0: 30.00%, Rung 3 only).
        var config = com.portfolioos.core.rules.BucketConfigLoader.loadV24Config();
        double urgentThreshold = (config != null && config.globalInvariants() != null
            && config.globalInvariants().urgentDrawdownThresholdPct() != null)
            ? config.globalInvariants().urgentDrawdownThresholdPct().doubleValue()
            : 30.0;
        return drawdownPct >= urgentThreshold;
    }

    public static String deriveTriggerType(double drawdownPct) {
        var config = com.portfolioos.core.rules.BucketConfigLoader.loadV24Config();
        double minRungPct = (config != null && config.drawdownRungs() != null && !config.drawdownRungs().isEmpty())
            ? config.drawdownRungs().get(0).drawdownPct().doubleValue()
            : 10.0;
        return drawdownPct >= minRungPct ? "DRAWDOWN" : "SCHEDULED";
    }

    private PortfolioConstants() {}
}
