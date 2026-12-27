package com.portfolioos.core.sync;

import com.portfolioos.core.matcher.TaxClassifier;
import com.portfolioos.core.model.AssetCategory;
import com.portfolioos.core.model.Lot;
import com.portfolioos.core.model.MatchedLot;
import com.portfolioos.core.model.TaxEvent;
import com.portfolioos.core.model.TaxTerm;
import com.portfolioos.core.persistence.MarketDataRepository;
import com.portfolioos.core.ports.EventStorePort;
import com.portfolioos.core.reporting.ExemptionTracker;
import com.portfolioos.core.rules.BucketConfigLoader;
import com.portfolioos.core.rules.TaxRulesConfig;
import com.portfolioos.core.rules.TaxRulesLoader;
import com.portfolioos.core.service.LedgerCacheService;
import com.portfolioos.core.service.PortfolioValuationService;
import com.portfolioos.core.valuation.BucketEngine;
import com.portfolioos.core.valuation.HarvestAdvisor;
import com.portfolioos.core.valuation.NavResolver;
import com.portfolioos.sync.v1.BucketAllocation;
import com.portfolioos.sync.v1.FundHolding;
import com.portfolioos.sync.v1.PortfolioSnapshot;
import com.portfolioos.sync.v1.PortfolioSummary;
import com.portfolioos.sync.v1.RebalanceAction;
import com.portfolioos.sync.v1.TaxHarvestSummary;
import com.portfolioos.sync.v1.TaxLot;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.stereotype.Service;

import java.math.BigDecimal;
import java.math.RoundingMode;
import java.time.Instant;
import java.time.LocalDate;
import java.time.temporal.ChronoUnit;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

/**
 * Fail-closed assembler that builds an exact-decimal {@link PortfolioSnapshot}
 * from the verified SQLite ledger, FIFO lots, bucket targets, and NAV state.
 */
@Service
public class SnapshotAssembler {

    private static final BigDecimal HUNDRED = new BigDecimal("100");
    private static final BigDecimal MIN_WEIGHT_SUM = new BigDecimal("99.90");
    private static final BigDecimal MAX_WEIGHT_SUM = new BigDecimal("100.10");

    private final LedgerCacheService cacheService;
    private final PortfolioValuationService valuationService;
    private final MarketDataRepository marketDataRepository;
    private final EventStorePort eventStore;

    @Autowired
    public SnapshotAssembler(
        LedgerCacheService cacheService,
        PortfolioValuationService valuationService,
        @Autowired(required = false) MarketDataRepository marketDataRepository,
        @Autowired(required = false) EventStorePort eventStore
    ) {
        this.cacheService = cacheService;
        this.valuationService = valuationService;
        this.marketDataRepository = marketDataRepository;
        this.eventStore = eventStore;
    }

    public PortfolioSnapshot assemble() {
        return assemble(LocalDate.now());
    }

    public PortfolioSnapshot assemble(LocalDate asOfDate) {
        LocalDate today = asOfDate != null ? asOfDate : LocalDate.now();
        String resolvedFy = TaxRulesLoader.detectFiscalYear(today);

        LedgerCacheService.CachedLedgerState state = cacheService != null ? cacheService.getCachedState() : null;
        if (state == null || state.fifoResult() == null) {
            throw new IllegalStateException("Fail-closed: Ledger cache state is unavailable");
        }

        // Fail-closed HMAC chain verification
        boolean hmacOk = state.ledgerHmacVerified()
            && (eventStore == null || eventStore.verifyLedgerIntegrity());
        if (!hmacOk) {
            throw new IllegalStateException("Fail-closed: SQLite HMAC ledger integrity check failed");
        }

        List<Lot> openLots = state.fifoResult().openLots();
        if (openLots == null || openLots.isEmpty()) {
            throw new IllegalStateException("Fail-closed: Portfolio has no open holdings to export");
        }

        for (Lot lot : openLots) {
            if (lot.remainingUnits() == null || lot.remainingUnits().compareTo(BigDecimal.ZERO) < 0) {
                throw new IllegalStateException("Fail-closed: Negative units detected for asset " + lot.assetId());
            }
        }

        List<BucketEngine.BucketTarget> activeTargets = BucketConfigLoader.getActiveBucketTargets(today);
        validateBucketWeights(activeTargets);

        List<TaxEvent> allEvents = state.events() != null ? state.events() : Collections.emptyList();
        List<MatchedLot> matchedLots = state.fifoResult().matchedLots() != null ? state.fifoResult().matchedLots() : Collections.emptyList();
        Map<String, BigDecimal> navMap = state.navMap() != null ? state.navMap() : Collections.emptyMap();
        Map<String, LocalDate> navDateMap = state.navDateMap() != null ? state.navDateMap() : Collections.emptyMap();

        PortfolioValuationService.PortfolioValuationMetrics valMetrics = valuationService.computeValuationMetrics(resolvedFy);
        BigDecimal totalInvested = nz(valMetrics.totalInvested());
        BigDecimal totalCurrentValue = nz(valMetrics.totalCurrentValue());
        BigDecimal totalGain = nz(valMetrics.totalGain());
        BigDecimal xirrPct = BigDecimal.valueOf(valMetrics.overallXirr());

        BigDecimal athCorpus = computeAthCorpus(totalCurrentValue);
        BigDecimal drawdownFromAthPct = athCorpus.compareTo(BigDecimal.ZERO) > 0
            ? totalCurrentValue.subtract(athCorpus)
                .divide(athCorpus, 6, RoundingMode.HALF_UP)
                .multiply(HUNDRED)
            : BigDecimal.ZERO;

        BucketEngine.RebalanceEngineResult rebalanceResult = BucketEngine.evaluateRebalance(
            openLots, matchedLots, navMap, today, null, null, activeTargets, resolvedFy
        );

        Map<BucketEngine.Bucket, BucketEngine.BucketTarget> targetByBucket = new LinkedHashMap<>();
        for (BucketEngine.BucketTarget target : activeTargets) {
            targetByBucket.put(target.bucket(), target);
        }

        boolean anyBucketBreached = false;
        List<BucketAllocation> bucketProtos = new ArrayList<>();
        for (BucketEngine.BucketStatus bs : rebalanceResult.bucketStatuses()) {
            BucketEngine.BucketTarget target = targetByBucket.get(bs.bucket());
            BigDecimal targetPct = nz(bs.targetPct());
            BigDecimal actualPct = nz(bs.currentPct());
            BigDecimal bandLow = target != null ? targetPct.subtract(nz(target.bandLowerPct())).max(BigDecimal.ZERO) : targetPct;
            BigDecimal bandHigh = target != null ? targetPct.add(nz(target.bandUpperPct())) : targetPct;
            BigDecimal targetValue = totalCurrentValue.multiply(targetPct).divide(HUNDRED, 2, RoundingMode.HALF_UP);
            BigDecimal driftInr = nz(bs.currentValue()).subtract(targetValue);
            boolean breached = bs.isDrifted();
            if (breached) {
                anyBucketBreached = true;
            }

            bucketProtos.add(BucketAllocation.newBuilder()
                .setBucketId(bs.bucket().name())
                .setDisplayName(formatBucketDisplayName(bs.bucket()))
                .setTargetPct(fmt2(targetPct))
                .setActualPct(fmt2(actualPct))
                .setBandLowPct(fmt2(bandLow))
                .setBandHighPct(fmt2(bandHigh))
                .setDriftInr(fmt2(driftInr))
                .setBreached(breached)
                .build());
        }

        // Holdings grouped by ISIN / assetId
        Map<String, List<Lot>> lotsByAsset = openLots.stream()
            .collect(Collectors.groupingBy(Lot::assetId, LinkedHashMap::new, Collectors.toList()));
        List<FundHolding> holdingProtos = new ArrayList<>();
        for (Map.Entry<String, List<Lot>> entry : lotsByAsset.entrySet()) {
            String assetId = entry.getKey();
            List<Lot> lots = entry.getValue();
            String schemeName = lots.get(0).assetName();

            BigDecimal totalUnits = lots.stream().map(Lot::remainingUnits).reduce(BigDecimal.ZERO, BigDecimal::add);
            if (totalUnits.compareTo(BigDecimal.ZERO) <= 0) {
                continue;
            }
            BigDecimal investedInr = lots.stream().map(Lot::totalCostBasis).reduce(BigDecimal.ZERO, BigDecimal::add);
            BigDecimal avgNav = investedInr.divide(totalUnits, 4, RoundingMode.HALF_UP);
            BigDecimal latestNav = NavResolver.requireValidNav(navMap, assetId, schemeName, "SnapshotAssembler (holding " + assetId + ")");
            BigDecimal currentValueInr = totalUnits.multiply(latestNav);
            BigDecimal unrealizedGainInr = currentValueInr.subtract(investedInr);
            double holdingXirr = valuationService.calculateHoldingXirr(assetId, allEvents, today, currentValueInr);

            BucketEngine.Bucket bucket = BucketEngine.classifyAssetToBucket(assetId, schemeName);
            AssetCategory category = TaxClassifier.detectCategory(assetId, schemeName);
            LocalDate navDate = navDateMap.get(assetId);

            holdingProtos.add(FundHolding.newBuilder()
                .setIsin(assetId)
                .setSchemeName(schemeName)
                .setBucketId(bucket.name())
                .setAssetClass(category.name())
                .setUnits(fmt4(totalUnits))
                .setAvgNav(fmt4(avgNav))
                .setLatestNav(fmt4(latestNav))
                .setNavDate(navDate != null ? navDate.toString() : "")
                .setInvestedInr(fmt2(investedInr))
                .setCurrentValueInr(fmt2(currentValueInr))
                .setUnrealizedGainInr(fmt2(unrealizedGainInr))
                .setXirrPct(fmt2(BigDecimal.valueOf(holdingXirr)))
                .setIsLegacyExit(bucket == BucketEngine.Bucket.LEGACY_HOLDINGS)
                .build());
        }

        // Tax Lots
        TaxRulesConfig taxRules = TaxRulesLoader.loadRules(resolvedFy);
        BigDecimal harvestableLossInr = BigDecimal.ZERO;
        List<TaxLot> taxLotProtos = new ArrayList<>();
        for (Lot lot : openLots) {
            if (lot.remainingUnits().compareTo(BigDecimal.ZERO) <= 0) {
                continue;
            }
            BigDecimal nav = NavResolver.requireValidNav(navMap, lot.assetId(), lot.assetName(), "SnapshotAssembler (lot " + lot.lotId() + ")");
            AssetCategory category = TaxClassifier.detectCategory(lot.assetId(), lot.assetName());
            boolean isListed = TaxClassifier.isListed(lot.assetId(), lot.assetName());
            long holdingDays = ChronoUnit.DAYS.between(lot.acquisitionDate(), today);
            TaxTerm taxTerm = TaxClassifier.classifyTaxTerm(category, holdingDays, resolvedFy, isListed, lot.acquisitionDate(), today);

            long thresholdDays = (category == AssetCategory.EQUITY || isListed)
                ? taxRules.equityLtcgThresholdDays()
                : taxRules.goldInternationalThresholdDays();
            long daysToLtcg;
            if (taxTerm == TaxTerm.LONG_TERM || (category == AssetCategory.DEBT_SPECIFIED_50AA && !lot.acquisitionDate().isBefore(LocalDate.of(2023, 4, 1)))) {
                daysToLtcg = 0L;
            } else {
                daysToLtcg = Math.max(0L, thresholdDays - holdingDays);
            }

            BigDecimal effectiveCostPerUnit = lot.effectiveCostPerUnit(nav);
            BigDecimal effectiveTotalCost = lot.effectiveTotalCostBasis(nav);
            BigDecimal lotCurrentVal = lot.remainingUnits().multiply(nav);
            BigDecimal lotUnrealizedGain = lotCurrentVal.subtract(effectiveTotalCost);
            if (lotUnrealizedGain.compareTo(BigDecimal.ZERO) < 0) {
                harvestableLossInr = harvestableLossInr.add(lotUnrealizedGain.abs());
            }

            String taxBucket = resolveTaxBucket(category, isListed, taxTerm);
            taxLotProtos.add(TaxLot.newBuilder()
                .setLotId(lot.lotId())
                .setIsin(lot.assetId())
                .setSchemeName(lot.assetName())
                .setPurchaseDate(lot.acquisitionDate().toString())
                .setUnits(fmt4(lot.remainingUnits()))
                .setCostPerUnit(fmt4(lot.costPerUnit()))
                .setEffectiveCostPerUnit(fmt4(effectiveCostPerUnit))
                .setCurrentValueInr(fmt2(lotCurrentVal))
                .setUnrealizedGainInr(fmt2(lotUnrealizedGain))
                .setTaxBucket(taxBucket)
                .setDaysToLtcg((int) daysToLtcg)
                .build());
        }

        // Tax Harvest Summary
        ExemptionTracker.ExemptionStatus exStatus = ExemptionTracker.calculateExemptionStatus(matchedLots, resolvedFy);
        HarvestAdvisor.TaxHarvestResult harvestPlan = HarvestAdvisor.generateHarvestPlan(
            openLots, navMap, new BigDecimal(exStatus.exemptionUsed()), resolvedFy
        );

        TaxHarvestSummary taxSummaryProto = TaxHarvestSummary.newBuilder()
            .setFinancialYear(resolvedFy)
            .setRealizedLtcg112AInr(fmt2(new BigDecimal(exStatus.exemptionUsed())))
            .setExemptionLimit112AInr(fmt2(new BigDecimal(exStatus.exemptionLimit())))
            .setRemainingExemptionInr(fmt2(new BigDecimal(exStatus.exemptionRemaining())))
            .setRealizedStcg111AInr(fmt2(new BigDecimal(exStatus.netStcg())))
            .setHarvestableLtcgInr(fmt2(nz(harvestPlan.harvestableLtcgGain())))
            .setHarvestableLossInr(fmt2(harvestableLossInr))
            .build();

        // Rebalance Actions
        List<RebalanceAction> actionProtos = new ArrayList<>();
        for (BucketEngine.RebalanceRecommendation rec : rebalanceResult.recommendations()) {
            String actionType = switch (rec.action() != null ? rec.action().toUpperCase() : "") {
                case "BUY" -> "BUY_SIP_TOPUP";
                case "SELL" -> "HARVEST_REDEEM";
                default -> "HOLD";
            };
            String reason = rec.triggerType() != null ? rec.triggerType() : "REBALANCE";
            if (rec.taxTermSummary() != null && !rec.taxTermSummary().isBlank()) {
                reason = reason + ": " + rec.taxTermSummary();
            }
            actionProtos.add(RebalanceAction.newBuilder()
                .setIsin(rec.assetId() != null ? rec.assetId() : "")
                .setSchemeName(rec.assetName() != null ? rec.assetName() : "")
                .setActionType(actionType)
                .setAmountInr(fmt2(nz(rec.amount())))
                .setReason(reason)
                .build());
        }

        String driftStatus;
        if (anyBucketBreached) {
            driftStatus = "REBALANCE_WINDOW";
        } else if (nz(harvestPlan.harvestableLtcgGain()).compareTo(BigDecimal.ZERO) > 0) {
            driftStatus = "HARVEST_WINDOW";
        } else {
            driftStatus = "NOMINAL";
        }

        PortfolioSummary summaryProto = PortfolioSummary.newBuilder()
            .setTotalInvestedInr(fmt2(totalInvested))
            .setCurrentValueInr(fmt2(totalCurrentValue))
            .setAbsoluteReturnInr(fmt2(totalGain))
            .setXirrPct(fmt2(xirrPct))
            .setAthCorpusInr(fmt2(athCorpus))
            .setDrawdownFromAthPct(fmt2(drawdownFromAthPct))
            .setDriftStatus(driftStatus)
            .build();

        return PortfolioSnapshot.newBuilder()
            .setSchemaVersion(1)
            .setGeneratedAtIso(Instant.now().toString())
            .setSourceLedgerHmac(state.ledgerHash() != null ? state.ledgerHash() : "")
            .setSummary(summaryProto)
            .addAllBuckets(bucketProtos)
            .addAllHoldings(holdingProtos)
            .addAllTaxLots(taxLotProtos)
            .setTaxSummary(taxSummaryProto)
            .addAllRebalanceActions(actionProtos)
            .build();
    }

    private void validateBucketWeights(List<BucketEngine.BucketTarget> targets) {
        if (targets == null || targets.isEmpty()) {
            throw new IllegalStateException("Fail-closed: No active bucket targets configured");
        }
        BigDecimal sum = BigDecimal.ZERO;
        for (BucketEngine.BucketTarget t : targets) {
            if (t.targetPct() == null || t.targetPct().compareTo(BigDecimal.ZERO) < 0) {
                throw new IllegalStateException("Fail-closed: Invalid negative bucket weight for " + t.bucket());
            }
            sum = sum.add(t.targetPct());
        }
        if (sum.compareTo(MIN_WEIGHT_SUM) < 0 || sum.compareTo(MAX_WEIGHT_SUM) > 0) {
            throw new IllegalStateException("Fail-closed: Bucket target weights must sum to ~100%, got " + sum);
        }
    }

    private BigDecimal computeAthCorpus(BigDecimal currentTotalValue) {
        BigDecimal ath = currentTotalValue;
        if (marketDataRepository != null) {
            List<MarketDataRepository.NetWorthPoint> trend = marketDataRepository.getDailyNetWorthTrend();
            if (trend != null) {
                for (MarketDataRepository.NetWorthPoint p : trend) {
                    BigDecimal val = BigDecimal.valueOf(p.valuation());
                    if (val.compareTo(ath) > 0) {
                        ath = val;
                    }
                }
            }
        }
        return ath;
    }

    private static String resolveTaxBucket(AssetCategory category, boolean isListed, TaxTerm taxTerm) {
        if (category == AssetCategory.DEBT_SPECIFIED_50AA) {
            return "SLAB_50AA";
        }
        if (category != AssetCategory.EQUITY && !isListed && taxTerm == TaxTerm.SHORT_TERM) {
            return "SLAB_50AA";
        }
        return taxTerm == TaxTerm.LONG_TERM ? "LTCG_112A" : "STCG_111A";
    }

    private static String formatBucketDisplayName(BucketEngine.Bucket bucket) {
        return switch (bucket) {
            case EQUITY_CORE -> "Equity Core";
            case EQUITY_SATELLITE -> "Equity Satellite";
            case GOLD_SILVER, HEDGE_COMMODITY -> "Gold & Silver";
            case LIQUID_BUFFER, LIQUIDITY_ARBITRAGE -> "Liquid Buffer";
            case LEGACY_HOLDINGS -> "Legacy Holdings";
            case SATELLITE_VALUE -> "Satellite Value";
            case SATELLITE_MOMENTUM -> "Satellite Momentum";
            case SATELLITE_SMALLCAP -> "Satellite Smallcap";
        };
    }

    private static BigDecimal nz(BigDecimal val) {
        return val != null ? val : BigDecimal.ZERO;
    }

    private static String fmt2(BigDecimal val) {
        return nz(val).setScale(2, RoundingMode.HALF_UP).toPlainString();
    }

    private static String fmt4(BigDecimal val) {
        return nz(val).setScale(4, RoundingMode.HALF_UP).toPlainString();
    }
}
