package com.portfolioos.android.data.drive

import android.accounts.Account
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.datastore.core.DataStore
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.Scope
import com.portfolioos.android.data.prefs.SyncMetadataPrefs
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.suspendCancellableCoroutine
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

sealed interface DriveAuthState {
    data class Authorized(val accessToken: String) : DriveAuthState
    data class NeedsResolution(val pendingIntent: PendingIntent) : DriveAuthState
    data class Failed(val reason: String) : DriveAuthState
}

@Singleton
class GoogleDriveAuthManager @Inject constructor(
    @ApplicationContext private val context: Context,
    private val dataStore: DataStore<SyncMetadataPrefs>
) {
    companion object {
        const val DRIVE_APPDATA_SCOPE = "https://www.googleapis.com/auth/drive.appdata"
    }

    val connectedAccountEmail: Flow<String> = dataStore.data.map { it.connectedAccountEmail }

    suspend fun setConnectedAccountEmail(email: String) {
        dataStore.updateData { it.toBuilder().setConnectedAccountEmail(email).build() }
    }

    suspend fun disconnectAccount() {
        dataStore.updateData { it.toBuilder().clearConnectedAccountEmail().build() }
    }

    suspend fun requestAccessToken(forceAccountPicker: Boolean = false): DriveAuthState {
        val savedEmail = if (forceAccountPicker) "" else dataStore.data.first().connectedAccountEmail
        val builder = AuthorizationRequest.builder()
            .setRequestedScopes(listOf(Scope(DRIVE_APPDATA_SCOPE)))
        if (savedEmail.isNotBlank()) {
            builder.setAccount(Account(savedEmail, "com.google"))
        }

        return try {
            val result = suspendAuthorize(builder.build())
            if (result.hasResolution()) {
                val pendingIntent = result.pendingIntent
                    ?: return DriveAuthState.Failed("Missing authorization PendingIntent")
                DriveAuthState.NeedsResolution(pendingIntent)
            } else {
                val token = result.accessToken
                    ?: return DriveAuthState.Failed("Google authorization returned empty access token")
                DriveAuthState.Authorized(token)
            }
        } catch (e: Exception) {
            DriveAuthState.Failed(e.message ?: "Google Drive authorization failed")
        }
    }

    fun extractTokenFromResolutionIntent(data: Intent?): String? {
        if (data == null) return null
        return try {
            val result: AuthorizationResult = Identity.getAuthorizationClient(context)
                .getAuthorizationResultFromIntent(data)
            result.accessToken
        } catch (_: Exception) {
            null
        }
    }

    private suspend fun suspendAuthorize(request: AuthorizationRequest): AuthorizationResult =
        suspendCancellableCoroutine { cont ->
            Identity.getAuthorizationClient(context)
                .authorize(request)
                .addOnSuccessListener { result ->
                    if (cont.isActive) cont.resume(result)
                }
                .addOnFailureListener { ex ->
                    if (cont.isActive) cont.resumeWithException(ex)
                }
        }
}
