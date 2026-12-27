package com.portfolioos.core.service;

import com.portfolioos.core.config.BucketTargetsConfig;
import com.portfolioos.core.config.BucketTargetsConfig.BucketType;
import com.portfolioos.core.dtos.RebalancePlanDtos.RebalancePlanDto;
import com.portfolioos.core.model.Lot;
import com.portfolioos.core.persistence.TriggerHistoryRepository;
import com.portfolioos.core.rules.BucketConfigLoader;
import com.portfolioos.core.valuation.BucketEngine;
import com.portfolioos.core.valuation.RebalanceWaterfallEngine;
import com.portfolioos.core.valuation.RebalanceWaterfallEngine.RoutingResult;

import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

import java.math.BigDecimal;
import java.math.RoundingMode;
import java.time.LocalDate;
import java.util.*;

import static org.junit.jupiter.api.Assertions.*;

class RebalanceWaterfallRoutingTest {

    private TriggerHistoryRepository repository;
    private RebalanceTriggerEvaluator evaluator;

    @BeforeEach
    void setUp() {
        repository = new TriggerHistoryRepository(":memory:");
        repository.clearAll();
        evaluator = new RebalanceTriggerEvaluator(repository);
    }

    @AfterEach
    void tearDown() {
        if (repository != null) {
            repository.close();
        }
    }

    private static Map<BucketType, BigDecimal> defaultTargetWeights() {
        return Map.of(
            BucketType.EQUITY_CORE, new BigDecimal("50.00"),
            BucketType.EQUITY_SATELLITE, new BigDecimal("30.00"),
            BucketType.GOLD_SILVER, new BigDecimal("10.00"),
            BucketType.LIQUID_BUFFER, new BigDecimal("10.00")
        );
    }

    @Test
    @DisplayName("Fixture 1: Path A — Small Cap surge (13%) + Gold deficit (7%): full trim routes to Gold")
    void testPathA_SmallCapSurge_RoutesToGold() {
        BigDecimal portfolioTotal = new BigDecimal("1000000.00");
        BigDecimal trimAmount = new BigDecimal("30000.00");
        BucketTargetsConfig config = BucketConfigLoader.loadV24Config();

        Map<BucketType, BigDecimal> postSellValues = Map.of(
            BucketType.EQUITY_CORE, new BigDecimal("500000.00"),
            BucketType.EQUITY_SATELLITE, new BigDecimal("300000.00"),
            BucketType.GOLD_SILVER, new BigDecimal("70000.00"),
            BucketType.LIQUID_BUFFER, new BigDecimal("100000.00")
        );

        RoutingResult alloc = RebalanceWaterfallEngine.routeProceedsV24(
            config, RebalanceTriggerEvaluator.TriggerType.DRIFT,
            BigDecimal.ZERO, trimAmount, portfolioTotal, postSellValues, defaultTargetWeights()
        );

        assertNotNull(alloc);
        assertEquals(0, new BigDecimal("30000.00").compareTo(alloc.bucketBuysInr().get(BucketType.GOLD_SILVER)),
            "Full 30,000 trim must route to Gold to satisfy its 30,000 deficit");
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.bucketBuysInr().get(BucketType.LIQUID_BUFFER)));
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.bucketBuysInr().get(BucketType.EQUITY_CORE)));
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.cashOverflowInr()));
    }

    @Test
    @DisplayName("Fixture 2: Path B1 — Small Cap surge (13%) + Arbitrage deficit (9%) + Core deficit (48%): 1% to Arbitrage, 2% to Core")
    void testPathB1_SmallCapSurge_ArbitrageAndCoreDeficits() {
        BigDecimal portfolioTotal = new BigDecimal("1000000.00");
        BigDecimal trimAmount = new BigDecimal("30000.00");
        BucketTargetsConfig config = BucketConfigLoader.loadV24Config();

        Map<BucketType, BigDecimal> postSellValues = Map.of(
            BucketType.EQUITY_CORE, new BigDecimal("480000.00"),
            BucketType.EQUITY_SATELLITE, new BigDecimal("300000.00"),
            BucketType.GOLD_SILVER, new BigDecimal("100000.00"),
            BucketType.LIQUID_BUFFER, new BigDecimal("90000.00")
        );

        RoutingResult alloc = RebalanceWaterfallEngine.routeProceedsV24(
            config, RebalanceTriggerEvaluator.TriggerType.DRIFT,
            BigDecimal.ZERO, trimAmount, portfolioTotal, postSellValues, defaultTargetWeights()
        );

        assertNotNull(alloc);
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.bucketBuysInr().get(BucketType.GOLD_SILVER)));
        assertEquals(0, new BigDecimal("10000.00").compareTo(alloc.bucketBuysInr().get(BucketType.LIQUID_BUFFER)));
        assertEquals(0, new BigDecimal("20000.00").compareTo(alloc.bucketBuysInr().get(BucketType.EQUITY_CORE)));
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.cashOverflowInr()));
    }

    @Test
    @DisplayName("Fixture 3: Path B2 — Small Cap surge (13%), all deficits zero, Arbitrage at 10%: full 3% to Arbitrage terminal sink (lands at 13% <= 15% cap)")
    void testPathB2_SmallCapSurge_ArbitrageTerminalSink() {
        BigDecimal portfolioTotal = new BigDecimal("1000000.00");
        BigDecimal trimAmount = new BigDecimal("30000.00");
        BucketTargetsConfig config = BucketConfigLoader.loadV24Config();

        BigDecimal arbValue = new BigDecimal("100000.00");
        Map<BucketType, BigDecimal> postSellValues = Map.of(
            BucketType.EQUITY_CORE, new BigDecimal("500000.00"),
            BucketType.EQUITY_SATELLITE, new BigDecimal("300000.00"),
            BucketType.GOLD_SILVER, new BigDecimal("100000.00"),
            BucketType.LIQUID_BUFFER, arbValue
        );

        RoutingResult alloc = RebalanceWaterfallEngine.routeProceedsV24(
            config, RebalanceTriggerEvaluator.TriggerType.DRIFT,
            BigDecimal.ZERO, trimAmount, portfolioTotal, postSellValues, defaultTargetWeights()
        );

        assertNotNull(alloc);
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.bucketBuysInr().get(BucketType.GOLD_SILVER)));
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.bucketBuysInr().get(BucketType.EQUITY_CORE)));
        assertEquals(0, new BigDecimal("30000.00").compareTo(alloc.bucketBuysInr().get(BucketType.LIQUID_BUFFER)));
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.cashOverflowInr()));

        BigDecimal arbFinal = arbValue.add(alloc.bucketBuysInr().get(BucketType.LIQUID_BUFFER));
        assertEquals(0, new BigDecimal("130000.00").compareTo(arbFinal),
            "Arbitrage final value lands at 130,000 (13% <= 15% ceiling cap)");
    }

    @Test
    @DisplayName("Fixture 4: Path B3 (Overflow) — Arbitrage already at 14%, large 4% trim, all deficits zero: 1% fills Arbitrage to 15%, remaining 3% to cash overflow")
    void testPathB3_ArbitrageTerminalSinkOverflowToCash() {
        BigDecimal portfolioTotal = new BigDecimal("1000000.00");
        BigDecimal trimAmount = new BigDecimal("40000.00");
        BucketTargetsConfig config = BucketConfigLoader.loadV24Config();

        BigDecimal arbValue = new BigDecimal("140000.00");
        Map<BucketType, BigDecimal> postSellValues = Map.of(
            BucketType.EQUITY_CORE, new BigDecimal("500000.00"),
            BucketType.EQUITY_SATELLITE, new BigDecimal("300000.00"),
            BucketType.GOLD_SILVER, new BigDecimal("100000.00"),
            BucketType.LIQUID_BUFFER, arbValue
        );

        RoutingResult alloc = RebalanceWaterfallEngine.routeProceedsV24(
            config, RebalanceTriggerEvaluator.TriggerType.DRIFT,
            BigDecimal.ZERO, trimAmount, portfolioTotal, postSellValues, defaultTargetWeights()
        );

        assertNotNull(alloc);
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.bucketBuysInr().get(BucketType.GOLD_SILVER)));
        assertEquals(0, BigDecimal.ZERO.compareTo(alloc.bucketBuysInr().get(BucketType.EQUITY_CORE)));
        assertEquals(0, new BigDecimal("10000.00").compareTo(alloc.bucketBuysInr().get(BucketType.LIQUID_BUFFER)));
        assertEquals(0, new BigDecimal("30000.00").compareTo(alloc.cashOverflowInr()));

        BigDecimal arbFinal = arbValue.add(alloc.bucketBuysInr().get(BucketType.LIQUID_BUFFER));
        assertEquals(0, new BigDecimal("150000.00").compareTo(arbFinal),
            "Arbitrage final value hits exactly 150,000 (15% hard ceiling cap)");
    }

    @Test
    @DisplayName("Fixture 5a: Core aggregate band fires independently when Core is 70% total (70% > 65% max)")
    void testCoreAggregateBandFiresIndependently() {
        LocalDate today = LocalDate.of(2026, 8, 26);
        // Total Corpus = 1,000,000. Core = 700,000 (70% total > 65% aggregate max)
        // Core internal split: LargeMid = 420,000 (60%), PPFC = 280,000 (40%) -> Ratio 0.60 (within 0.45-0.75)
        Lot lmLot = new Lot("lot-lm", "INF109KC12U0", "ICICI LargeMidcap 250", today.minusDays(400), new BigDecimal("4200"), new BigDecimal("4200"), new BigDecimal("100.00"), new BigDecimal("420000.00"), false, null);
        Lot ppfcLot = new Lot("lot-ppfc", "INF879O01027", "Parag Parikh Flexi Cap", today.minusDays(400), new BigDecimal("2800"), new BigDecimal("2800"), new BigDecimal("100.00"), new BigDecimal("280000.00"), false, null);
        Lot valLot = new Lot("lot-val", "INF109KC13X2", "ICICI Value 30", today.minusDays(400), new BigDecimal("3000"), new BigDecimal("3000"), new BigDecimal("100.00"), new BigDecimal("300000.00"), false, null);

        List<Lot> openLots = List.of(lmLot, ppfcLot, valLot);
        Map<String, BigDecimal> navMap = Map.of(
            "INF109KC12U0", new BigDecimal("100.00"),
            "INF879O01027", new BigDecimal("100.00"),
            "INF109KC13X2", new BigDecimal("100.00")
        );

        RebalanceTriggerEvaluator.TriggerResolution res = evaluator.getCurrentStatus(
            openLots, navMap, new BigDecimal("1000.00"), new BigDecimal("1000.00"), null, null, today
        );

        assertNotNull(res);
        assertEquals("DRIFT", res.triggerType());
        assertTrue(res.driftedBuckets().contains("EQUITY_CORE"), "EQUITY_CORE must fire when Core aggregate is 70% (>55%)");
    }

    @Test
    @DisplayName("Fixture 5b: Core internal imbalance (0.80 vs 0.60 target) does not fire automated sells under v3.0 passive remediation when aggregate is 50%")
    void testCoreCircuitBreakerFiresIndependently() {
        LocalDate today = LocalDate.of(2026, 8, 26);
        // Total Corpus = 1,000,000. Core = 500,000 (50% total, exactly on target)
        // Core internal split: LargeMid = 400,000 (80%), PPFC = 100,000 (20%) -> Ratio 0.80
        Lot lmLot = new Lot("lot-lm", "INF109KC12U0", "ICICI LargeMidcap 250", today.minusDays(400), new BigDecimal("4000"), new BigDecimal("4000"), new BigDecimal("100.00"), new BigDecimal("400000.00"), false, null);
        Lot ppfcLot = new Lot("lot-ppfc", "INF879O01027", "Parag Parikh Flexi Cap", today.minusDays(400), new BigDecimal("1000"), new BigDecimal("1000"), new BigDecimal("100.00"), new BigDecimal("100000.00"), false, null);

        // Satellites filling remaining 50%
        Lot valLot = new Lot("lot-val", "INF109KC13X2", "ICICI Value 30", today.minusDays(400), new BigDecimal("1000"), new BigDecimal("1000"), new BigDecimal("100.00"), new BigDecimal("100000.00"), false, null);
        Lot momLot = new Lot("lot-mom", "INF754K01TN5", "Edelweiss Momentum", today.minusDays(400), new BigDecimal("1000"), new BigDecimal("1000"), new BigDecimal("100.00"), new BigDecimal("100000.00"), false, null);
        Lot scLot = new Lot("lot-sc", "INF204K01K15", "Nippon Small Cap", today.minusDays(400), new BigDecimal("1000"), new BigDecimal("1000"), new BigDecimal("100.00"), new BigDecimal("100000.00"), false, null);
        Lot goldLot = new Lot("lot-gold", "INF247L01BM8", "Motilal Gold FoF", today.minusDays(400), new BigDecimal("1000"), new BigDecimal("1000"), new BigDecimal("100.00"), new BigDecimal("100000.00"), false, null);
        Lot arbLot = new Lot("lot-arb", "INF205K01KR8", "Invesco Arbitrage", today.minusDays(400), new BigDecimal("1000"), new BigDecimal("1000"), new BigDecimal("100.00"), new BigDecimal("100000.00"), false, null);

        List<Lot> openLots = List.of(lmLot, ppfcLot, valLot, momLot, scLot, goldLot, arbLot);
        Map<String, BigDecimal> navMap = Map.of(
            "INF109KC12U0", new BigDecimal("100.00"),
            "INF879O01027", new BigDecimal("100.00"),
            "INF109KC13X2", new BigDecimal("100.00"),
            "INF754K01TN5", new BigDecimal("100.00"),
            "INF204K01K15", new BigDecimal("100.00"),
            "INF247L01BM8", new BigDecimal("100.00"),
            "INF205K01KR8", new BigDecimal("100.00")
        );

        RebalanceTriggerEvaluator.TriggerResolution res = evaluator.getCurrentStatus(
            openLots, navMap, new BigDecimal("1000.00"), new BigDecimal("1000.00"), null, null, today
        );

        assertNotNull(res);
        assertEquals("NONE", res.triggerType(), "Internal scheme ratio imbalance alone must NOT trigger automated sells under v3.0 passive remediation");
        assertFalse(res.hasSellSide());
    }

    @Test
    @DisplayName("Fixture 6: Cooldown source-keyed — plan containing BUY actions only does not trigger/reset sell cooldown; plan with SELL action does")
    void testCooldownSourceKeyed() {
        LocalDate today = LocalDate.of(2026, 8, 26);

        // Gold Floor Backstop trigger (BUY-only action)
        repository.recordExecution("plan-buy-1", "GOLD_FLOOR_BACKSTOP", "GOLD_FLOOR_BACKSTOP_TRIGGERED", today.atStartOfDay(), false, true, "{}", 0);

        // Verify sell cooldown remains INACTIVE (0 sell executions recorded)
        Optional<java.time.LocalDateTime> lastSellOpt = repository.getLastSellSideFiringDate();
        assertTrue(lastSellOpt.isEmpty(), "BUY-only execution must NOT set last sell side firing date");

        // Sell execution (DRIFT trigger with SELL action)
        repository.recordExecution("plan-sell-1", "DRIFT", "DRIFT_THRESHOLD_EXCEEDED", today.atStartOfDay(), true, true, "{}", 0);

        // Verify sell cooldown is now ACTIVE
        Optional<java.time.LocalDateTime> lastSellAfter = repository.getLastSellSideFiringDate();
        assertTrue(lastSellAfter.isPresent(), "SELL action execution MUST record sell side firing date");
    }

    @Test
    @DisplayName("Fixture 7: Cooldown cross-cycle — floor breach sell followed 10 days later by Small Cap ceiling breach is suppressed by 30-day sell cooldown")
    void testCooldownCrossCycleSuppression() {
        LocalDate day0 = LocalDate.of(2026, 8, 1);
        LocalDate day10 = LocalDate.of(2026, 8, 11);

        // Day 0: Arbitrage sell execution to fund floor breach
        repository.recordExecution("plan-floor-sell", "DRIFT", "ARBITRAGE_FLOOR_BREACH", day0.atStartOfDay(), true, false, "{}", 0);

        // Day 10 (10 days later): Small Cap ceiling breach (13%)
        // Total Corpus = 1,000,000. Small Cap = 130,000 (13% > 11.5% ceiling), Gold = 100,000 (10%), Core = 770,000 (77%)
        Lot scLot = new Lot("lot-sc", "INF204K01K15", "Nippon Small Cap", day10.minusDays(400), new BigDecimal("1300"), new BigDecimal("1300"), new BigDecimal("100.00"), new BigDecimal("130000.00"), false, null);
        Lot goldLot = new Lot("lot-gold", "INF247L01BM8", "Motilal Gold FoF", day10.minusDays(400), new BigDecimal("1000"), new BigDecimal("1000"), new BigDecimal("100.00"), new BigDecimal("100000.00"), false, null);
        Lot coreLot = new Lot("lot-core", "INF109KC12U0", "ICICI LargeMidcap", day10.minusDays(400), new BigDecimal("7700"), new BigDecimal("7700"), new BigDecimal("100.00"), new BigDecimal("770000.00"), false, null);

        List<Lot> openLots = List.of(scLot, goldLot, coreLot);
        Map<String, BigDecimal> navMap = Map.of(
            "INF204K01K15", new BigDecimal("100.00"),
            "INF247L01BM8", new BigDecimal("100.00"),
            "INF109KC12U0", new BigDecimal("100.00")
        );

        RebalanceTriggerEvaluator.TriggerResolution res = evaluator.getCurrentStatus(
            openLots, navMap, new BigDecimal("1000.00"), new BigDecimal("1000.00"), null, null, day10
        );

        assertNotNull(res);
        assertTrue(res.sellCooldownActive(), "Sell cooldown must be active on Day 10 (10 days since Day 0 sell)");
        assertEquals("DRIFT_BLOCKED_BY_COOLDOWN", res.reasonCode(), "Small Cap ceiling breach suppression reason must be preserved");
        assertEquals("NONE", res.triggerType(), "Drift sell is suppressed during 30-day sell cooldown");
        assertFalse(res.hasSellSide(), "Sell side must be suppressed during 30-day cooldown");
    }

    @Test
    @DisplayName("Fixture 7b: Cooldown cross-cycle — drift suppressed with triggerType=NONE when Gold is not underweight")
    void testCooldownSuppressesAllWhenGoldBalanced() {
        LocalDate day0 = LocalDate.of(2026, 8, 1);
        LocalDate day10 = LocalDate.of(2026, 8, 11);

        repository.recordExecution("plan-floor-sell", "DRIFT", "ARBITRAGE_FLOOR_BREACH", day0.atStartOfDay(), true, false, "{}", 0);

        // Small Cap: 130,000 (breach), Gold: 150,000 (15% target - balanced), Core: 720,000
        Lot scLot = new Lot("lot-sc", "INF204K01K15", "Nippon Small Cap", day10.minusDays(400), new BigDecimal("1300"), new BigDecimal("1300"), new BigDecimal("100.00"), new BigDecimal("130000.00"), false, null);
        Lot goldLot = new Lot("lot-gold", "INF247L01BM8", "Motilal Gold FoF", day10.minusDays(400), new BigDecimal("1500"), new BigDecimal("1500"), new BigDecimal("100.00"), new BigDecimal("150000.00"), false, null);
        Lot coreLot = new Lot("lot-core", "INF109KC12U0", "ICICI LargeMidcap", day10.minusDays(400), new BigDecimal("7200"), new BigDecimal("7200"), new BigDecimal("100.00"), new BigDecimal("720000.00"), false, null);

        RebalanceTriggerEvaluator.TriggerResolution res = evaluator.getCurrentStatus(
            List.of(scLot, goldLot, coreLot), Map.of(
                "INF204K01K15", new BigDecimal("100.00"),
                "INF247L01BM8", new BigDecimal("100.00"),
                "INF109KC12U0", new BigDecimal("100.00")
            ), new BigDecimal("1000.00"), new BigDecimal("1000.00"), null, null, day10
        );

        assertNotNull(res);
        assertTrue(res.sellCooldownActive());
        assertEquals("DRIFT_BLOCKED_BY_COOLDOWN", res.reasonCode());
        assertEquals("NONE", res.triggerType(), "When Gold is balanced, triggerType must be NONE");
    }
}
