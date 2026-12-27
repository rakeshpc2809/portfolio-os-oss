package com.portfolioos.core.reporting;

import com.portfolioos.core.model.EventType;
import com.portfolioos.core.model.TaxEvent;
import org.junit.jupiter.api.DisplayName;
import org.junit.jupiter.api.Test;

import java.math.BigDecimal;
import java.time.Instant;
import java.time.LocalDate;
import java.util.List;

import static org.junit.jupiter.api.Assertions.*;

class TransactionsCsvExporterTest {

    @Test
    @DisplayName("Empty or null event list produces header-only CSV")
    void testEmptyEventsProducesHeaderOnly() {
        String csvEmpty = TransactionsCsvExporter.generateTransactionsCsv(List.of());
        String csvNull = TransactionsCsvExporter.generateTransactionsCsv(null);

        assertEquals(csvEmpty, csvNull);
        String[] lines = csvEmpty.split("\n");
        assertEquals(1, lines.length);
        assertTrue(lines[0].startsWith("Event ID,Event Date,Event Type,Asset ID,Asset Name,ISIN,Folio No,Units,Unit Delta,Price Per Unit,Gross Amount"));
    }

    @Test
    @DisplayName("Transactions are sorted chronologically, unitDelta is signed, and CSV special characters/formulas are escaped")
    void testCsvSortingEscapingAndUnitDelta() {
        TaxEvent disposal = new TaxEvent(
            "EV_2",
            "INF109KC12U0",
            "=EVIL_FORMULA",
            "INF109KC12U0",
            "FOLIO-1",
            EventType.DISPOSAL,
            LocalDate.of(2025, 4, 15),
            new BigDecimal("10.5000"),
            new BigDecimal("120.00"),
            new BigDecimal("1260.00"),
            "DOC_2",
            Instant.parse("2025-04-15T10:00:00Z"),
            "fp-2"
        );

        TaxEvent acquisition = new TaxEvent(
            "EV_1",
            "INF247L01BM8",
            "Parag Parikh \"Flexi\" Cap, Direct",
            "INF247L01BM8",
            null,
            EventType.SIP_INSTALMENT,
            LocalDate.of(2024, 1, 10),
            new BigDecimal("25.0000"),
            new BigDecimal("80.00"),
            new BigDecimal("2000.00"),
            "DOC_1",
            Instant.parse("2024-01-10T09:00:00Z"),
            "fp-1"
        );

        String csv = TransactionsCsvExporter.generateTransactionsCsv(List.of(disposal, acquisition));
        String[] lines = csv.trim().split("\n");
        assertEquals(3, lines.length);

        // First data row should be the 2024 acquisition
        assertTrue(lines[1].startsWith("EV_1,2024-01-10,SIP_INSTALMENT,INF247L01BM8,\"Parag Parikh \"\"Flexi\"\" Cap, Direct\",INF247L01BM8,,25.0000,25.0000,80.00,2000.00,DOC_1,"));
        // Second data row should be the 2025 disposal with negative unitDelta and sanitized formula
        assertTrue(lines[2].startsWith("EV_2,2025-04-15,DISPOSAL,INF109KC12U0,'=EVIL_FORMULA,INF109KC12U0,FOLIO-1,10.5000,-10.5000,120.00,1260.00,DOC_2,"));
    }
}
