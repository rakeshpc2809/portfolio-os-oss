package com.portfolioos.android.data.db

import androidx.room.Database
import androidx.room.RoomDatabase

@Database(
    entities = [
        SummaryEntity::class,
        BucketEntity::class,
        HoldingEntity::class,
        TaxLotEntity::class,
        RebalanceActionEntity::class
    ],
    version = 1,
    exportSchema = true
)
abstract class PortfolioDatabase : RoomDatabase() {
    abstract fun portfolioDao(): PortfolioDao
}
