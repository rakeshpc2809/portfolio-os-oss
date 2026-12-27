package com.portfolioos.android

import android.os.Bundle
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.portfolioos.android.ui.PortfolioOsRoot
import com.portfolioos.android.ui.PortfolioViewModel
import com.portfolioos.android.ui.theme.PortfolioColors
import com.portfolioos.android.ui.theme.PortfolioOsTheme
import dagger.hilt.android.AndroidEntryPoint

@AndroidEntryPoint
class MainActivity : FragmentActivity() {

    private val viewModel: PortfolioViewModel by viewModels()
    private var isLocked by mutableStateOf(false)
    private var wentToBackground = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        lifecycle.addObserver(LifecycleEventObserver { _, event ->
            val currentState = viewModel.uiState.value
            val shouldLock = currentState.biometricLockEnabled && currentState.isVaultConfigured
            when (event) {
                Lifecycle.Event.ON_STOP -> {
                    if (shouldLock) {
                        wentToBackground = true
                        isLocked = true
                    }
                }
                Lifecycle.Event.ON_START -> {
                    if (shouldLock && (wentToBackground || isLocked)) {
                        wentToBackground = false
                        promptBiometricUnlock()
                    }
                }
                else -> Unit
            }
        })

        setContent {
            PortfolioOsTheme {
                val state by viewModel.uiState.collectAsStateWithLifecycle()

                val authLauncher = rememberLauncherForActivityResult(
                    contract = ActivityResultContracts.StartIntentSenderForResult()
                ) { result ->
                    viewModel.onAuthResolutionResult(result.data)
                }

                LaunchedEffect(state.pendingAuthIntent) {
                    val pending = state.pendingAuthIntent ?: return@LaunchedEffect
                    viewModel.consumePendingAuthIntent()
                    authLauncher.launch(IntentSenderRequest.Builder(pending).build())
                }

                Box(modifier = Modifier.fillMaxSize()) {
                    PortfolioOsRoot(
                        state = state,
                        onSyncNow = { viewModel.syncNow(force = true) },
                        onImportUri = viewModel::importLocalFile,
                        onConfigurePassphrase = viewModel::configurePassphrase,
                        onSetAccountEmail = viewModel::setConnectedAccountEmail,
                        onDisconnectAccount = viewModel::disconnectAccount,
                        onToggleBiometric = viewModel::setBiometricLockEnabled,
                        modifier = if (isLocked) Modifier.blur(24.dp) else Modifier
                    )

                    if (isLocked) {
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .background(PortfolioColors.OledBlack.copy(alpha = 0.85f)),
                            contentAlignment = Alignment.Center
                        ) {
                            Column(
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.spacedBy(12.dp)
                            ) {
                                Text(
                                    text = "Portfolio OS Locked",
                                    style = MaterialTheme.typography.headlineMedium,
                                    color = PortfolioColors.TextPrimary
                                )
                                Button(
                                    onClick = { promptBiometricUnlock() },
                                    colors = ButtonDefaults.buttonColors(
                                        containerColor = PortfolioColors.SlateTeal,
                                        contentColor = PortfolioColors.OledBlack
                                    )
                                ) {
                                    Text("Unlock Vault")
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    private fun promptBiometricUnlock() {
        val executor = ContextCompat.getMainExecutor(this)
        val prompt = BiometricPrompt(
            this,
            executor,
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    isLocked = false
                }
            }
        )
        val info = BiometricPrompt.PromptInfo.Builder()
            .setTitle("Unlock Portfolio OS")
            .setSubtitle("Authenticate to view your portfolio")
            .setAllowedAuthenticators(
                BiometricManager.Authenticators.BIOMETRIC_STRONG or
                    BiometricManager.Authenticators.DEVICE_CREDENTIAL
            )
            .build()
        prompt.authenticate(info)
    }
}
