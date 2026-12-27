package com.portfolioos.core.controllers;

import com.portfolioos.core.persistence.MarketDataRepository;
import com.portfolioos.core.service.LedgerCacheService;
import com.portfolioos.core.valuation.ExitLoadCalculator;
import com.portfolioos.core.model.Lot;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RestController;

import java.math.BigDecimal;
import java.math.RoundingMode;
import java.time.LocalDate;
import java.util.*;
import java.util.stream.Collectors;

@RestController
@RequestMapping({"/api/v1/audit", "/api/v1/analytics"})
public class AuditController {

    private final LedgerCacheService cacheService;
    private final MarketDataRepository marketDataRepository;
    private final com.portfolioos.core.service.PortfolioValuationService valuationService;

    public AuditController(
        LedgerCacheService cacheService,
        MarketDataRepository marketDataRepository,
        @org.springframework.beans.factory.annotation.Autowired(required = false) com.portfolioos.core.service.PortfolioValuationService valuationService
    ) {
        this.cacheService = cacheService;
        this.marketDataRepository = marketDataRepository;
        this.valuationService = valuationService;
    }

    public record FundHealthItem(
        String isin,
        String fundName,
        double currentNav,
        double peak52wNav,
        double drawdownPct,
        double exitLoadFreeUnits,
        double exitLoadFreePct,
        String healthStatus,
        Map<String, Object> quantMetrics
    ) {}

    @GetMapping("/fund-health")
    public ResponseEntity<Map<String, Object>> getFundHealth() {
        LedgerCacheService.CachedLedgerState state = cacheService.getCachedState();
        List<Lot> openLots = state.fifoResult().openLots();
        Map<String, BigDecimal> navMap = state.navMap();
        LocalDate today = LocalDate.now();

        Set<String> heldIsins = openLots.stream().map(Lot::assetId).collect(Collectors.toSet());
        Map<String, BigDecimal> peakNavMap = marketDataRepository.get52WeekPeakNavs(heldIsins);
        var seriesWithDates = marketDataRepository.getNavHistorySeriesWithDates(heldIsins);
        Map<String, Map<String, Object>> quantMetricsMap = computeQuantMetrics(seriesWithDates);

        Map<String, List<Lot>> grouped = openLots.stream().collect(Collectors.groupingBy(Lot::assetId));
        List<FundHealthItem> items = new ArrayList<>();

        for (Map.Entry<String, List<Lot>> entry : grouped.entrySet()) {
            String isin = entry.getKey();
            List<Lot> lots = entry.getValue();
            String name = lots.get(0).assetName();

            BigDecimal currentNav = com.portfolioos.core.valuation.NavResolver.requireValidNav(navMap, isin, name, "AuditController.getFundHealth");
            BigDecimal peakNav = peakNavMap.getOrDefault(isin, currentNav).max(currentNav);
            double ddPct = peakNav.compareTo(BigDecimal.ZERO) > 0
                ? currentNav.subtract(peakNav).divide(peakNav, 4, RoundingMode.HALF_UP).doubleValue() * 100.0
                : 0.0;

            var exitSummary = ExitLoadCalculator.calculateForAsset(isin, name, lots, currentNav, today);

            String status = "HEALTHY";
            if (ddPct < -15.0) {
                status = "DEEP_DRAWDOWN_WATCH";
            } else if (ddPct < -10.0) {
                status = "MODERATE_DRAWDOWN";
            }

            Map<String, Object> metrics = quantMetricsMap.getOrDefault(isin, Collections.emptyMap());

            items.add(new FundHealthItem(
                isin,
                name,
                currentNav.doubleValue(),
                peakNav.doubleValue(),
                ddPct,
                exitSummary.exitLoadFreeUnits().doubleValue(),
                exitSummary.exitLoadFreePct(),
                status,
                metrics
            ));
        }

        return ResponseEntity.ok(Map.of(
            "status", "OK",
            "as_of", today.toString(),
            "fund_count", items.size(),
            "funds", items
        ));
    }

    private Map<String, Map<String, Object>> computeQuantMetrics(
        Map<String, MarketDataRepository.NavHistorySeriesEntry> seriesMap
    ) {
        if (seriesMap == null || seriesMap.isEmpty()) {
            return Collections.emptyMap();
        }
        Map<String, Map<String, Object>> result = new HashMap<>();
        for (Map.Entry<String, MarketDataRepository.NavHistorySeriesEntry> entry : seriesMap.entrySet()) {
            List<Double> navs = entry.getValue() != null ? entry.getValue().navs() : null;
            if (navs == null || navs.size() < 2) continue;

            List<Double> returns = new ArrayList<>(navs.size() - 1);
            double peak = navs.get(0);
            double maxDd = 0.0;
            for (int i = 0; i < navs.size(); i++) {
                double cur = navs.get(i);
                if (cur > peak) peak = cur;
                if (peak > 0.0) {
                    double dd = ((cur - peak) / peak) * 100.0;
                    if (dd < maxDd) maxDd = dd;
                }
                if (i > 0 && navs.get(i - 1) > 0.0) {
                    returns.add((cur - navs.get(i - 1)) / navs.get(i - 1));
                }
            }

            double first = navs.get(0);
            double last = navs.get(navs.size() - 1);
            double totalRetPct = first > 0.0 ? ((last - first) / first) * 100.0 : 0.0;

            double annVolPct = 0.0;
            if (returns.size() >= 2) {
                double mean = returns.stream().mapToDouble(Double::doubleValue).average().orElse(0.0);
                double variance = returns.stream()
                    .mapToDouble(r -> (r - mean) * (r - mean))
                    .sum() / (returns.size() - 1);
                annVolPct = Math.sqrt(variance) * Math.sqrt(252.0) * 100.0;
            }

            Map<String, Object> m = new LinkedHashMap<>();
            m.put("annualizedVolatilityPct", Math.round(annVolPct * 100.0) / 100.0);
            m.put("totalReturnPct", Math.round(totalRetPct * 100.0) / 100.0);
            m.put("maxDrawdownPct", Math.round(maxDd * 100.0) / 100.0);
            m.put("sampleDays", navs.size());
            result.put(entry.getKey(), m);
        }
        return result;
    }

    @GetMapping("/benchmark-series")
    public ResponseEntity<Map<String, Object>> getBenchmarkSeries(
        @org.springframework.web.bind.annotation.RequestParam(value = "id", defaultValue = "NIFTY_500_TRI") String benchmarkId
    ) {
        var series = marketDataRepository.getBenchmarkSeries(benchmarkId);
        return ResponseEntity.ok(Map.of(
            "status", "OK",
            "benchmark_id", benchmarkId,
            "dates", series.dates(),
            "levels", series.navs()
        ));
    }

    @GetMapping("/benchmark-comparison")
    public ResponseEntity<Map<String, Object>> getBenchmarkComparison(
        @org.springframework.web.bind.annotation.RequestParam(value = "id", defaultValue = "NIFTY_500_TRI") String benchmarkId
    ) {
        String normalizedId = com.portfolioos.core.service.PortfolioValuationService.normalizeBenchmarkId(benchmarkId);
        if (valuationService != null) {
            valuationService.ensureBenchmarkData(normalizedId);
        }
        var series = marketDataRepository.getBenchmarkSeries(normalizedId);
        var state = cacheService.getCachedState();
        List<com.portfolioos.core.model.TaxEvent> events = state != null ? state.events() : List.of();

        if (series.dates().isEmpty() || series.navs().isEmpty() || events.isEmpty()) {
            return ResponseEntity.ok(Map.of(
                "status", "UNAVAILABLE",
                "benchmark_id", normalizedId,
                "portfolio_xirr_pct", 0.0,
                "benchmark_xirr_pct", 0.0,
                "alpha_pct", 0.0,
                "portfolio_value", 0.0,
                "benchmark_shadow_value", 0.0,
                "value_delta", 0.0,
                "sample_days", series.dates().size()
            ));
        }

        // Build sorted benchmark lookup
        TreeMap<LocalDate, Double> benchNavMap = new TreeMap<>();
        for (int i = 0; i < series.dates().size(); i++) {
            benchNavMap.put(LocalDate.parse(series.dates().get(i)), series.navs().get(i));
        }
        LocalDate latestBenchDate = benchNavMap.lastKey();
        double latestBenchNav = benchNavMap.get(latestBenchDate);

        double shadowUnits = 0.0;
        List<com.portfolioos.core.xirr.CashFlow> portfolioFlows = new ArrayList<>();
        List<com.portfolioos.core.xirr.CashFlow> shadowFlows = new ArrayList<>();

        List<com.portfolioos.core.model.TaxEvent> sorted = events.stream()
            .sorted(Comparator.comparing(com.portfolioos.core.model.TaxEvent::eventDate))
            .toList();

        for (var ev : sorted) {
            if (ev.grossAmount() == null || ev.grossAmount().compareTo(BigDecimal.ZERO) <= 0) continue;
            double amt = ev.grossAmount().doubleValue();
            var floorEntry = benchNavMap.floorEntry(ev.eventDate());
            if (floorEntry == null) floorEntry = benchNavMap.ceilingEntry(ev.eventDate());
            if (floorEntry == null || floorEntry.getValue() <= 0) continue;

            double bNav = floorEntry.getValue();
            switch (ev.eventType()) {
                case ACQUISITION, SIP_INSTALMENT -> {
                    shadowUnits += amt / bNav;
                    BigDecimal negAmt = BigDecimal.valueOf(-amt);
                    portfolioFlows.add(new com.portfolioos.core.xirr.CashFlow(ev.eventDate(), negAmt));
                    shadowFlows.add(new com.portfolioos.core.xirr.CashFlow(ev.eventDate(), negAmt));
                }
                case DISPOSAL, SGB_MATURITY -> {
                    shadowUnits -= amt / bNav;
                    BigDecimal posAmt = BigDecimal.valueOf(amt);
                    portfolioFlows.add(new com.portfolioos.core.xirr.CashFlow(ev.eventDate(), posAmt));
                    shadowFlows.add(new com.portfolioos.core.xirr.CashFlow(ev.eventDate(), posAmt));
                }
                default -> {}
            }
        }

        double portfolioVal = 0.0;
        if (valuationService != null) {
            var summary = valuationService.getPortfolioSummary("2026-27");
            if (summary != null && summary.totalCurrentValue() != null) {
                portfolioVal = Double.parseDouble(summary.totalCurrentValue());
            }
        }
        double shadowVal = Math.max(0.0, shadowUnits * latestBenchNav);
        LocalDate asOfDate = LocalDate.now();
        portfolioFlows.add(new com.portfolioos.core.xirr.CashFlow(asOfDate, BigDecimal.valueOf(portfolioVal)));
        shadowFlows.add(new com.portfolioos.core.xirr.CashFlow(asOfDate, BigDecimal.valueOf(shadowVal)));

        var xirrEngine = new com.portfolioos.core.xirr.XirrEngine();
        double portXirr = Math.round(xirrEngine.calculateXirr(portfolioFlows) * 100.0) / 100.0;
        double benchXirr = Math.round(xirrEngine.calculateXirr(shadowFlows) * 100.0) / 100.0;
        double alphaPct = Math.round((portXirr - benchXirr) * 100.0) / 100.0;
        double valueDelta = Math.round((portfolioVal - shadowVal) * 100.0) / 100.0;

        Map<String, Object> out = new LinkedHashMap<>();
        out.put("status", "OK");
        out.put("benchmark_id", normalizedId);
        out.put("latest_benchmark_date", latestBenchDate.toString());
        out.put("sample_days", series.dates().size());
        out.put("portfolio_value", Math.round(portfolioVal * 100.0) / 100.0);
        out.put("benchmark_shadow_value", Math.round(shadowVal * 100.0) / 100.0);
        out.put("value_delta", valueDelta);
        out.put("portfolio_xirr_pct", portXirr);
        out.put("benchmark_xirr_pct", benchXirr);
        out.put("alpha_pct", alphaPct);
        return ResponseEntity.ok(out);
    }
}
