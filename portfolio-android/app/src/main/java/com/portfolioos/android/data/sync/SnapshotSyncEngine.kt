package com.portfolioos.android.data.sync

import android.app.PendingIntent
import android.content.Context
import android.net.Uri
import androidx.datastore.core.DataStore
import com.portfolioos.android.crypto.VaultKeyManager
import com.portfolioos.android.data.db.BucketEntity
import com.portfolioos.android.data.db.HoldingEntity
import com.portfolioos.android.data.db.PortfolioDao
import com.portfolioos.android.data.db.RebalanceActionEntity
import com.portfolioos.android.data.db.SummaryEntity
import com.portfolioos.android.data.db.TaxLotEntity
import com.portfolioos.android.data.drive.DriveAppDataClient
import com.portfolioos.android.data.drive.DriveAuthState
import com.portfolioos.android.data.drive.GoogleDriveAuthManager
import com.portfolioos.android.data.prefs.SyncMetadataPrefs
import com.portfolioos.sync.v1.PortfolioSnapshot
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.first
import java.time.Instant
import javax.inject.Inject
import javax.inject.Singleton

sealed interface SyncStatus {
    data object UpToDate : SyncStatus
    data class Synced(val generatedAtIso: String, val holdingsCount: Int) : SyncStatus
    data class NeedsResolution(val pendingIntent: PendingIntent) : SyncStatus
    data class Error(val message: String) : SyncStatus
}

@Singleton
class SnapshotSyncEngine @Inject constructor(
    @ApplicationContext private val context: Context,
    private val authManager: GoogleDriveAuthManager,
    private val driveClient: DriveAppDataClient,
    private val vaultKeyManager: VaultKeyManager,
    private val dao: PortfolioDao,
    private val dataStore: DataStore<SyncMetadataPrefs>
) {

    suspend fun sync(force: Boolean = false): SyncStatus {
        return when (val auth = authManager.requestAccessToken()) {
            is DriveAuthState.NeedsResolution -> SyncStatus.NeedsResolution(auth.pendingIntent)
            is DriveAuthState.Failed -> SyncStatus.Error(auth.reason)
            is DriveAuthState.Authorized -> syncWithAccessToken(auth.accessToken, force)
        }
    }

    suspend fun syncWithAccessToken(accessToken: String, force: Boolean = false): SyncStatus {
        return try {
            val metadata = driveClient.findLatestSnapshotMetadata(accessToken)
                ?: return SyncStatus.Error("No portfolio_latest.posync found in Google Drive appDataFolder")

            val prefs = dataStore.data.first()
            if (!force &&
                metadata.md5Checksum.isNotBlank() &&
                metadata.md5Checksum == prefs.lastMd5 &&
                metadata.modifiedTime == prefs.lastModifiedTime
            ) {
                return SyncStatus.UpToDate
            }

            val encryptedBytes = driveClient.downloadFileBytes(accessToken, metadata.id)
            val snapshot = decryptAndValidate(encryptedBytes)
            persistSnapshotAtomically(
                snapshot = snapshot,
                md5 = metadata.md5Checksum,
                modifiedTime = metadata.modifiedTime
            )
            SyncStatus.Synced(snapshot.generatedAtIso, snapshot.holdingsCount)
        } catch (e: Exception) {
            SyncStatus.Error(e.message ?: "Snapshot sync failed")
        }
    }

    suspend fun importLocalFile(uri: Uri): SyncStatus {
        return try {
            val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                ?: return SyncStatus.Error("Unable to open selected .posync file")
            val snapshot = decryptAndValidate(bytes)
            persistSnapshotAtomically(
                snapshot = snapshot,
                md5 = "local-import",
                modifiedTime = ""
            )
            SyncStatus.Synced(snapshot.generatedAtIso, snapshot.holdingsCount)
        } catch (e: Exception) {
            SyncStatus.Error(e.message ?: "Local .posync import failed")
        }
    }

    private suspend fun decryptAndValidate(encryptedBytes: ByteArray): PortfolioSnapshot {
        val snapshot = vaultKeyManager.unpackSnapshot(encryptedBytes)
        require(snapshot.schemaVersion == 1) {
            "Unsupported snapshot schema_version: ${snapshot.schemaVersion}"
        }
        require(snapshot.holdingsCount > 0) {
            "Fail-closed: Snapshot contains zero holdings"
        }
        return snapshot
    }

    private suspend fun persistSnapshotAtomically(
        snapshot: PortfolioSnapshot,
        md5: String,
        modifiedTime: String
    ) {
        val summary = SummaryEntity(
            id = 1,
            schemaVersion = snapshot.schemaVersion,
            generatedAtIso = snapshot.generatedAtIso,
            sourceLedgerHmac = snapshot.sourceLedgerHmac,
            totalInvestedInr = snapshot.summary.totalInvestedInr,
            currentValueInr = snapshot.summary.currentValueInr,
            absoluteReturnInr = snapshot.summary.absoluteReturnInr,
            xirrPct = snapshot.summary.xirrPct,
            athCorpusInr = snapshot.summary.athCorpusInr,
            drawdownFromAthPct = snapshot.summary.drawdownFromAthPct,
            driftStatus = snapshot.summary.driftStatus,
            financialYear = snapshot.taxSummary.financialYear,
            realizedLtcg112aInr = snapshot.taxSummary.realizedLtcg112AInr,
            exemptionLimit112aInr = snapshot.taxSummary.exemptionLimit112AInr,
            remainingExemptionInr = snapshot.taxSummary.remainingExemptionInr,
            realizedStcg111aInr = snapshot.taxSummary.realizedStcg111AInr,
            harvestableLtcgInr = snapshot.taxSummary.harvestableLtcgInr,
            harvestableLossInr = snapshot.taxSummary.harvestableLossInr
        )
        val buckets = snapshot.bucketsList.map { b ->
            BucketEntity(
                bucketId = b.bucketId,
                displayName = b.displayName,
                targetPct = b.targetPct,
                actualPct = b.actualPct,
                bandLowPct = b.bandLowPct,
                bandHighPct = b.bandHighPct,
                driftInr = b.driftInr,
                breached = b.breached
            )
        }
        val holdings = snapshot.holdingsList.map { h ->
            HoldingEntity(
                isin = h.isin,
                schemeName = h.schemeName,
                bucketId = h.bucketId,
                assetClass = h.assetClass,
                units = h.units,
                avgNav = h.avgNav,
                latestNav = h.latestNav,
                navDate = h.navDate,
                investedInr = h.investedInr,
                currentValueInr = h.currentValueInr,
                unrealizedGainInr = h.unrealizedGainInr,
                xirrPct = h.xirrPct,
                isLegacyExit = h.isLegacyExit
            )
        }
        val taxLots = snapshot.taxLotsList.map { l ->
            TaxLotEntity(
                lotId = l.lotId,
                isin = l.isin,
                schemeName = l.schemeName,
                purchaseDate = l.purchaseDate,
                units = l.units,
                costPerUnit = l.costPerUnit,
                effectiveCostPerUnit = l.effectiveCostPerUnit,
                currentValueInr = l.currentValueInr,
                unrealizedGainInr = l.unrealizedGainInr,
                taxBucket = l.taxBucket,
                daysToLtcg = l.daysToLtcg
            )
        }
        val actions = snapshot.rebalanceActionsList.map { a ->
            RebalanceActionEntity(
                isin = a.isin,
                schemeName = a.schemeName,
                actionType = a.actionType,
                amountInr = a.amountInr,
                reason = a.reason
            )
        }

        dao.atomicReplaceSnapshot(summary, buckets, holdings, taxLots, actions)

        dataStore.updateData { prefs ->
            prefs.toBuilder()
                .setLastSyncedAtIso(Instant.now().toString())
                .setLastMd5(md5)
                .setLastModifiedTime(modifiedTime)
                .setSourceGeneratedAtIso(snapshot.generatedAtIso)
                .setSourceLedgerHmac(snapshot.sourceLedgerHmac)
                .setSourceSchemaVersion(snapshot.schemaVersion)
                .build()
        }
    }
}
