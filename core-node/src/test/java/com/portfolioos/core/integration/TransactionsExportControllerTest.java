package com.portfolioos.core.integration;

import org.junit.jupiter.api.Test;
import org.springframework.test.web.servlet.MvcResult;

import java.nio.charset.StandardCharsets;

import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.get;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.header;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

class TransactionsExportControllerTest extends BaseIntegrationTest {

    @Test
    void exportAllTransactionsCsvReturnsCsvWithAllSeededEvents() throws Exception {
        seedCanonicalPortfolioState();

        MvcResult result = mockMvc.perform(
                get("/api/v1/transactions/export")
                    .header("X-Api-Auth-Token", AUTH_TOKEN)
            )
            .andExpect(status().isOk())
            .andExpect(header().string("Content-Type", org.hamcrest.Matchers.containsString("text/csv")))
            .andExpect(header().string("Content-Disposition", org.hamcrest.Matchers.containsString("attachment; filename=\"portfolio_transactions_")))
            .andReturn();

        String csv = result.getResponse().getContentAsString(StandardCharsets.UTF_8);
        assertTrue(csv.startsWith("Event ID,Event Date,Event Type,Asset ID,Asset Name,ISIN,Folio No,Units,Unit Delta,Price Per Unit,Gross Amount,Source Document ID,Ingested At,Tx Fingerprint\n"));
        assertTrue(csv.contains("EV_CORE_1"));
        assertTrue(csv.contains("EV_SAT_1"));
        assertTrue(csv.contains("EV_GOLD_1"));
        assertTrue(csv.contains("EV_LIQ_1"));
        assertTrue(csv.contains("EV_LEGACY_1"));
    }

    @Test
    void exportAllTransactionsCsvAliasPathWorks() throws Exception {
        seedCanonicalPortfolioState();

        mockMvc.perform(
                get("/api/v1/reports/transactions/export")
                    .header("X-Api-Auth-Token", AUTH_TOKEN)
            )
            .andExpect(status().isOk())
            .andExpect(header().string("Content-Type", org.hamcrest.Matchers.containsString("text/csv")));
    }
}
