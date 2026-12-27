package com.portfolioos.core.controllers;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.portfolioos.core.ports.EventStorePort;
import com.portfolioos.core.service.PortfolioValuationService;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.*;

import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.time.Duration;
import java.util.*;

/**
 * Strictly read-only AI Portfolio Audit controller backed by NoLlama (OpenVINO Qwen3-8B-int4).
 * Passes deterministic Java DTOs to the local 8B model so the LLM never performs arithmetic,
 * strips reasoning traces before JSON parsing, and falls back deterministically if NoLlama is unavailable.
 */
@RestController
@RequestMapping("/api/v1/ai")
public class AiAuditController {

    private final EventStorePort eventStore;
    private final PortfolioValuationService valuationService;
    private final ObjectMapper objectMapper = new ObjectMapper().findAndRegisterModules();
    private final HttpClient httpClient = HttpClient.newBuilder()
        .connectTimeout(Duration.ofSeconds(3))
        .build();

    @Value("${ai.nollama.base-url:http://127.0.0.1:8000}")
    private String nollamaBaseUrl;

    public AiAuditController(
        EventStorePort eventStore,
        PortfolioValuationService valuationService
    ) {
        this.eventStore = eventStore;
        this.valuationService = valuationService;
    }

    @GetMapping("/status")
    public ResponseEntity<Map<String, Object>> getAiStatus() {
        String healthStatus = "OFFLINE";
        try {
            HttpRequest req = HttpRequest.newBuilder()
                .uri(URI.create(nollamaBaseUrl + "/health"))
                .timeout(Duration.ofSeconds(2))
                .GET()
                .build();
            HttpResponse<String> resp = httpClient.send(req, HttpResponse.BodyHandlers.ofString());
            if (resp.statusCode() == 200) {
                JsonNode node = objectMapper.readTree(resp.body());
                healthStatus = node.has("status") ? node.get("status").asText().toUpperCase() : "READY";
            } else {
                healthStatus = "LOADING";
            }
        } catch (Exception ignored) {
            healthStatus = "OFFLINE";
        }
        return ResponseEntity.ok(Map.of(
            "engine", "NoLlama (OpenVINO Qwen3-8B-int4)",
            "base_url", nollamaBaseUrl,
            "status", healthStatus,
            "read_only", true
        ));
    }

    @PostMapping("/audit")
    public ResponseEntity<Map<String, Object>> runAudit(@RequestBody(required = false) Map<String, Object> body) {
        String question = body != null && body.get("question") != null
            ? body.get("question").toString().trim()
            : "Summarize my current 5/25 drift, Sec 198 (112A) tax-harvesting status, and FIRE readiness.";

        var summary = valuationService.getPortfolioSummary("2026-27");
        var buckets = valuationService.getBucketAllocationStatuses();
        var fire = valuationService.getFireSummary();
        boolean hmacOk = eventStore.verifyLedgerIntegrity();

        List<Map<String, Object>> bucketDiagnoses = new ArrayList<>();
        for (var b : buckets) {
            String dir = b.driftPct() > 0.001 ? "OVERWEIGHT" : (b.driftPct() < -0.001 ? "UNDERWEIGHT" : "ON_TARGET");
            String band = b.isDrifted() ? "5/25 BAND BREACHED" : "WITHIN 5/25 BAND";
            String summaryLine = String.format("%s: %s (current %.2f%% vs target %.2f%%, drift %+.2f%%) -> %s",
                b.bucket(), dir, b.currentPct(), b.targetPct(), b.driftPct(), band);
            bucketDiagnoses.add(Map.of(
                "bucket", b.bucket(),
                "direction", dir,
                "band_status", band,
                "current_pct", b.currentPct(),
                "target_pct", b.targetPct(),
                "drift_pct", b.driftPct(),
                "diagnosis", summaryLine
            ));
        }

        Map<String, Object> groundedFacts = new LinkedHashMap<>();
        groundedFacts.put("hmac_verified", hmacOk);
        groundedFacts.put("net_worth_inr", summary.totalCurrentValue());
        groundedFacts.put("invested_inr", summary.totalInvested());
        groundedFacts.put("xirr_pct", summary.xirrPercentage());
        groundedFacts.put("fire_status", fire.status());
        groundedFacts.put("fire_required_inr", fire.requiredCorpus());
        groundedFacts.put("fire_projected_inr", fire.projectedCorpusAtTargetAge());
        groundedFacts.put("bucket_diagnoses", bucketDiagnoses);

        try {
            String factsJson = objectMapper.writeValueAsString(groundedFacts);
            String systemPrompt = """
                You are Portfolio OS Advisor (Indian Mutual Funds & ITA 2025).
                Use ONLY the exact numbers and OVERWEIGHT/UNDERWEIGHT/BREACHED labels from bucket_diagnoses below.
                Never flip OVERWEIGHT and UNDERWEIGHT, and never claim a WITHIN 5/25 BAND bucket breached 5/25.
                Respond ONLY with valid JSON matching this schema:
                {"headline":"string","drift_actions":["string"],"tax_actions":["string"],"risk_warnings":["string"]}
                /no_think
                """;
            String userPrompt = "Question: " + question + "\n\nGrounded Portfolio Facts:\n" + factsJson;

            Map<String, Object> payload = Map.of(
                "model", "qwen3-8b-int4",
                "messages", List.of(
                    Map.of("role", "system", "content", systemPrompt),
                    Map.of("role", "user", "content", userPrompt)
                ),
                "temperature", 0.1,
                "max_tokens", 512
            );

            HttpRequest req = HttpRequest.newBuilder()
                .uri(URI.create(nollamaBaseUrl + "/v1/chat/completions"))
                .timeout(Duration.ofSeconds(45))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(objectMapper.writeValueAsString(payload)))
                .build();

            HttpResponse<String> resp = httpClient.send(req, HttpResponse.BodyHandlers.ofString());
            if (resp.statusCode() == 200) {
                JsonNode root = objectMapper.readTree(resp.body());
                String content = root.path("choices").path(0).path("message").path("content").asText("");
                // Strip Qwen3 <think>...</think> blocks and markdown code fences if present
                String cleaned = content.replaceAll("(?s)<think>.*?</think>", "")
                    .replaceAll("(?s)^```json\\s*|```$", "")
                    .trim();
                int start = cleaned.indexOf('{');
                int end = cleaned.lastIndexOf('}');
                if (start >= 0 && end > start) {
                    @SuppressWarnings("unchecked")
                    Map<String, Object> parsedMap = objectMapper.readValue(cleaned.substring(start, end + 1), Map.class);
                    return ResponseEntity.ok(Map.of(
                        "engine", "NOLLAMA_QWEN3_8B_INT4",
                        "grounded", true,
                        "report", parsedMap,
                        "grounded_facts", groundedFacts
                    ));
                }
            }
        } catch (Exception ignored) {
            // Fall through to deterministic fallback
        }

        // Deterministic Java fallback if NoLlama is still loading or offline
        List<String> driftActions = new ArrayList<>();
        for (var b : buckets) {
            if (b.isDrifted()) {
                driftActions.add(b.bucket() + " breached 5/25 corridor (" + b.currentPct() + "% vs target " + b.targetPct() + "%).");
            }
        }
        if (driftActions.isEmpty()) {
            driftActions.add("All sleeves are within their 5/25 target corridors.");
        }

        Map<String, Object> fallbackReport = Map.of(
            "headline", "Deterministic Portfolio Audit (Net Worth ₹" + summary.totalCurrentValue() + ", XIRR " + summary.xirrPercentage() + "%)",
            "drift_actions", driftActions,
            "tax_actions", List.of("Review Sec 198 (112A) ₹1.25L LTCG headroom and Gold/Silver FoF 24-month LTCG threshold in Tax & Lots."),
            "risk_warnings", List.of("FIRE status: " + fire.status() + " (HMAC Verified: " + hmacOk + ").")
        );

        return ResponseEntity.ok(Map.of(
            "engine", "DETERMINISTIC_FALLBACK",
            "grounded", true,
            "report", fallbackReport,
            "grounded_facts", groundedFacts
        ));
    }
}
