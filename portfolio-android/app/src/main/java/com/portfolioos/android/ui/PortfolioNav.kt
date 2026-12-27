package com.portfolioos.android.ui

import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ReceiptLong
import androidx.compose.material.icons.outlined.AccountBalanceWallet
import androidx.compose.material.icons.outlined.DonutLarge
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import com.portfolioos.android.ui.components.SyncStatusPill
import com.portfolioos.android.ui.screens.BucketsScreen
import com.portfolioos.android.ui.screens.CockpitScreen
import com.portfolioos.android.ui.screens.TaxLotsScreen
import com.portfolioos.android.ui.screens.VaultScreen
import com.portfolioos.android.ui.theme.PortfolioColors
import kotlinx.serialization.Serializable

@Serializable
data object CockpitRoute

@Serializable
data object BucketsRoute

@Serializable
data object TaxLotsRoute

@Serializable
data object VaultRoute

private data class NavTab(
    val route: Any,
    val label: String,
    val icon: ImageVector
)

private val NavTabs = listOf(
    NavTab(CockpitRoute, "Cockpit", Icons.Outlined.AccountBalanceWallet),
    NavTab(BucketsRoute, "Buckets", Icons.Outlined.DonutLarge),
    NavTab(TaxLotsRoute, "Tax & Lots", Icons.AutoMirrored.Outlined.ReceiptLong),
    NavTab(VaultRoute, "Vault", Icons.Outlined.Lock)
)

@Composable
fun PortfolioOsRoot(
    state: PortfolioUiState,
    onSyncNow: () -> Unit,
    onImportUri: (Uri) -> Unit,
    onConfigurePassphrase: (String) -> Unit,
    onSetAccountEmail: (String) -> Unit,
    onDisconnectAccount: () -> Unit,
    onToggleBiometric: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    val navController = rememberNavController()
    val backStackEntry by navController.currentBackStackEntryAsState()
    val currentDest = backStackEntry?.destination

    Scaffold(
        modifier = modifier.fillMaxSize(),
        containerColor = PortfolioColors.OledBlack,
        topBar = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(PortfolioColors.OledBlack)
                    .statusBarsPadding()
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 10.dp),
                    contentAlignment = Alignment.Center
                ) {
                    SyncStatusPill(
                        lastSyncedAtIso = state.lastSyncedAtIso,
                        isOnline = state.isOnline
                    )
                }
                HorizontalDivider(color = PortfolioColors.HairlineBorder)
            }
        },
        bottomBar = {
            Column {
                HorizontalDivider(color = PortfolioColors.HairlineBorder)
                NavigationBar(
                    containerColor = PortfolioColors.OledBlack,
                    tonalElevation = 0.dp
                ) {
                    NavTabs.forEach { tab ->
                        val selected = currentDest?.hasRoute(tab.route::class) == true
                        NavigationBarItem(
                            selected = selected,
                            onClick = {
                                navController.navigate(tab.route) {
                                    popUpTo(navController.graph.findStartDestination().id) {
                                        saveState = true
                                    }
                                    launchSingleTop = true
                                    restoreState = true
                                }
                            },
                            icon = { Icon(tab.icon, contentDescription = tab.label) },
                            label = { Text(tab.label) },
                            colors = NavigationBarItemDefaults.colors(
                                selectedIconColor = PortfolioColors.SlateTeal,
                                selectedTextColor = PortfolioColors.SlateTeal,
                                unselectedIconColor = PortfolioColors.TextMuted,
                                unselectedTextColor = PortfolioColors.TextMuted,
                                indicatorColor = PortfolioColors.SurfaceElevated
                            )
                        )
                    }
                }
            }
        }
    ) { innerPadding ->
        val navigateToVault = {
            navController.navigate(VaultRoute) {
                popUpTo(navController.graph.findStartDestination().id) {
                    saveState = true
                }
                launchSingleTop = true
                restoreState = true
            }
        }

        NavHost(
            navController = navController,
            startDestination = CockpitRoute,
            modifier = Modifier.padding(innerPadding)
        ) {
            composable<CockpitRoute> {
                CockpitScreen(state = state, onGoToVault = navigateToVault)
            }
            composable<BucketsRoute> {
                BucketsScreen(state = state, onGoToVault = navigateToVault)
            }
            composable<TaxLotsRoute> {
                TaxLotsScreen(state = state, onGoToVault = navigateToVault)
            }
            composable<VaultRoute> {
                VaultScreen(
                    state = state,
                    onSyncNow = onSyncNow,
                    onImportUri = onImportUri,
                    onConfigurePassphrase = onConfigurePassphrase,
                    onSetAccountEmail = onSetAccountEmail,
                    onDisconnectAccount = onDisconnectAccount,
                    onToggleBiometric = onToggleBiometric
                )
            }
        }
    }
}
