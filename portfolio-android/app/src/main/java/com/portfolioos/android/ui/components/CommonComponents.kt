package com.portfolioos.android.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.portfolioos.android.ui.theme.PortfolioColors
import com.portfolioos.android.ui.util.InrFormatter

@Composable
fun OledCard(
    modifier: Modifier = Modifier,
    elevated: Boolean = false,
    borderColor: Color = PortfolioColors.HairlineBorder,
    content: @Composable ColumnScope.() -> Unit
) {
    Card(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(
            containerColor = if (elevated) PortfolioColors.SurfaceElevated else PortfolioColors.SurfaceDark
        ),
        border = BorderStroke(1.dp, borderColor),
        elevation = CardDefaults.cardElevation(defaultElevation = 0.dp),
        content = content
    )
}

@Composable
fun SyncStatusPill(
    lastSyncedAtIso: String,
    isOnline: Boolean,
    modifier: Modifier = Modifier
) {
    val label = InrFormatter.formatRelativeSyncStatus(lastSyncedAtIso, isOnline)
    val dotColor = when {
        !isOnline -> PortfolioColors.WarmAmber
        lastSyncedAtIso.isBlank() -> PortfolioColors.TextMuted
        else -> PortfolioColors.EmeraldNominal
    }

    Surface(
        modifier = modifier.testTag("sync_status_pill"),
        shape = RoundedCornerShape(50),
        color = PortfolioColors.SurfaceElevated,
        border = BorderStroke(1.dp, PortfolioColors.HairlineBorder)
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.Center
        ) {
            Box(
                modifier = Modifier
                    .size(7.dp)
                    .clip(CircleShape)
                    .background(dotColor)
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(
                text = label,
                style = MaterialTheme.typography.labelMedium,
                color = PortfolioColors.TextSecondary
            )
        }
    }
}

@Composable
fun EmptySnapshotCard(
    onGoToVault: () -> Unit,
    modifier: Modifier = Modifier
) {
    OledCard(modifier = modifier) {
        Column(
            modifier = Modifier.padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Text(
                text = "No snapshot cached yet",
                style = MaterialTheme.typography.titleMedium,
                color = PortfolioColors.TextPrimary
            )
            Text(
                text = "Connect Google Drive or import a .posync snapshot in the Vault tab to view your portfolio offline.",
                style = MaterialTheme.typography.bodyMedium,
                color = PortfolioColors.TextSecondary
            )
            androidx.compose.material3.TextButton(onClick = onGoToVault) {
                Text("Open Vault & Sync", color = PortfolioColors.SlateTeal)
            }
        }
    }
}
