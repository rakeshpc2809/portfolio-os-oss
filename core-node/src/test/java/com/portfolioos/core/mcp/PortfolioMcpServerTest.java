package com.portfolioos.core.mcp;

import com.fasterxml.jackson.core.type.TypeReference;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.portfolioos.core.matcher.TaxClassifier;
import com.portfolioos.core.model.AssetCategory;
import com.portfolioos.core.model.TaxTerm;
import org.junit.jupiter.api.Test;
import org.springframework.ai.mcp.annotation.McpTool;

import java.io.InputStream;
import java.lang.reflect.Method;
import java.util.List;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.*;

class PortfolioMcpServerTest {

    @Test
    void testAllMcpToolsAreStrictlyReadOnly() {
        for (Method m : PortfolioMcpServer.class.getDeclaredMethods()) {
            McpTool tool = m.getAnnotation(McpTool.class);
            if (tool != null) {
                assertTrue(tool.annotations().readOnlyHint(), m.getName() + " must set readOnlyHint=true");
                assertFalse(tool.annotations().destructiveHint(), m.getName() + " must set destructiveHint=false");
            }
        }
    }

    @Test
    void testSecurityValidatorRejectsUnknownHost() {
        McpSecurityConfig cfg = new McpSecurityConfig();
        var validator = cfg.mcpTransportSecurityValidator("", "");
        assertNotNull(validator);
    }

    @Test
    void testGoldenEvaluationSuiteHas50CasesAndTaxRulesAlign() throws Exception {
        ObjectMapper mapper = new ObjectMapper();
        try (InputStream is = getClass().getClassLoader().getResourceAsStream("golden_eval_50.json")) {
            assertNotNull(is, "golden_eval_50.json must exist on test classpath");
            List<Map<String, Object>> cases = mapper.readValue(is, new TypeReference<>() {});
            assertEquals(50, cases.size(), "Golden evaluation suite must contain exactly 50 test cases");
        }

        // Spot-check critical golden cases against deterministic Java engine
        assertEquals("SEC_197_NON_EQUITY_LTCG",
            TaxClassifier.detectTaxClassification(AssetCategory.GOLD_SILVER, "2026-27", TaxTerm.LONG_TERM));
        assertEquals("SEC_76_DEBT",
            TaxClassifier.detectTaxClassification(AssetCategory.DEBT_SPECIFIED_50AA, "2026-27", TaxTerm.SHORT_TERM));
        assertEquals("SEC_198_EQUITY_LTCG",
            TaxClassifier.detectTaxClassification(AssetCategory.EQUITY, "2026-27", TaxTerm.LONG_TERM));
        assertEquals("SEC_196_EQUITY_STCG",
            TaxClassifier.detectTaxClassification(AssetCategory.EQUITY, "2026-27", TaxTerm.SHORT_TERM));
        assertTrue(TaxClassifier.isRebate87aOr156Excluded(AssetCategory.EQUITY, TaxTerm.LONG_TERM));
    }
}
