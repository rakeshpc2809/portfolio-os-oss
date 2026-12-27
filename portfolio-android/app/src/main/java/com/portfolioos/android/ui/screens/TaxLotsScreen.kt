package com.portfolioos.android.ui.screens

import androidx.compose.foundation.BorderStroke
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.LinearProgressIndicator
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.portfolioos.android.data.db.SummaryEntity
import com.portfolioos.android.data.db.TaxLotEntity
import com.portfolioos.android.ui.PortfolioUiState
import com.portfolioos.android.ui.components.EmptySnapshotCard
import com.portfolioos.android.ui.components.OledCard
import com.portfolioos.android.ui.theme.PortfolioColors
import com.portfolioos.android.ui.util.InrFormatter
import java.math.BigDecimal

private enum class TaxLotFilter(val label: String, val bucketKey: String?) {
    ALL("All", null),
    LTCG_112A("LTCG 112A", "LTCG_112A"),
    STCG_111A("STCG 111A", "STCG_111A"),
    SLAB_50AA("50AA", "SLAB_50AA")
}

@Composable
fun TaxLotsScreen(
    state: PortfolioUiState,
    onGoToVault: () -> Unit,
    modifier: Modifier = Modifier
) {
    var selectedFilter by remember { mutableStateOf(TaxLotFilter.ALL) }
    val filteredLots = remember(state.taxLots, selectedFilter) {
        val key = selectedFilter.bucketKey
        if (key == null) state.taxLots else state.taxLots.filter { it.taxBucket == key }
    }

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
            Section112aMeterCard(summary = summary)
        }

        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                OledCard(modifier = Modifier.weight(1f)) {
                    Column(modifier = Modifier.padding(14.dp)) {
                        Text("Harvestable LTCG", style = MaterialTheme.typography.labelSmall, color = PortfolioColors.TextSecondary)
                        Spacer(modifier = Modifier.height(4.dp))
                        Text(
                            text = InrFormatter.formatInr(summary.harvestableLtcgInr),
                            style = MaterialTheme.typography.titleMedium,
                            color = PortfolioColors.EmeraldNominal
                        )
                    }
                }
                OledCard(modifier = Modifier.weight(1f)) {
                    Column(modifier = Modifier.padding(14.dp)) {
                        Text("Harvestable Loss", style = MaterialTheme.typography.labelSmall, color = PortfolioColors.TextSecondary)
                        Spacer(modifier = Modifier.height(4.dp))
                        Text(
                            text = InrFormatter.formatInr(summary.harvestableLossInr),
                            style = MaterialTheme.typography.titleMedium,
                            color = PortfolioColors.WarmAmber
                        )
                    }
                }
            }
        }

        item {
            OledCard {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text("Realized STCG (111A)", style = MaterialTheme.typography.bodyMedium, color = PortfolioColors.TextSecondary)
                    Text(
                        text = InrFormatter.formatInr(summary.realizedStcg111aInr),
                        style = MaterialTheme.typography.titleMedium,
                        color = PortfolioColors.TextPrimary
                    )
                }
            }
        }

        item {
            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(TaxLotFilter.entries) { filter ->
                    FilterChip(
                        selected = selectedFilter == filter,
                        onClick = { selectedFilter = filter },
                        label = { Text(filter.label) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = PortfolioColors.SlateTeal.copy(alpha = 0.22f),
                            selectedLabelColor = PortfolioColors.SlateTeal,
                            containerColor = PortfolioColors.SurfaceDark,
                            labelColor = PortfolioColors.TextSecondary
                        )
                    )
                }
            }
        }

        items(filteredLots, key = { it.lotId }) { lot ->
            TaxLotRowCard(lot = lot)
        }
    }
}

@Composable
private fun Section112aMeterCard(summary: SummaryEntity) {
    val used = InrFormatter.parseDecimal(summary.realizedLtcg112aInr)
    val limit = InrFormatter.parseDecimal(summary.exemptionLimit112aInr)
    val progress = if (limit > BigDecimal.ZERO) {
        used.divide(limit, 4, java.math.RoundingMode.HALF_UP).toFloat().coerceIn(0f, 1f)
    } else {
        0f
    }

    OledCard(elevated = true) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    text = "${summary.financialYear} · SEC 112A EXEMPTION",
                    style = MaterialTheme.typography.labelMedium,
                    color = PortfolioColors.TextMuted
                )
                Text(
                    text = "Left: ${InrFormatter.formatInr(summary.remainingExemptionInr)}",
                    style = MaterialTheme.typography.labelMedium,
                    color = PortfolioColors.SageAccent
                )
            }
            Text(
                text = "${InrFormatter.formatInr(summary.realizedLtcg112aInr)} / ${InrFormatter.formatInr(summary.exemptionLimit112aInr)}",
                style = MaterialTheme.typography.headlineMedium,
                color = PortfolioColors.TextPrimary
            )
            LinearProgressIndicator(
                progress = { progress },
                modifier = Modifier
                    .fillMaxWidth()
                    .height(6.dp)
                    .clip(RoundedCornerShape(3.dp)),
                color = PortfolioColors.SageAccent,
                trackColor = PortfolioColors.SurfaceDark
            )
        }
    }
}

@Composable
private fun TaxLotRowCard(lot: TaxLotEntity) {
    val gainPositive = InrFormatter.isPositiveOrZero(lot.unrealizedGainInr)
    val gainColor = if (gainPositive) PortfolioColors.EmeraldNominal else PortfolioColors.MutedCrimson
    val bucketColor = when (lot.taxBucket) {
        "LTCG_112A" -> PortfolioColors.EmeraldNominal
        "STCG_111A" -> PortfolioColors.WarmAmber
        else -> PortfolioColors.TextSecondary
    }

    OledCard {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = lot.schemeName,
                    style = MaterialTheme.typography.titleMedium,
                    color = PortfolioColors.TextPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).padding(end = 8.dp)
                )
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = bucketColor.copy(alpha = 0.14f),
                    border = BorderStroke(1.dp, bucketColor.copy(alpha = 0.4f))
                ) {
                    Text(
                        text = lot.taxBucket,
                        style = MaterialTheme.typography.labelSmall,
                        color = bucketColor,
                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    text = "${lot.purchaseDate} · ${lot.units}u @ ₹${lot.effectiveCostPerUnit}",
                    style = MaterialTheme.typography.labelSmall,
                    color = PortfolioColors.TextSecondary
                )
                if (lot.daysToLtcg > 0) {
                    Text(
                        text = "${lot.daysToLtcg}d to LTCG",
                        style = MaterialTheme.typography.labelSmall,
                        color = PortfolioColors.SlateTeal
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    text = "Val ${InrFormatter.formatInr(lot.currentValueInr)}",
                    style = MaterialTheme.typography.bodyMedium,
                    color = PortfolioColors.TextSecondary
                )
                Text(
                    text = InrFormatter.formatInr(lot.unrealizedGainInr, signed = true),
                    style = MaterialTheme.typography.bodyMedium,
                    color = gainColor
                )
            }
        }
    }
}
