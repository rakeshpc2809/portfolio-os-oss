package com.portfolioos.core.sync;

import com.portfolioos.core.matcher.FifoMatcher;
import com.portfolioos.core.model.EventType;
import com.portfolioos.core.model.Lot;
import com.portfolioos.core.model.TaxEvent;
import com.portfolioos.core.ports.EventStorePort;
import com.portfolioos.core.service.LedgerCacheService;
import com.portfolioos.core.service.PortfolioValuationService;
import com.portfolioos.sync.v1.PortfolioSnapshot;
import org.junit.jupiter.api.Test;

import java.math.BigDecimal;
import java.time.Instant;
import java.time.LocalDate;
import java.util.List;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.*;
import static org.mockito.ArgumentMatchers.*;
import static org.mockito.Mockito.*;

class SnapshotAssemblerTest {

    private static Lot sampleLot(String lotId, BigDecimal remainingUnits) {
        return new Lot(
            lotId,
            "INF879O01027",
            "Parag Parikh Flexi Cap Fund Direct Growth",
            LocalDate.of(2024, 1, 15),
            new BigDecimal("1000.0000"),
            remainingUnits,
            new BigDecimal("80.0000"),
            new BigDecimal("80000.00"),
            false,
            null,
            null
        );
    }

    private static LedgerCacheService.CachedLedgerState healthyState(List<Lot> openLots, boolean hmacVerified) {
        TaxEvent ev = new TaxEvent(
            "EV-1",
            "INF879O01027",
            "Parag Parikh Flexi Cap Fund Direct Growth",
            "INF879O01027",
            null,
            EventType.ACQUISITION,
            LocalDate.of(2024, 1, 15),
            new BigDecimal("1000.0000"),
            new BigDecimal("80.0000"),
            new BigDecimal("80000.00"),
            "CAS",
            Instant.now()
        );
        return new LedgerCacheService.CachedLedgerState(
            List.of(ev),
            new FifoMatcher.FifoResult(openLots, List.of()),
            Map.of("INF879O01027", new BigDecimal("95.0000")),
            "hmac-chain-root-1234",
            System.currentTimeMillis(),
            "HEALTHY",
            Map.of("INF879O01027", LocalDate.of(2026, 12, 6)),
            hmacVerified
        );
    }

    @Test
    void assemblesExactDecimalSnapshotWhenInvariantsHold() {
        LedgerCacheService cacheService = mock(LedgerCacheService.class);
        PortfolioValuationService valuationService = mock(PortfolioValuationService.class);
        EventStorePort eventStore = mock(EventStorePort.class);

        when(cacheService.getCachedState()).thenReturn(healthyState(List.of(sampleLot("LOT-1", new BigDecimal("1000.0000"))), true));
        when(eventStore.verifyLedgerIntegrity()).thenReturn(true);
        when(valuationService.computeValuationMetrics(anyString())).thenReturn(
            new PortfolioValuationService.PortfolioValuationMetrics(
                new BigDecimal("80000.00"),
                new BigDecimal("95000.00"),
                new BigDecimal("15000.00"),
                12.34,
                "12.34%",
                1
            )
        );
        when(valuationService.calculateHoldingXirr(eq("INF879O01027"), anyList(), any(), any())).thenReturn(12.34);

        SnapshotAssembler assembler = new SnapshotAssembler(cacheService, valuationService, null, eventStore);
        PortfolioSnapshot snapshot = assembler.assemble(LocalDate.of(2026, 12, 7));

        assertEquals(1, snapshot.getSchemaVersion());
        assertEquals("hmac-chain-root-1234", snapshot.getSourceLedgerHmac());
        assertEquals("80000.00", snapshot.getSummary().getTotalInvestedInr());
        assertEquals("95000.00", snapshot.getSummary().getCurrentValueInr());
        assertEquals("15000.00", snapshot.getSummary().getAbsoluteReturnInr());
        assertEquals("12.34", snapshot.getSummary().getXirrPct());
        assertEquals(1, snapshot.getHoldingsCount());
        assertEquals("1000.0000", snapshot.getHoldings(0).getUnits());
        assertEquals("95.0000", snapshot.getHoldings(0).getLatestNav());
        assertEquals(1, snapshot.getTaxLotsCount());
        assertEquals("LTCG_112A", snapshot.getTaxLots(0).getTaxBucket());
        assertFalse(snapshot.getBucketsList().isEmpty());
    }

    @Test
    void failsClosedWhenHoldingsEmpty() {
        LedgerCacheService cacheService = mock(LedgerCacheService.class);
        PortfolioValuationService valuationService = mock(PortfolioValuationService.class);
        EventStorePort eventStore = mock(EventStorePort.class);

        when(cacheService.getCachedState()).thenReturn(healthyState(List.of(), true));
        when(eventStore.verifyLedgerIntegrity()).thenReturn(true);

        SnapshotAssembler assembler = new SnapshotAssembler(cacheService, valuationService, null, eventStore);
        IllegalStateException ex = assertThrows(IllegalStateException.class, assembler::assemble);
        assertTrue(ex.getMessage().contains("no open holdings"));
    }

    @Test
    void failsClosedWhenUnitsNegative() {
        LedgerCacheService cacheService = mock(LedgerCacheService.class);
        PortfolioValuationService valuationService = mock(PortfolioValuationService.class);
        EventStorePort eventStore = mock(EventStorePort.class);

        when(cacheService.getCachedState()).thenReturn(healthyState(List.of(sampleLot("LOT-BAD", new BigDecimal("-1.0000"))), true));
        when(eventStore.verifyLedgerIntegrity()).thenReturn(true);

        SnapshotAssembler assembler = new SnapshotAssembler(cacheService, valuationService, null, eventStore);
        IllegalStateException ex = assertThrows(IllegalStateException.class, assembler::assemble);
        assertTrue(ex.getMessage().contains("Negative units"));
    }

    @Test
    void failsClosedWhenHmacVerificationFails() {
        LedgerCacheService cacheService = mock(LedgerCacheService.class);
        PortfolioValuationService valuationService = mock(PortfolioValuationService.class);
        EventStorePort eventStore = mock(EventStorePort.class);

        when(cacheService.getCachedState()).thenReturn(healthyState(List.of(sampleLot("LOT-1", new BigDecimal("100.0000"))), true));
        when(eventStore.verifyLedgerIntegrity()).thenReturn(false);

        SnapshotAssembler assembler = new SnapshotAssembler(cacheService, valuationService, null, eventStore);
        IllegalStateException ex = assertThrows(IllegalStateException.class, assembler::assemble);
        assertTrue(ex.getMessage().contains("HMAC"));
    }
}
