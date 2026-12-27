package com.portfolioos.android.ui.screens

import android.content.Context
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.biometric.BiometricManager
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.portfolioos.android.ui.PortfolioUiState
import com.portfolioos.android.ui.components.OledCard
import com.portfolioos.android.ui.theme.PortfolioColors

@Composable
fun VaultScreen(
    state: PortfolioUiState,
    onSyncNow: () -> Unit,
    onImportUri: (android.net.Uri) -> Unit,
    onConfigurePassphrase: (String) -> Unit,
    onSetAccountEmail: (String) -> Unit,
    onDisconnectAccount: () -> Unit,
    onToggleBiometric: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    val context = LocalContext.current
    var showPassphraseDialog by remember { mutableStateOf(false) }
    var showAccountDialog by remember { mutableStateOf(false) }

    val filePickerLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri != null) {
            onImportUri(uri)
        }
    }

    val biometricAvailable = remember(context) { canAuthenticateWithBiometrics(context) }

    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        item {
            OledCard(elevated = true) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Text(
                        text = "GOOGLE DRIVE APPDATA SYNC",
                        style = MaterialTheme.typography.labelMedium,
                        color = PortfolioColors.TextMuted
                    )
                    Text(
                        text = if (state.connectedAccountEmail.isBlank()) {
                            "No Google account pinned (system picker on sync)"
                        } else {
                            "Account: ${state.connectedAccountEmail}"
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = PortfolioColors.TextPrimary
                    )
                    Text(
                        text = "Scope: drive.appdata (hidden app folder, read-only)",
                        style = MaterialTheme.typography.labelSmall,
                        color = PortfolioColors.TextSecondary
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = { showAccountDialog = true }) {
                            Text("Switch Account")
                        }
                        if (state.connectedAccountEmail.isNotBlank()) {
                            TextButton(onClick = onDisconnectAccount) {
                                Text("Disconnect", color = PortfolioColors.MutedCrimson)
                            }
                        }
                    }
                }
            }
        }

        item {
            OledCard {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Text(
                        text = "CRYPTO VAULT",
                        style = MaterialTheme.typography.labelMedium,
                        color = PortfolioColors.TextMuted
                    )
                    Text(
                        text = if (state.isVaultConfigured) {
                            "Keystore-wrapped sync key configured"
                        } else {
                            "Master sync passphrase not configured"
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (state.isVaultConfigured) PortfolioColors.EmeraldNominal else PortfolioColors.WarmAmber
                    )
                    Button(
                        onClick = { showPassphraseDialog = true },
                        colors = ButtonDefaults.buttonColors(
                            containerColor = PortfolioColors.SurfaceElevated,
                            contentColor = PortfolioColors.SlateTeal
                        )
                    ) {
                        Text(if (state.isVaultConfigured) "Rotate Passphrase" else "Configure Passphrase")
                    }
                }
            }
        }

        item {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    onClick = onSyncNow,
                    enabled = !state.syncInProgress && state.isVaultConfigured,
                    modifier = Modifier.fillMaxWidth(),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = PortfolioColors.SlateTeal,
                        contentColor = PortfolioColors.OledBlack
                    )
                ) {
                    Text(if (state.syncInProgress) "Syncing..." else "Sync Now")
                }
                OutlinedButton(
                    onClick = { filePickerLauncher.launch(arrayOf("*/*")) },
                    enabled = !state.syncInProgress && state.isVaultConfigured,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("Import .posync File")
                }
                state.syncMessage?.let { msg ->
                    Text(
                        text = msg,
                        style = MaterialTheme.typography.bodyMedium,
                        color = PortfolioColors.TextSecondary
                    )
                }
            }
        }

        item {
            OledCard {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(16.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                        Text("Biometric App Lock", style = MaterialTheme.typography.titleMedium)
                        Text(
                            text = if (biometricAvailable) {
                                "Require biometric or device credential on foreground"
                            } else {
                                "Biometric / device credential unavailable on this device"
                            },
                            style = MaterialTheme.typography.labelSmall,
                            color = PortfolioColors.TextSecondary
                        )
                    }
                    Switch(
                        checked = state.biometricLockEnabled,
                        enabled = biometricAvailable,
                        onCheckedChange = onToggleBiometric
                    )
                }
            }
        }

        item {
            OledCard {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Text(
                        text = "SNAPSHOT PROVENANCE",
                        style = MaterialTheme.typography.labelMedium,
                        color = PortfolioColors.TextMuted
                    )
                    HorizontalDivider(color = PortfolioColors.HairlineBorder)
                    ProvenanceRow("Schema Version", if (state.sourceSchemaVersion > 0) "v${state.sourceSchemaVersion}" else "—")
                    ProvenanceRow("Generated At", state.sourceGeneratedAtIso.ifBlank { "—" })
                    ProvenanceRow("Last Synced", state.lastSyncedAtIso.ifBlank { "—" })
                    ProvenanceRow("MD5 Checksum", state.lastMd5.ifBlank { "—" })
                    ProvenanceRow("Ledger HMAC", state.sourceLedgerHmac.take(16).ifBlank { "—" })
                }
            }
        }
    }

    if (showPassphraseDialog) {
        var passphraseInput by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { showPassphraseDialog = false },
            containerColor = PortfolioColors.SurfaceDark,
            title = { Text("Master Sync Passphrase") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        text = "Derived key is wrapped with Android Keystore AES-256-GCM. Raw passphrase is never stored in plaintext.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = PortfolioColors.TextSecondary
                    )
                    OutlinedTextField(
                        value = passphraseInput,
                        onValueChange = { passphraseInput = it },
                        label = { Text("Passphrase") },
                        visualTransformation = PasswordVisualTransformation(),
                        singleLine = true
                    )
                }
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        if (passphraseInput.isNotBlank()) {
                            onConfigurePassphrase(passphraseInput)
                            showPassphraseDialog = false
                        }
                    }
                ) {
                    Text("Save", color = PortfolioColors.SlateTeal)
                }
            },
            dismissButton = {
                TextButton(onClick = { showPassphraseDialog = false }) {
                    Text("Cancel")
                }
            }
        )
    }

    if (showAccountDialog) {
        var emailInput by remember { mutableStateOf(state.connectedAccountEmail) }
        AlertDialog(
            onDismissRequest = { showAccountDialog = false },
            containerColor = PortfolioColors.SurfaceDark,
            title = { Text("Google Account Email") },
            text = {
                OutlinedTextField(
                    value = emailInput,
                    onValueChange = { emailInput = it },
                    label = { Text("Account email (e.g. user@gmail.com)") },
                    singleLine = true
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        onSetAccountEmail(emailInput)
                        showAccountDialog = false
                    }
                ) {
                    Text("Save", color = PortfolioColors.SlateTeal)
                }
            },
            dismissButton = {
                TextButton(onClick = { showAccountDialog = false }) {
                    Text("Cancel")
                }
            }
        )
    }
}

@Composable
private fun ProvenanceRow(label: String, value: String) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = PortfolioColors.TextSecondary)
        Text(value, style = MaterialTheme.typography.labelSmall, color = PortfolioColors.TextPrimary)
    }
}

private fun canAuthenticateWithBiometrics(context: Context): Boolean {
    return try {
        val manager = BiometricManager.from(context)
        val res = manager.canAuthenticate(
            BiometricManager.Authenticators.BIOMETRIC_STRONG or
                BiometricManager.Authenticators.DEVICE_CREDENTIAL
        )
        res == BiometricManager.BIOMETRIC_SUCCESS
    } catch (_: Exception) {
        false
    }
}
