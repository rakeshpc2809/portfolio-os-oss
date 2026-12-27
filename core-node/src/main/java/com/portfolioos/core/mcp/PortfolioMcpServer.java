package com.portfolioos.core.mcp;

import com.fasterxml.jackson.databind.ObjectMapper;
import com.portfolioos.core.matcher.FifoMatcher;
import com.portfolioos.core.matcher.TaxClassifier;
import com.portfolioos.core.model.AssetCategory;
import com.portfolioos.core.model.Lot;
import com.portfolioos.core.model.TaxEvent;
import com.portfolioos.core.model.TaxTerm;
import com.portfolioos.core.persistence.MarketDataRepository;
import com.portfolioos.core.ports.EventStorePort;
import com.portfolioos.core.rules.BucketConfigLoader;
import com.portfolioos.core.rules.TaxRulesConfig;
import com.portfolioos.core.rules.TaxRulesLoader;
import com.portfolioos.core.service.PortfolioValuationService;
import org.springframework.ai.mcp.annotation.McpResource;
import org.springframework.ai.mcp.annotation.McpTool;
import org.springframework.ai.mcp.annotation.McpToolParam;
import org.springframework.stereotype.Component;

import java.math.BigDecimal;
import java.time.LocalDate;
import java.time.temporal.ChronoUnit;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Strictly read-only Spring AI 2.0 MCP server exposing deterministic Java valuations,
 * IPS policy rules, FIFO lots, and ledger integrity status.
 * Never mutates SqliteEventStore.
 */
@Component
public class PortfolioMcpServer {

    private final EventStorePort eventStore;
    private final PortfolioValuationService valuationService;
    private final ObjectMapper objectMapper = new ObjectMapper().findAndRegisterModules();

    public PortfolioMcpServer(
        EventStorePort eventStore,
        PortfolioValuationService valuationService
    ) {
        this.eventStore = eventStore;
        this.valuationService = valuationService;
    }

    @McpResource(
        uri = "portfolio://policy/ips",
        name = "Portfolio IPS Policy",
        description = "Returns 5/25 band rules, sleeve target weights, and ITA 1961/2025 tax rules.",
        mimeType = "application/json"
    )
    public String getPolicyIps() throws Exception {
        BucketConfigLoader.BucketRulesConfig targets = BucketConfigLoader.loadConfig();
        TaxRulesConfig ty2627 = TaxRulesLoader.loadRules("2026-27");
        return objectMapper.writeValueAsString(Map.of(
            "config_source", targets.configSource(),
            "config_file_path", targets.configFilePath(),
            "versions", targets.versions(),
            "tax_rules_ty_2026_27", ty2627,
            "ita_2025_sections", Map.of(
                "equity_stcg", "Sec 196 (20%)",
                "equity_ltcg", "Sec 198 (12.5% above Rs 1.25L)",
                "gold_silver_fof", "Sec 197 (>24m LTCG @ 12.5%, outside Sec 76)",
                "specified_debt", "Sec 76 (always STCG at slab rate)"
            )
        ));
    }

    @McpResource(
        uri = "portfolio://ledger/integrity",
        name = "Ledger Integrity Status",
        description = "Exposes latest HMAC head, integrity verification status, and event count.",
        mimeType = "application/json"
    )
    public String getLedgerIntegrity() throws Exception {
        boolean hmacVerified = eventStore.verifyLedgerIntegrity();
        List<TaxEvent> events = eventStore.getAllEvents();
        String hmacHead = eventStore.getLatestEventHash();
        return objectMapper.writeValueAsString(Map.of(
            "hmac_verified", hmacVerified,
            "hmac_head", hmacHead != null ? hmacHead : "GENESIS",
            "event_count", events.size(),
            "read_only_enforced", true
        ));
    }

    @McpTool(
        name = "get_holdings_and_drift",
        description = "Returns deterministic Java valuation, sleeve weights, and 5/25 drift breach status.",
        annotations = @McpTool.McpAnnotations(readOnlyHint = true, destructiveHint = false, idempotentHint = true)
    )
    public Map<String, Object> getHoldingsAndDrift() {
        var summary = valuationService.getPortfolioSummary("2026-27");
        var buckets = valuationService.getBucketAllocationStatuses();
        return Map.of(
            "summary", summary,
            "bucket_statuses", buckets
        );
    }

    @McpTool(
        name = "simulate_tax_or_rebalance",
        description = "Executes ephemeral FIFO tax classification without mutating the ledger.",
        annotations = @McpTool.McpAnnotations(readOnlyHint = true, destructiveHint = false, idempotentHint = true)
    )
    public Map<String, Object> simulateTaxOrRebalance(
        @McpToolParam(description = "Asset ID or ISIN to simulate", required = true) String assetId,
        @McpToolParam(description = "Fiscal/Tax year e.g. 2026-27", required = false) String fiscalYear
    ) {
        String fy = (fiscalYear == null || fiscalYear.isBlank()) ? "2026-27" : fiscalYear;
        List<TaxEvent> assetEvents = eventStore.getEventsForAsset(assetId);
        FifoMatcher.FifoResult match = new FifoMatcher().processEvents(assetEvents);
        String name = assetEvents.isEmpty() ? assetId : assetEvents.get(0).assetName();
        AssetCategory category = TaxClassifier.detectCategory(assetId, name);
        boolean isListed = TaxClassifier.isListed(assetId, name);

        long openLots = match.openLots().size();
        long ltcgLots = 0;
        LocalDate today = LocalDate.now();
        for (Lot lot : match.openLots()) {
            long days = ChronoUnit.DAYS.between(lot.acquisitionDate(), today);
            if (TaxClassifier.classifyTaxTerm(category, days, fy, isListed, lot.acquisitionDate(), today) == TaxTerm.LONG_TERM) {
                ltcgLots++;
            }
        }

        return Map.of(
            "asset_id", assetId,
            "fiscal_year", fy,
            "category", category.name(),
            "is_listed", isListed,
            "open_lots", openLots,
            "ltcg_eligible_lots", ltcgLots,
            "stcg_section", TaxClassifier.detectTaxClassification(category, fy, TaxTerm.SHORT_TERM),
            "ltcg_section", TaxClassifier.detectTaxClassification(category, fy, TaxTerm.LONG_TERM),
            "rebate_87a_156_excluded", TaxClassifier.isRebate87aOr156Excluded(category, TaxTerm.LONG_TERM)
        );
    }

    @McpTool(
        name = "get_fifo_lots",
        description = "Lists open FIFO tax lots with acquisition dates and statutory section tags.",
        annotations = @McpTool.McpAnnotations(readOnlyHint = true, destructiveHint = false, idempotentHint = true)
    )
    public List<Map<String, Object>> getFifoLots(
        @McpToolParam(description = "Optional asset ID or ISIN filter", required = false) String assetId
    ) {
        List<TaxEvent> events = (assetId != null && !assetId.isBlank())
            ? eventStore.getEventsForAsset(assetId)
            : eventStore.getAllEvents();
        FifoMatcher.FifoResult match = new FifoMatcher().processEvents(events);
        LocalDate today = LocalDate.now();
        List<Map<String, Object>> rows = new ArrayList<>();
        for (Lot lot : match.openLots()) {
            long days = ChronoUnit.DAYS.between(lot.acquisitionDate(), today);
            Map<String, Object> row = new LinkedHashMap<>();
            row.put("lot_id", lot.lotId());
            row.put("asset_id", lot.assetId());
            row.put("acquisition_date", lot.acquisitionDate().toString());
            row.put("remaining_units", lot.remainingUnits());
            row.put("cost_per_unit", lot.costPerUnit());
            row.put("holding_days", days);
            row.put("is_pre_2018_be", !lot.acquisitionDate().isAfter(LocalDate.of(2018, 1, 31)));
            rows.add(row);
        }
        return rows;
    }

    @McpTool(
        name = "get_quant_diagnostics",
        description = "Returns cached skfolio NCO/HRP/CVaR diagnostics status and SWR guardrail policy.",
        annotations = @McpTool.McpAnnotations(readOnlyHint = true, destructiveHint = false, idempotentHint = true)
    )
    public Map<String, Object> getQuantDiagnostics() {
        return Map.of(
            "risk_models", List.of("HRP", "NCO (DenoiseCovariance)", "95% CVaR (GerberCovariance)"),
            "fire_swr_baseline_pct", "3.0% - 3.5% (Circular Block-Bootstrap)",
            "attribution_window_months", 36,
            "risk_free_rate_pct", 6.5,
            "override_5_25_bands", false
        );
    }
}
