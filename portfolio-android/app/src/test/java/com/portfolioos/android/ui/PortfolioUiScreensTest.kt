package com.portfolioos.android.ui

import android.content.Context
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import com.portfolioos.android.data.db.BucketEntity
import com.portfolioos.android.data.db.HoldingEntity
import com.portfolioos.android.data.db.PortfolioDatabase
import com.portfolioos.android.data.db.RebalanceActionEntity
import com.portfolioos.android.data.db.SummaryEntity
import com.portfolioos.android.data.db.TaxLotEntity
import com.portfolioos.android.ui.theme.PortfolioOsTheme
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.time.Instant

@RunWith(RobolectricTestRunner::class)
class PortfolioUiScreensTest {

    @get:Rule
    val composeRule = createComposeRule()

    private lateinit var db: PortfolioDatabase

    @Before
    fun setup() {
        val context: Context = ApplicationProvider.getApplicationContext()
        db = Room.inMemoryDatabaseBuilder(context, PortfolioDatabase::class.java)
            .allowMainThreadQueries()
            .build()

        runBlocking {
            db.portfolioDao().atomicReplaceSnapshot(
                summary = SummaryEntity(
                    id = 1,
                    schemaVersion = 1,
                    generatedAtIso = "2026-12-07T18:00:00Z",
                    sourceLedgerHmac = "abcdef0123456789",
                    totalInvestedInr = "1000000.00",
                    currentValueInr = "1250000.00",
                    absoluteReturnInr = "250000.00",
                    xirrPct = "14.25",
                    athCorpusInr = "1275000.00",
                    drawdownFromAthPct = "-1.96",
                    driftStatus = "NOMINAL",
                    financialYear = "FY2026-27",
                    realizedLtcg112aInr = "25000.00",
                    exemptionLimit112aInr = "125000.00",
                    remainingExemptionInr = "100000.00",
                    realizedStcg111aInr = "0.00",
                    harvestableLtcgInr = "100000.00",
                    harvestableLossInr = "0.00"
                ),
                buckets = listOf(
                    BucketEntity(
                        bucketId = "EQUITY_CORE",
                        displayName = "Equity Core",
                        targetPct = "65.00",
                        actualPct = "64.00",
                        bandLowPct = "58.00",
                        bandHighPct = "72.00",
                        driftInr = "-12500.00",
                        breached = false
                    )
                ),
                holdings = listOf(
                    HoldingEntity(
                        isin = "INF879O01027",
                        schemeName = "Parag Parikh Flexi Cap Fund Direct Growth",
                        bucketId = "EQUITY_CORE",
                        assetClass = "EQUITY",
                        units = "10000.1234",
                        avgNav = "80.0000",
                        latestNav = "90.0000",
                        navDate = "2026-12-06",
                        investedInr = "800009.87",
                        currentValueInr = "900011.11",
                        unrealizedGainInr = "100001.24",
                        xirrPct = "15.10",
                        isLegacyExit = false
                    )
                ),
                taxLots = listOf(
                    TaxLotEntity(
                        lotId = "LOT-001",
                        isin = "INF879O01027",
                        schemeName = "Parag Parikh Flexi Cap Fund Direct Growth",
                        purchaseDate = "2024-01-15",
                        units = "10000.1234",
                        costPerUnit = "80.0000",
                        effectiveCostPerUnit = "80.0000",
                        currentValueInr = "900011.11",
                        unrealizedGainInr = "100001.24",
                        taxBucket = "LTCG_112A",
                        daysToLtcg = 0
                    )
                ),
                actions = listOf(
                    RebalanceActionEntity(
                        isin = "INF879O01027",
                        schemeName = "Parag Parikh Flexi Cap Fund Direct Growth",
                        actionType = "BUY_SIP_TOPUP",
                        amountInr = "12500.00",
                        reason = "Top-up Core Equity toward 65% target"
                    )
                )
            )
        }
    }

    @After
    fun teardown() {
        db.close()
    }

    @Test
    fun allFourScreensRenderOfflineFromSeededRoomData() {
        val dao = db.portfolioDao()
        val offlineState = runBlocking {
            PortfolioUiState(
                summary = dao.observeSummary().first(),
                buckets = dao.observeBuckets().first().toImmutableList(),
                holdings = dao.observeHoldings().first().toImmutableList(),
                taxLots = dao.observeTaxLots().first().toImmutableList(),
                rebalanceActions = dao.observeRebalanceActions().first().toImmutableList(),
                lastSyncedAtIso = Instant.now().minusSeconds(150).toString(),
                sourceGeneratedAtIso = "2026-12-07T18:00:00Z",
                sourceLedgerHmac = "abcdef0123456789",
                lastMd5 = "deadbeef",
                sourceSchemaVersion = 1,
                isVaultConfigured = true,
                isOnline = false
            )
        }

        composeRule.setContent {
            PortfolioOsTheme {
                PortfolioOsRoot(
                    state = offlineState,
                    onSyncNow = {},
                    onImportUri = {},
                    onConfigurePassphrase = {},
                    onSetAccountEmail = {},
                    onDisconnectAccount = {},
                    onToggleBiometric = {}
                )
            }
        }

        // Offline indicator is displayed
        composeRule.onNodeWithText("Offline · Cached 2m ago").assertIsDisplayed()

        // 1. Cockpit screen
        composeRule.onNodeWithText("₹12,50,000").assertIsDisplayed()
        composeRule.onNode(hasScrollAction()).performScrollToNode(hasText("PORTFOLIO NOMINAL"))
        composeRule.onNodeWithText("PORTFOLIO NOMINAL").assertIsDisplayed()
        composeRule.onNode(hasScrollAction()).performScrollToNode(hasText("BUY_SIP_TOPUP"))
        composeRule.onNodeWithText("BUY_SIP_TOPUP").assertIsDisplayed()

        // 2. Buckets screen
        composeRule.onNodeWithText("Buckets").performClick()
        composeRule.onNodeWithText("Equity Core").assertIsDisplayed()

        // 3. Tax & Lots screen
        composeRule.onNodeWithText("Tax & Lots").performClick()
        composeRule.onNodeWithText("FY2026-27 · SEC 112A EXEMPTION").assertIsDisplayed()
        composeRule.onAllNodes(hasScrollAction()).onFirst().performScrollToNode(hasText("LTCG_112A"))
        composeRule.onNodeWithText("LTCG_112A").assertIsDisplayed()

        // 4. Vault screen
        composeRule.onNodeWithText("Vault").performClick()
        composeRule.onNode(hasScrollAction()).performScrollToNode(hasText("SNAPSHOT PROVENANCE"))
        composeRule.onNodeWithText("SNAPSHOT PROVENANCE").assertIsDisplayed()
        composeRule.onNode(hasScrollAction()).performScrollToNode(hasText("v1"))
        composeRule.onNodeWithText("v1").assertIsDisplayed()
    }
}
