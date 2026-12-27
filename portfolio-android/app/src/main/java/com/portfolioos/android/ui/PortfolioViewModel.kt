package com.portfolioos.android.ui

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import androidx.datastore.core.DataStore
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.portfolioos.android.crypto.VaultKeyManager
import com.portfolioos.android.data.db.BucketEntity
import com.portfolioos.android.data.db.HoldingEntity
import com.portfolioos.android.data.db.PortfolioDao
import com.portfolioos.android.data.db.RebalanceActionEntity
import com.portfolioos.android.data.db.SummaryEntity
import com.portfolioos.android.data.db.TaxLotEntity
import com.portfolioos.android.data.drive.GoogleDriveAuthManager
import com.portfolioos.android.data.prefs.SyncMetadataPrefs
import com.portfolioos.android.data.sync.SnapshotSyncEngine
import com.portfolioos.android.data.sync.SyncStatus
import dagger.hilt.android.lifecycle.HiltViewModel
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.collections.immutable.ImmutableList
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import javax.inject.Inject

data class PortfolioUiState(
    val summary: SummaryEntity? = null,
    val buckets: ImmutableList<BucketEntity> = persistentListOf(),
    val holdings: ImmutableList<HoldingEntity> = persistentListOf(),
    val taxLots: ImmutableList<TaxLotEntity> = persistentListOf(),
    val rebalanceActions: ImmutableList<RebalanceActionEntity> = persistentListOf(),
    val lastSyncedAtIso: String = "",
    val sourceGeneratedAtIso: String = "",
    val sourceLedgerHmac: String = "",
    val lastMd5: String = "",
    val sourceSchemaVersion: Int = 0,
    val connectedAccountEmail: String = "",
    val isVaultConfigured: Boolean = false,
    val biometricLockEnabled: Boolean = false,
    val isOnline: Boolean = true,
    val syncInProgress: Boolean = false,
    val syncMessage: String? = null,
    val pendingAuthIntent: PendingIntent? = null
)

@HiltViewModel
class PortfolioViewModel @Inject constructor(
    @ApplicationContext private val context: Context,
    dao: PortfolioDao,
    private val dataStore: DataStore<SyncMetadataPrefs>,
    private val vaultKeyManager: VaultKeyManager,
    private val authManager: GoogleDriveAuthManager,
    private val syncEngine: SnapshotSyncEngine
) : ViewModel() {

    private val isOnlineFlow = MutableStateFlow(checkCurrentConnectivity())
    private val syncProgressFlow = MutableStateFlow(false)
    private val syncMessageFlow = MutableStateFlow<String?>(null)
    private val pendingAuthFlow = MutableStateFlow<PendingIntent?>(null)

    private val connectivityCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            isOnlineFlow.value = true
        }

        override fun onLost(network: Network) {
            isOnlineFlow.value = checkCurrentConnectivity()
        }
    }

    init {
        registerConnectivityCallback()
    }

    private val dbFlow = combine(
        dao.observeSummary(),
        dao.observeBuckets(),
        dao.observeHoldings(),
        dao.observeTaxLots(),
        dao.observeRebalanceActions()
    ) { summary, buckets, holdings, taxLots, actions ->
        DbSnapshotData(
            summary = summary,
            buckets = buckets.toImmutableList(),
            holdings = holdings.toImmutableList(),
            taxLots = taxLots.toImmutableList(),
            actions = actions.toImmutableList()
        )
    }

    private val syncControlFlow = combine(
        isOnlineFlow,
        syncProgressFlow,
        syncMessageFlow,
        pendingAuthFlow
    ) { online, inProgress, msg, pendingIntent ->
        SyncControlData(online, inProgress, msg, pendingIntent)
    }

    val uiState: StateFlow<PortfolioUiState> = combine(
        dbFlow,
        dataStore.data,
        vaultKeyManager.isVaultConfigured,
        syncControlFlow
    ) { db, prefs, vaultConfigured, ctrl ->
        PortfolioUiState(
            summary = db.summary,
            buckets = db.buckets,
            holdings = db.holdings,
            taxLots = db.taxLots,
            rebalanceActions = db.actions,
            lastSyncedAtIso = prefs.lastSyncedAtIso,
            sourceGeneratedAtIso = prefs.sourceGeneratedAtIso,
            sourceLedgerHmac = prefs.sourceLedgerHmac,
            lastMd5 = prefs.lastMd5,
            sourceSchemaVersion = prefs.sourceSchemaVersion,
            connectedAccountEmail = prefs.connectedAccountEmail,
            isVaultConfigured = vaultConfigured,
            biometricLockEnabled = prefs.biometricLockEnabled,
            isOnline = ctrl.isOnline,
            syncInProgress = ctrl.syncInProgress,
            syncMessage = ctrl.syncMessage,
            pendingAuthIntent = ctrl.pendingAuthIntent
        )
    }.stateIn(
        scope = viewModelScope,
        started = SharingStarted.WhileSubscribed(5_000),
        initialValue = PortfolioUiState()
    )

    fun syncNow(force: Boolean = true) {
        viewModelScope.launch {
            syncProgressFlow.value = true
            syncMessageFlow.value = null
            when (val status = syncEngine.sync(force = force)) {
                is SyncStatus.UpToDate -> syncMessageFlow.value = "Snapshot already up to date"
                is SyncStatus.Synced -> syncMessageFlow.value = "Synced ${status.holdingsCount} holdings"
                is SyncStatus.NeedsResolution -> pendingAuthFlow.value = status.pendingIntent
                is SyncStatus.Error -> syncMessageFlow.value = status.message
            }
            syncProgressFlow.value = false
        }
    }

    fun onAuthResolutionResult(data: Intent?) {
        pendingAuthFlow.value = null
        val token = authManager.extractTokenFromResolutionIntent(data)
        if (token == null) {
            syncMessageFlow.value = "Google Drive authorization cancelled"
            return
        }
        viewModelScope.launch {
            syncProgressFlow.value = true
            when (val status = syncEngine.syncWithAccessToken(token, force = true)) {
                is SyncStatus.UpToDate -> syncMessageFlow.value = "Snapshot already up to date"
                is SyncStatus.Synced -> syncMessageFlow.value = "Synced ${status.holdingsCount} holdings"
                is SyncStatus.NeedsResolution -> pendingAuthFlow.value = status.pendingIntent
                is SyncStatus.Error -> syncMessageFlow.value = status.message
            }
            syncProgressFlow.value = false
        }
    }

    fun importLocalFile(uri: Uri) {
        viewModelScope.launch {
            syncProgressFlow.value = true
            syncMessageFlow.value = null
            when (val status = syncEngine.importLocalFile(uri)) {
                is SyncStatus.Synced -> syncMessageFlow.value = "Imported ${status.holdingsCount} holdings from file"
                is SyncStatus.Error -> syncMessageFlow.value = status.message
                else -> Unit
            }
            syncProgressFlow.value = false
        }
    }

    fun configurePassphrase(passphrase: String) {
        viewModelScope.launch {
            try {
                vaultKeyManager.configurePassphrase(passphrase)
                syncMessageFlow.value = "Vault key configured"
            } catch (e: Exception) {
                syncMessageFlow.value = e.message ?: "Failed to configure vault key"
            }
        }
    }

    fun setConnectedAccountEmail(email: String) {
        viewModelScope.launch {
            authManager.setConnectedAccountEmail(email.trim())
            syncMessageFlow.value = "Account updated"
        }
    }

    fun disconnectAccount() {
        viewModelScope.launch {
            authManager.disconnectAccount()
            syncMessageFlow.value = "Google account disconnected"
        }
    }

    fun setBiometricLockEnabled(enabled: Boolean) {
        viewModelScope.launch {
            dataStore.updateData { it.toBuilder().setBiometricLockEnabled(enabled).build() }
        }
    }

    fun consumePendingAuthIntent() {
        pendingAuthFlow.value = null
    }

    private fun checkCurrentConnectivity(): Boolean {
        return try {
            val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                ?: return true
            val network = cm.activeNetwork ?: return false
            val caps = cm.getNetworkCapabilities(network) ?: return false
            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        } catch (_: Exception) {
            true
        }
    }

    private fun registerConnectivityCallback() {
        try {
            val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            cm?.registerDefaultNetworkCallback(connectivityCallback)
        } catch (_: Exception) {
            // Ignore in unit test environments
        }
    }

    override fun onCleared() {
        super.onCleared()
        try {
            val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            cm?.unregisterNetworkCallback(connectivityCallback)
        } catch (_: Exception) {
        }
    }

    private data class DbSnapshotData(
        val summary: SummaryEntity?,
        val buckets: ImmutableList<BucketEntity>,
        val holdings: ImmutableList<HoldingEntity>,
        val taxLots: ImmutableList<TaxLotEntity>,
        val actions: ImmutableList<RebalanceActionEntity>
    )

    private data class SyncControlData(
        val isOnline: Boolean,
        val syncInProgress: Boolean,
        val syncMessage: String?,
        val pendingAuthIntent: PendingIntent?
    )
}
