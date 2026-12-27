package com.portfolioos.android.data.db

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query
import androidx.room.Transaction
import kotlinx.coroutines.flow.Flow

@Dao
interface PortfolioDao {

    @Query("SELECT * FROM portfolio_summary WHERE id = 1")
    fun observeSummary(): Flow<SummaryEntity?>

    @Query("SELECT * FROM buckets ORDER BY bucketId ASC")
    fun observeBuckets(): Flow<List<BucketEntity>>

    @Query("SELECT * FROM holdings ORDER BY schemeName ASC")
    fun observeHoldings(): Flow<List<HoldingEntity>>

    @Query("SELECT * FROM holdings WHERE bucketId = :bucketId ORDER BY schemeName ASC")
    fun observeHoldingsForBucket(bucketId: String): Flow<List<HoldingEntity>>

    @Query("SELECT * FROM tax_lots ORDER BY purchaseDate ASC")
    fun observeTaxLots(): Flow<List<TaxLotEntity>>

    @Query("SELECT * FROM rebalance_actions ORDER BY id ASC")
    fun observeRebalanceActions(): Flow<List<RebalanceActionEntity>>

    @Query("SELECT COUNT(*) FROM holdings")
    suspend fun getHoldingsCount(): Int

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insertSummary(summary: SummaryEntity)

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insertBuckets(buckets: List<BucketEntity>)

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insertHoldings(holdings: List<HoldingEntity>)

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insertTaxLots(taxLots: List<TaxLotEntity>)

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insertRebalanceActions(actions: List<RebalanceActionEntity>)

    @Query("DELETE FROM portfolio_summary")
    suspend fun clearSummary()

    @Query("DELETE FROM buckets")
    suspend fun clearBuckets()

    @Query("DELETE FROM holdings")
    suspend fun clearHoldings()

    @Query("DELETE FROM tax_lots")
    suspend fun clearTaxLots()

    @Query("DELETE FROM rebalance_actions")
    suspend fun clearRebalanceActions()

    @Transaction
    suspend fun atomicReplaceSnapshot(
        summary: SummaryEntity,
        buckets: List<BucketEntity>,
        holdings: List<HoldingEntity>,
        taxLots: List<TaxLotEntity>,
        actions: List<RebalanceActionEntity>
    ) {
        clearSummary()
        clearBuckets()
        clearHoldings()
        clearTaxLots()
        clearRebalanceActions()
        insertSummary(summary)
        insertBuckets(buckets)
        insertHoldings(holdings)
        insertTaxLots(taxLots)
        insertRebalanceActions(actions)
    }
}
