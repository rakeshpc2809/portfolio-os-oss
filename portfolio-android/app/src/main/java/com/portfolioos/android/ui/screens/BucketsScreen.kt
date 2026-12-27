package com.portfolioos.android.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.portfolioos.android.data.db.BucketEntity
import com.portfolioos.android.data.db.HoldingEntity
import com.portfolioos.android.ui.PortfolioUiState
import com.portfolioos.android.ui.components.EmptySnapshotCard
import com.portfolioos.android.ui.components.OledCard
import com.portfolioos.android.ui.theme.PortfolioColors
import com.portfolioos.android.ui.util.InrFormatter

@Composable
fun BucketsScreen(
    state: PortfolioUiState,
    onGoToVault: () -> Unit,
    modifier: Modifier = Modifier
) {
    var expandedBucketId by remember { mutableStateOf<String?>(null) }

    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        if (state.buckets.isEmpty()) {
            item { EmptySnapshotCard(onGoToVault = onGoToVault) }
            return@LazyColumn
        }

        items(state.buckets, key = { it.bucketId }) { bucket ->
            val isExpanded = expandedBucketId == bucket.bucketId
            val bucketHoldings = remember(state.holdings, bucket.bucketId) {
                state.holdings.filter { it.bucketId == bucket.bucketId }
            }
            BucketBulletCard(
                bucket = bucket,
                holdings = bucketHoldings,
                expanded = isExpanded,
                onToggleExpand = {
                    expandedBucketId = if (isExpanded) null else bucket.bucketId
                }
            )
        }
    }
}

@Composable
private fun BucketBulletCard(
    bucket: BucketEntity,
    holdings: List<HoldingEntity>,
    expanded: Boolean,
    onToggleExpand: () -> Unit
) {
    val borderColor = if (bucket.breached) {
        PortfolioColors.WarmAmber.copy(alpha = 0.65f)
    } else {
        PortfolioColors.HairlineBorder
    }
    val driftColor = when {
        bucket.breached -> PortfolioColors.WarmAmber
        InrFormatter.isPositiveOrZero(bucket.driftInr) -> PortfolioColors.EmeraldNominal
        else -> PortfolioColors.TextSecondary
    }

    OledCard(
        modifier = Modifier.clickable(onClick = onToggleExpand),
        borderColor = borderColor
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = bucket.displayName,
                        style = MaterialTheme.typography.titleMedium,
                        color = PortfolioColors.TextPrimary
                    )
                    Text(
                        text = "Actual ${InrFormatter.formatPct(bucket.actualPct)} · Target ${InrFormatter.formatPct(bucket.targetPct)} [${bucket.bandLowPct}–${bucket.bandHighPct}%]",
                        style = MaterialTheme.typography.labelSmall,
                        color = PortfolioColors.TextSecondary
                    )
                }
                Surface(
                    shape = RoundedCornerShape(8.dp),
                    color = driftColor.copy(alpha = 0.14f),
                    border = BorderStroke(1.dp, driftColor.copy(alpha = 0.45f))
                ) {
                    Text(
                        text = (if (bucket.breached) "BREACH " else "") + InrFormatter.formatInr(bucket.driftInr, signed = true),
                        style = MaterialTheme.typography.labelSmall,
                        color = driftColor,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                    )
                }
            }

            TargetBandBulletBar(bucket = bucket)

            if (expanded && holdings.isNotEmpty()) {
                HorizontalDivider(color = PortfolioColors.HairlineBorder)
                holdings.forEach { holding ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                            Text(
                                text = holding.schemeName,
                                style = MaterialTheme.typography.bodyMedium,
                                color = PortfolioColors.TextPrimary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            if (holding.isLegacyExit) {
                                Text(
                                    text = "LEGACY EXIT",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = PortfolioColors.WarmAmber
                                )
                            }
                        }
                        Text(
                            text = InrFormatter.formatInr(holding.currentValueInr),
                            style = MaterialTheme.typography.bodyMedium,
                            color = PortfolioColors.TextSecondary
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun TargetBandBulletBar(bucket: BucketEntity) {
    val actual = InrFormatter.parseDecimal(bucket.actualPct).toFloat().coerceIn(0f, 100f)
    val target = InrFormatter.parseDecimal(bucket.targetPct).toFloat().coerceIn(0f, 100f)
    val low = InrFormatter.parseDecimal(bucket.bandLowPct).toFloat().coerceIn(0f, 100f)
    val high = InrFormatter.parseDecimal(bucket.bandHighPct).toFloat().coerceIn(0f, 100f)
    val maxScale = maxOf(100f, high + 5f, actual + 5f)
    val barColor = if (bucket.breached) PortfolioColors.WarmAmber else PortfolioColors.SlateTeal

    Canvas(
        modifier = Modifier
            .fillMaxWidth()
            .height(18.dp)
    ) {
        val w = size.width
        val h = size.height
        // Full track
        drawRect(
            color = PortfolioColors.SurfaceElevated,
            topLeft = Offset(0f, h * 0.25f),
            size = Size(w, h * 0.5f)
        )
        // Allowed band [bandLow, bandHigh]
        val bandStart = (low / maxScale) * w
        val bandEnd = (high / maxScale) * w
        drawRect(
            color = PortfolioColors.SageAccent.copy(alpha = 0.25f),
            topLeft = Offset(bandStart, h * 0.15f),
            size = Size((bandEnd - bandStart).coerceAtLeast(2f), h * 0.7f)
        )
        // Actual bar
        val actualWidth = (actual / maxScale) * w
        drawRect(
            color = barColor,
            topLeft = Offset(0f, h * 0.3f),
            size = Size(actualWidth, h * 0.4f)
        )
        // Target marker line
        val targetX = (target / maxScale) * w
        drawLine(
            color = PortfolioColors.TextPrimary,
            start = Offset(targetX, 0f),
            end = Offset(targetX, h),
            strokeWidth = 3f
        )
    }
}
