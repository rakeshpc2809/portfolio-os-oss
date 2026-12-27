package com.portfolioos.core.reporting;

import com.portfolioos.core.model.TaxEvent;

import java.math.BigDecimal;
import java.time.Instant;
import java.time.LocalDate;
import java.util.Comparator;
import java.util.List;

public final class TransactionsCsvExporter {

    private static final String HEADER =
        "Event ID,Event Date,Event Type,Asset ID,Asset Name,ISIN,Folio No,Units,Unit Delta,Price Per Unit,Gross Amount,Source Document ID,Ingested At,Tx Fingerprint\n";

    private TransactionsCsvExporter() {
    }

    public static String generateTransactionsCsv(List<TaxEvent> events) {
        StringBuilder sb = new StringBuilder();
        sb.append(HEADER);

        if (events == null || events.isEmpty()) {
            return sb.toString();
        }

        List<TaxEvent> sorted = events.stream()
            .sorted(Comparator
                .comparing(TaxEvent::eventDate, Comparator.nullsLast(Comparator.naturalOrder()))
                .thenComparing(TaxEvent::ingestedAt, Comparator.nullsLast(Comparator.naturalOrder()))
                .thenComparing(TaxEvent::id, Comparator.nullsLast(Comparator.naturalOrder())))
            .toList();

        for (TaxEvent e : sorted) {
            sb.append(csvCell(e.id())).append(',')
              .append(csvCell(formatDate(e.eventDate()))).append(',')
              .append(csvCell(e.eventType() != null ? e.eventType().name() : "")).append(',')
              .append(csvCell(e.assetId())).append(',')
              .append(csvCell(e.assetName())).append(',')
              .append(csvCell(e.isin())).append(',')
              .append(csvCell(e.folioNo())).append(',')
              .append(formatDecimal(e.units())).append(',')
              .append(formatDecimal(e.units() != null && e.eventType() != null ? e.unitDelta() : null)).append(',')
              .append(formatDecimal(e.pricePerUnit())).append(',')
              .append(formatDecimal(e.grossAmount())).append(',')
              .append(csvCell(e.sourceDocumentId())).append(',')
              .append(csvCell(formatInstant(e.ingestedAt()))).append(',')
              .append(csvCell(e.txFingerprint())).append('\n');
        }

        return sb.toString();
    }

    private static String formatDate(LocalDate date) {
        return date != null ? date.toString() : "";
    }

    private static String formatInstant(Instant instant) {
        return instant != null ? instant.toString() : "";
    }

    private static String formatDecimal(BigDecimal value) {
        return value != null ? value.toPlainString() : "";
    }

    private static String csvCell(String value) {
        if (value == null) {
            return "";
        }
        String sanitized = value;
        if (!sanitized.isEmpty()) {
            char first = sanitized.charAt(0);
            if (first == '=' || first == '+' || first == '-' || first == '@') {
                sanitized = "'" + sanitized;
            }
        }
        boolean needsQuotes = sanitized.contains(",")
            || sanitized.contains("\"")
            || sanitized.contains("\n")
            || sanitized.contains("\r");
        if (!needsQuotes) {
            return sanitized;
        }
        return "\"" + sanitized.replace("\"", "\"\"") + "\"";
    }
}
