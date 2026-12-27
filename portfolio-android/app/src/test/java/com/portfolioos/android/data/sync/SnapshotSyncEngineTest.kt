package com.portfolioos.android.data.sync

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.core.DataStoreFactory
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import com.portfolioos.android.crypto.PosyncUnpacker
import com.portfolioos.android.crypto.VaultKeyManager
import com.portfolioos.android.data.db.HoldingEntity
import com.portfolioos.android.data.db.PortfolioDatabase
import com.portfolioos.android.data.db.SummaryEntity
import com.portfolioos.android.data.drive.DriveAppDataClient
import com.portfolioos.android.data.drive.GoogleDriveAuthManager
import com.portfolioos.android.data.prefs.SyncMetadataPrefs
import com.portfolioos.android.data.prefs.SyncMetadataPrefsSerializer
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.plugins.contentnegotiation.ContentNegotiation
import io.ktor.http.ContentType
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import io.ktor.serialization.kotlinx.json.json
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

@RunWith(RobolectricTestRunner::class)
class SnapshotSyncEngineTest {

    private lateinit var context: Context
    private lateinit var db: PortfolioDatabase
    private lateinit var dataStore: DataStore<SyncMetadataPrefs>
    private lateinit var tempFile: File

    @Before
    fun setup() {
        context = ApplicationProvider.getApplicationContext()
        db = Room.inMemoryDatabaseBuilder(context, PortfolioDatabase::class.java)
            .allowMainThreadQueries()
            .build()
        tempFile = File.createTempFile("prefs_test_", ".pb")
        dataStore = DataStoreFactory.create(
            serializer = SyncMetadataPrefsSerializer,
            produceFile = { tempFile }
        )
    }

    @After
    fun teardown() {
        db.close()
        tempFile.delete()
    }

    @Test
    fun `corrupted posync payload preserves existing Room snapshot without mutation`() = runTest {
        val dao = db.portfolioDao()
        val existingSummary = SummaryEntity(
            id = 1,
            schemaVersion = 1,
            generatedAtIso = "2026-12-01T00:00:00Z",
            sourceLedgerHmac = "prior-hmac",
            totalInvestedInr = "500000.00",
            currentValueInr = "600000.00",
            absoluteReturnInr = "100000.00",
            xirrPct = "11.50",
            athCorpusInr = "610000.00",
            drawdownFromAthPct = "-1.64",
            driftStatus = "NOMINAL",
            financialYear = "FY2026-27",
            realizedLtcg112aInr = "0.00",
            exemptionLimit112aInr = "125000.00",
            remainingExemptionInr = "125000.00",
            realizedStcg111aInr = "0.00",
            harvestableLtcgInr = "0.00",
            harvestableLossInr = "0.00"
        )
        val existingHolding = HoldingEntity(
            isin = "INF879O01027",
            schemeName = "Existing Fund",
            bucketId = "EQUITY_CORE",
            assetClass = "EQUITY",
            units = "5000.0000",
            avgNav = "100.0000",
            latestNav = "120.0000",
            navDate = "2026-12-01",
            investedInr = "500000.00",
            currentValueInr = "600000.00",
            unrealizedGainInr = "100000.00",
            xirrPct = "11.50",
            isLegacyExit = false
        )
        dao.atomicReplaceSnapshot(existingSummary, emptyList(), listOf(existingHolding), emptyList(), emptyList())

        val mockEngine = MockEngine { request ->
            val path = request.url.encodedPath
            if (path.endsWith("/files")) {
                respond(
                    content = """{"files":[{"id":"file-1","modifiedTime":"2026-12-07T18:00:00Z","md5Checksum":"abc123","size":"64"}]}""",
                    status = HttpStatusCode.OK,
                    headers = headersOf(HttpHeaders.ContentType, ContentType.Application.Json.toString())
                )
            } else {
                respond(
                    content = ByteArray(64) { 0x42 }, // Corrupted non-POSYNC bytes
                    status = HttpStatusCode.OK,
                    headers = headersOf(HttpHeaders.ContentType, ContentType.Application.OctetStream.toString())
                )
            }
        }

        val httpClient = HttpClient(mockEngine) {
            install(ContentNegotiation) {
                json(Json { ignoreUnknownKeys = true })
            }
        }
        val driveClient = DriveAppDataClient(httpClient)
        val authManager = GoogleDriveAuthManager(context, dataStore)
        val vaultKeyManager = VaultKeyManager(dataStore)
        val engine = SnapshotSyncEngine(context, authManager, driveClient, vaultKeyManager, dao, dataStore)

        val status = engine.syncWithAccessToken("fake-token", force = true)
        assertTrue(status is SyncStatus.Error)

        // Prior Room rows must remain completely intact
        val afterSummary = dao.observeSummary().first()
        val afterHoldings = dao.observeHoldings().first()
        assertEquals("prior-hmac", afterSummary?.sourceLedgerHmac)
        assertEquals("600000.00", afterSummary?.currentValueInr)
        assertEquals(1, afterHoldings.size)
        assertEquals("Existing Fund", afterHoldings[0].schemeName)
    }
}
