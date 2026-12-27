package com.portfolioos.android.data.db

import androidx.room.Entity
import androidx.room.PrimaryKey

@Entity(tableName = "portfolio_summary")
data class SummaryEntity(
    @PrimaryKey val id: Int = 1,
    val schemaVersion: Int,
    val generatedAtIso: String,
    val sourceLedgerHmac: String,
    val totalInvestedInr: String,
    val currentValueInr: String,
    val absoluteReturnInr: String,
    val xirrPct: String,
    val athCorpusInr: String,
    val drawdownFromAthPct: String,
    val driftStatus: String,
    val financialYear: String,
    val realizedLtcg112aInr: String,
    val exemptionLimit112aInr: String,
    val remainingExemptionInr: String,
    val realizedStcg111aInr: String,
    val harvestableLtcgInr: String,
    val harvestableLossInr: String
)

@Entity(tableName = "buckets")
data class BucketEntity(
    @PrimaryKey val bucketId: String,
    val displayName: String,
    val targetPct: String,
    val actualPct: String,
    val bandLowPct: String,
    val bandHighPct: String,
    val driftInr: String,
    val breached: Boolean
)

@Entity(tableName = "holdings")
data class HoldingEntity(
    @PrimaryKey val isin: String,
    val schemeName: String,
    val bucketId: String,
    val assetClass: String,
    val units: String,
    val avgNav: String,
    val latestNav: String,
    val navDate: String,
    val investedInr: String,
    val currentValueInr: String,
    val unrealizedGainInr: String,
    val xirrPct: String,
    val isLegacyExit: Boolean
)

@Entity(tableName = "tax_lots")
data class TaxLotEntity(
    @PrimaryKey val lotId: String,
    val isin: String,
    val schemeName: String,
    val purchaseDate: String,
    val units: String,
    val costPerUnit: String,
    val effectiveCostPerUnit: String,
    val currentValueInr: String,
    val unrealizedGainInr: String,
    val taxBucket: String,
    val daysToLtcg: Int
)

@Entity(tableName = "rebalance_actions")
data class RebalanceActionEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val isin: String,
    val schemeName: String,
    val actionType: String,
    val amountInr: String,
    val reason: String
)
