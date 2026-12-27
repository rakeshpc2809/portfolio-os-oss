package com.portfolioos.android.ui.screens

import androidx.compose.foundation.BorderStroke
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
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.portfolioos.android.data.db.HoldingEntity
import com.portfolioos.android.data.db.RebalanceActionEntity
import com.portfolioos.android.data.db.SummaryEntity
import com.portfolioos.android.ui.PortfolioUiState
import com.portfolioos.android.ui.components.EmptySnapshotCard
import com.portfolioos.android.ui.components.OledCard
import com.portfolioos.android.ui.theme.PortfolioColors
import com.portfolioos.android.ui.util.InrFormatter
import java.math.BigDecimal

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CockpitScreen(
    state: PortfolioUiState,
    onGoToVault: () -> Unit,
    modifier: Modifier = Modifier
) {
    var selectedHolding by remember { mutableStateOf<HoldingEntity?>(null) }

    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        val summary = state.summary
        if (summary == null) {
            item { EmptySnapshotCard(onGoToVault = onGoToVault) }
            return@LazyColumn
        }

        item {
            HeroNetWorthCard(summary = summary)
        }

        item {
            AthDrawdownCard(summary = summary)
        }

        item {
            DriftStatusBanner(driftStatus = summary.driftStatus)
        }

        if (state.rebalanceActions.isNotEmpty()) {
            item {
                Text(
                    text = "POLICY ACTIONS",
                    style = MaterialTheme.typography.labelMedium,
                    color = PortfolioColors.TextMuted,
                    modifier = Modifier.padding(top = 4.dp)
                )
            }
            items(state.rebalanceActions, key = { it.id }) { action ->
                RebalanceActionCard(action = action)
            }
        }

        item {
            Text(
                text = "HOLDINGS (${state.holdings.size})",
                style = MaterialTheme.typography.labelMedium,
                color = PortfolioColors.TextMuted,
                modifier = Modifier.padding(top = 4.dp)
            )
        }

        items(state.holdings, key = { it.isin }) { holding ->
            HoldingRowCard(
                holding = holding,
                onClick = { selectedHolding = holding }
            )
        }
    }

    selectedHolding?.let { holding ->
        ModalBottomSheet(
            onDismissRequest = { selectedHolding = null },
            containerColor = PortfolioColors.SurfaceDark,
            contentColor = PortfolioColors.TextPrimary
        ) {
            HoldingDetailSheet(holding = holding)
        }
    }
}

@Composable
private fun HeroNetWorthCard(summary: SummaryEntity) {
    val returnPositive = InrFormatter.isPositiveOrZero(summary.absoluteReturnInr)
    val returnColor = if (returnPositive) PortfolioColors.EmeraldNominal else PortfolioColors.MutedCrimson

    OledCard(elevated = true) {
        Column(
            modifier = Modifier.padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Text(
                text = "PORTFOLIO CORPUS",
                style = MaterialTheme.typography.labelMedium,
                color = PortfolioColors.TextMuted
            )
            Text(
                text = InrFormatter.formatInr(summary.currentValueInr),
                style = MaterialTheme.typography.displaySmall,
                color = PortfolioColors.TextPrimary
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Column {
                    Text("Invested", style = MaterialTheme.typography.labelSmall, color = PortfolioColors.TextSecondary)
                    Text(
                        text = InrFormatter.formatInr(summary.totalInvestedInr),
                        style = MaterialTheme.typography.titleMedium,
                        color = PortfolioColors.TextPrimary
                    )
                }
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text("Total Return", style = MaterialTheme.typography.labelSmall, color = PortfolioColors.TextSecondary)
                    Text(
                        text = InrFormatter.formatInr(summary.absoluteReturnInr, signed = true),
                        style = MaterialTheme.typography.titleMedium,
                        color = returnColor
                    )
                }
                Column(horizontalAlignment = Alignment.End) {
                    Text("XIRR", style = MaterialTheme.typography.labelSmall, color = PortfolioColors.TextSecondary)
                    Text(
                        text = InrFormatter.formatPct(summary.xirrPct, signed = true),
                        style = MaterialTheme.typography.titleMedium,
                        color = PortfolioColors.SlateTeal
                    )
                }
            }
        }
    }
}

@Composable
private fun AthDrawdownCard(summary: SummaryEntity) {
    val current = InrFormatter.parseDecimal(summary.currentValueInr)
    val ath = InrFormatter.parseDecimal(summary.athCorpusInr)
    val ratio = if (ath > BigDecimal.ZERO) {
        current.divide(ath, 4, java.math.RoundingMode.HALF_UP).toFloat().coerceIn(0f, 1f)
    } else {
        1f
    }
    val drawdownBd = InrFormatter.parseDecimal(summary.drawdownFromAthPct)
    val drawdownColor = if (drawdownBd.signum() < 0) PortfolioColors.WarmAmber else PortfolioColors.EmeraldNominal

    OledCard {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = "ATH Watermark: ${InrFormatter.formatInr(summary.athCorpusInr)}",
                    style = MaterialTheme.typography.labelMedium,
                    color = PortfolioColors.TextSecondary
                )
                Text(
                    text = InrFormatter.formatPct(summary.drawdownFromAthPct, signed = true),
                    style = MaterialTheme.typography.labelMedium,
                    color = drawdownColor
                )
            }
            LinearProgressIndicator(
                progress = { ratio },
                modifier = Modifier
                    .fillMaxWidth()
                    .height(6.dp)
                    .clip(RoundedCornerShape(3.dp)),
                color = PortfolioColors.SlateTeal,
                trackColor = PortfolioColors.SurfaceElevated
            )
        }
    }
}

@Composable
private fun DriftStatusBanner(driftStatus: String) {
    val (color, title, subtitle) = when (driftStatus) {
        "REBALANCE_WINDOW" -> Triple(
            PortfolioColors.WarmAmber,
            "REBALANCE WINDOW ACTIVE",
            "One or more allocation bands breached. Review bucket drift and waterfall actions."
        )
        "HARVEST_WINDOW" -> Triple(
            PortfolioColors.SlateTeal,
            "TAX HARVEST WINDOW",
            "Section 112A LTCG headroom available for tax-free harvesting before FY end."
        )
        else -> Triple(
            PortfolioColors.EmeraldNominal,
            "PORTFOLIO NOMINAL",
            "All allocation buckets are within configured target bands."
        )
    }

    OledCard(borderColor = color.copy(alpha = 0.45f)) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            Text(text = title, style = MaterialTheme.typography.labelMedium, color = color)
            Text(text = subtitle, style = MaterialTheme.typography.bodyMedium, color = PortfolioColors.TextSecondary)
        }
    }
}

@Composable
private fun RebalanceActionCard(action: RebalanceActionEntity) {
    val badgeColor = when (action.actionType) {
        "BUY_SIP_TOPUP" -> PortfolioColors.EmeraldNominal
        "HARVEST_REDEEM" -> PortfolioColors.WarmAmber
        else -> PortfolioColors.TextSecondary
    }
    OledCard {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = badgeColor.copy(alpha = 0.14f),
                    border = BorderStroke(1.dp, badgeColor.copy(alpha = 0.4f))
                ) {
                    Text(
                        text = action.actionType,
                        style = MaterialTheme.typography.labelSmall,
                        color = badgeColor,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp)
                    )
                }
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = action.schemeName,
                    style = MaterialTheme.typography.titleMedium,
                    color = PortfolioColors.TextPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = action.reason,
                    style = MaterialTheme.typography.bodyMedium,
                    color = PortfolioColors.TextSecondary,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )
            }
            Text(
                text = InrFormatter.formatInr(action.amountInr),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                color = PortfolioColors.TextPrimary
            )
        }
    }
}

@Composable
private fun HoldingRowCard(
    holding: HoldingEntity,
    onClick: () -> Unit
) {
    val gainPositive = InrFormatter.isPositiveOrZero(holding.unrealizedGainInr)
    val gainColor = if (gainPositive) PortfolioColors.EmeraldNominal else PortfolioColors.MutedCrimson

    OledCard(modifier = Modifier.clickable(onClick = onClick)) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                Text(
                    text = holding.schemeName,
                    style = MaterialTheme.typography.titleMedium,
                    color = PortfolioColors.TextPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = "${holding.bucketId} · XIRR ${InrFormatter.formatPct(holding.xirrPct, signed = true)}",
                    style = MaterialTheme.typography.labelSmall,
                    color = PortfolioColors.TextSecondary
                )
            }
            Column(horizontalAlignment = Alignment.End) {
                Text(
                    text = InrFormatter.formatInr(holding.currentValueInr),
                    style = MaterialTheme.typography.titleMedium,
                    color = PortfolioColors.TextPrimary
                )
                Text(
                    text = InrFormatter.formatInr(holding.unrealizedGainInr, signed = true),
                    style = MaterialTheme.typography.labelSmall,
                    color = gainColor
                )
            }
        }
    }
}

@Composable
private fun HoldingDetailSheet(holding: HoldingEntity) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Text(text = holding.schemeName, style = MaterialTheme.typography.headlineMedium)
        Text(
            text = "${holding.isin} · ${holding.bucketId} · ${holding.assetClass}",
            style = MaterialTheme.typography.labelMedium,
            color = PortfolioColors.TextSecondary
        )
        if (holding.isLegacyExit) {
            Text(
                text = "LEGACY EXIT CANDIDATE",
                style = MaterialTheme.typography.labelSmall,
                color = PortfolioColors.WarmAmber
            )
        }
        HorizontalDivider(color = PortfolioColors.HairlineBorder)
        DetailRow("Units", holding.units)
        DetailRow("Avg Cost NAV", "₹${holding.avgNav}")
        DetailRow("Latest NAV (${holding.navDate.ifBlank { "N/A" }})", "₹${holding.latestNav}")
        DetailRow("Invested", InrFormatter.formatInr(holding.investedInr, includeDecimals = true))
        DetailRow("Current Value", InrFormatter.formatInr(holding.currentValueInr, includeDecimals = true))
        DetailRow("Unrealized Gain", InrFormatter.formatInr(holding.unrealizedGainInr, includeDecimals = true, signed = true))
        DetailRow("Holding XIRR", InrFormatter.formatPct(holding.xirrPct, signed = true))
        Spacer(modifier = Modifier.height(16.dp))
    }
}

@Composable
private fun DetailRow(label: String, value: String) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium, color = PortfolioColors.TextSecondary)
        Text(value, style = MaterialTheme.typography.bodyMedium, color = PortfolioColors.TextPrimary)
    }
}
