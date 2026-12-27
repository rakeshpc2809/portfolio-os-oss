package com.portfolioos.core.matcher;

import com.portfolioos.core.model.AssetCategory;
import com.portfolioos.core.model.TaxTerm;
import com.portfolioos.core.rules.TaxRulesConfig;
import com.portfolioos.core.rules.TaxRulesLoader;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Pattern;

public class TaxClassifier {

    private static final Map<String, AssetCategory> isinCategoryRegistry = new ConcurrentHashMap<>();

    static {
        // Pre-registered ISINs and Ticker Symbols
        isinCategoryRegistry.put("MAHKTECH", AssetCategory.INTERNATIONAL);
        isinCategoryRegistry.put("MON100", AssetCategory.INTERNATIONAL);
        isinCategoryRegistry.put("MASPTOP50", AssetCategory.INTERNATIONAL);
        isinCategoryRegistry.put("INF109KA1VY6", AssetCategory.INTERNATIONAL);
        isinCategoryRegistry.put("INF247L01793", AssetCategory.INTERNATIONAL);
        isinCategoryRegistry.put("GOLDBEES", AssetCategory.GOLD_SILVER);
        isinCategoryRegistry.put("SILVERBEES", AssetCategory.GOLD_SILVER);
    }

    private static final Pattern sgbPattern = Pattern.compile("(?:SGB|SOVEREIGN GOLD)", Pattern.CASE_INSENSITIVE);
    private static final Pattern debtPattern = Pattern.compile("(?:GILT|BOND|DEBT|LIQUID|OVERNIGHT|TREASURY)", Pattern.CASE_INSENSITIVE);
    private static final Pattern goldSilverPattern = Pattern.compile("(?:GOLD|SILVER)", Pattern.CASE_INSENSITIVE);
    private static final Pattern intlPattern = Pattern.compile("(?:NASDAQ|S&P|INTERNATIONAL|GLOBAL|US EQUITIES|MAHKTECH|HANG SENG|MON100|MASPTOP50|ASIA|EMERGING|CHINA)", Pattern.CASE_INSENSITIVE);
    private static final Pattern listedPattern = Pattern.compile("(?:ETF|BEES|MON100|MASPTOP50|MAHKTECH|NIFTY|SENSEX)", Pattern.CASE_INSENSITIVE);
    private static final Pattern fofPattern = Pattern.compile("(?:\\bFOF\\b|FUND OF FUNDS?|\\bFOFS\\b)", Pattern.CASE_INSENSITIVE);

    public static void registerAssetCategory(String isinOrAssetId, AssetCategory category) {
        isinCategoryRegistry.put(isinOrAssetId.toUpperCase(), category);
    }

    public static void registerAssetCategories(Map<String, AssetCategory> mappings) {
        mappings.forEach((key, cat) -> isinCategoryRegistry.put(key.toUpperCase(), cat));
    }

    public static AssetCategory detectCategory(String assetId, String assetName) {
        String idUpper = assetId.toUpperCase();
        String nameUpper = assetName.toUpperCase();

        // 1. Primary lookup: Explicit registry
        if (isinCategoryRegistry.containsKey(idUpper)) return isinCategoryRegistry.get(idUpper);
        if (isinCategoryRegistry.containsKey(nameUpper)) return isinCategoryRegistry.get(nameUpper);

        // 2. Secondary fallback: Regex heuristics
        if (sgbPattern.matcher(nameUpper).find()) return AssetCategory.SGB;
        if (debtPattern.matcher(nameUpper).find()) return AssetCategory.DEBT_SPECIFIED_50AA;
        if (goldSilverPattern.matcher(nameUpper).find()) return AssetCategory.GOLD_SILVER;
        if (intlPattern.matcher(nameUpper).find()) return AssetCategory.INTERNATIONAL;

        return AssetCategory.EQUITY;
    }

    public static boolean isListed(String assetId, String assetName) {
        String combined = ((assetId != null ? assetId : "") + " " + (assetName != null ? assetName : "")).toUpperCase();
        // Unlisted Fund-of-Funds (e.g., Gold/Silver 65:35 FoF) must never be treated as listed ETFs even if name contains ETF/NIFTY.
        if (fofPattern.matcher(combined).find()) {
            return false;
        }
        return listedPattern.matcher(combined).find();
    }

    public static TaxTerm classifyTaxTerm(AssetCategory category, long holdingDays, String fiscalYear, boolean isListed) {
        return classifyTaxTerm(category, holdingDays, fiscalYear, isListed, null, null);
    }

    public static TaxTerm classifyTaxTerm(AssetCategory category, long holdingDays, String fiscalYear, boolean isListed, java.time.LocalDate acquisitionDate, java.time.LocalDate disposalDate) {
        TaxRulesConfig rules = TaxRulesLoader.loadRules(fiscalYear);
        return switch (category) {
            case DEBT_SPECIFIED_50AA -> {
                java.time.LocalDate apr2023Cutoff = java.time.LocalDate.of(2023, 4, 1);
                java.time.LocalDate jul2024Cutoff = java.time.LocalDate.of(2024, 7, 23);

                if (acquisitionDate != null && acquisitionDate.isBefore(apr2023Cutoff)) {
                    if (disposalDate != null) {
                        if (!disposalDate.isBefore(jul2024Cutoff)) {
                            yield disposalDate.isAfter(acquisitionDate.plusMonths(24)) ? TaxTerm.LONG_TERM : TaxTerm.SHORT_TERM;
                        } else {
                            yield disposalDate.isAfter(acquisitionDate.plusMonths(36)) ? TaxTerm.LONG_TERM : TaxTerm.SHORT_TERM;
                        }
                    } else {
                        yield holdingDays >= 730 ? TaxTerm.LONG_TERM : TaxTerm.SHORT_TERM;
                    }
                } else {
                    yield TaxTerm.SHORT_TERM;
                }
            }
            case EQUITY -> {
                if (acquisitionDate != null && disposalDate != null) {
                    yield disposalDate.isAfter(acquisitionDate.plusMonths(12)) ? TaxTerm.LONG_TERM : TaxTerm.SHORT_TERM;
                }
                if (holdingDays >= rules.equityLtcgThresholdDays()) {
                    yield TaxTerm.LONG_TERM;
                } else {
                    yield TaxTerm.SHORT_TERM;
                }
            }
            case GOLD_SILVER, INTERNATIONAL -> {
                int months = isListed ? 12 : 24;
                if (acquisitionDate != null && disposalDate != null) {
                    yield disposalDate.isAfter(acquisitionDate.plusMonths(months)) ? TaxTerm.LONG_TERM : TaxTerm.SHORT_TERM;
                }
                long threshold = isListed ? rules.equityLtcgThresholdDays() : rules.goldInternationalThresholdDays();
                if (holdingDays >= threshold) {
                    yield TaxTerm.LONG_TERM;
                } else {
                    yield TaxTerm.SHORT_TERM;
                }
            }
            case SGB -> {
                if (acquisitionDate != null && disposalDate != null) {
                    yield disposalDate.isAfter(acquisitionDate.plusMonths(24)) ? TaxTerm.LONG_TERM : TaxTerm.SHORT_TERM;
                }
                if (holdingDays >= rules.goldInternationalThresholdDays()) {
                    yield TaxTerm.LONG_TERM;
                } else {
                    yield TaxTerm.SHORT_TERM;
                }
            }
        };
    }

    public static java.math.BigDecimal resolveTaxRate(AssetCategory category, TaxTerm taxTerm, TaxRulesConfig rules) {
        if (rules == null) return java.math.BigDecimal.ZERO;
        boolean isLtcg = taxTerm == TaxTerm.LONG_TERM;
        return switch (category) {
            case EQUITY -> isLtcg ? rules.equityLtcgRate() : rules.equityStcgRate();
            case DEBT_SPECIFIED_50AA -> isLtcg ? rules.debtLegacyLtcgRate() : rules.slabRate();
            case GOLD_SILVER, INTERNATIONAL, SGB -> isLtcg ? rules.goldInternationalLtcgRate() : rules.slabRate();
        };
    }

    public static java.math.BigDecimal computeEstimatedTaxDrag(AssetCategory category, TaxTerm taxTerm, java.math.BigDecimal unrealizedGain, TaxRulesConfig rules) {
        if (unrealizedGain == null || unrealizedGain.compareTo(java.math.BigDecimal.ZERO) <= 0) {
            return java.math.BigDecimal.ZERO;
        }
        java.math.BigDecimal baseRate = resolveTaxRate(category, taxTerm, rules);
        java.math.BigDecimal effectiveRate = baseRate.multiply(new java.math.BigDecimal("1.04"));
        return unrealizedGain.multiply(effectiveRate).setScale(2, java.math.RoundingMode.HALF_UP);
    }

    public static String detectTaxClassification(AssetCategory category) {
        return switch (category) {
            case DEBT_SPECIFIED_50AA -> "SEC_50AA_DEBT";
            case EQUITY -> "SEC_112A_EQUITY";
            default -> category.name();
        };
    }

    /**
     * Routes statutory section references by fiscal/tax year:
     * FY 2025-26 and earlier -> Income-tax Act, 1961 (111A, 112A, 112, 50AA)
     * TY 2026-27+           -> Income-tax Act, 2025 (196, 198, 197, 76)
     */
    public static String detectTaxClassification(AssetCategory category, String fiscalYear, TaxTerm taxTerm) {
        boolean isIta2025 = isIta2025Year(fiscalYear);
        boolean isLtcg = taxTerm == TaxTerm.LONG_TERM;
        return switch (category) {
            case EQUITY -> isIta2025
                ? (isLtcg ? "SEC_198_EQUITY_LTCG" : "SEC_196_EQUITY_STCG")
                : (isLtcg ? "SEC_112A_EQUITY_LTCG" : "SEC_111A_EQUITY_STCG");
            case DEBT_SPECIFIED_50AA -> isIta2025 ? "SEC_76_DEBT" : "SEC_50AA_DEBT";
            case GOLD_SILVER, INTERNATIONAL, SGB -> isIta2025
                ? (isLtcg ? "SEC_197_NON_EQUITY_LTCG" : "SLAB_RATE_STCG")
                : (isLtcg ? "SEC_112_NON_EQUITY_LTCG" : "SLAB_RATE_STCG");
        };
    }

    public static boolean isIta2025Year(String fiscalYear) {
        if (fiscalYear == null || fiscalYear.isBlank()) return true;
        try {
            int startYear = Integer.parseInt(fiscalYear.substring(0, 4));
            return startYear >= 2026;
        } catch (Exception e) {
            return true;
        }
    }

    /**
     * Section 87A (ITA 1961) / Section 156 (ITA 2025) rebate must never be deducted
     * from special-rate equity STCG (111A/196) or LTCG (112A/198).
     */
    public static boolean isRebate87aOr156Excluded(AssetCategory category, TaxTerm taxTerm) {
        return category == AssetCategory.EQUITY && (taxTerm == TaxTerm.SHORT_TERM || taxTerm == TaxTerm.LONG_TERM);
    }
}
