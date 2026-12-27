package com.portfolioos.android.di

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.room.Room
import androidx.room.RoomDatabase
import com.portfolioos.android.data.db.PortfolioDao
import com.portfolioos.android.data.db.PortfolioDatabase
import com.portfolioos.android.data.prefs.SyncMetadataPrefs
import com.portfolioos.android.data.prefs.syncMetadataDataStore
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import io.ktor.client.HttpClient
import io.ktor.client.engine.okhttp.OkHttp
import io.ktor.client.plugins.contentnegotiation.ContentNegotiation
import io.ktor.serialization.kotlinx.json.json
import kotlinx.serialization.json.Json
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
object AppModule {

    @Provides
    @Singleton
    fun provideSyncMetadataDataStore(@ApplicationContext context: Context): DataStore<SyncMetadataPrefs> =
        context.syncMetadataDataStore

    @Provides
    @Singleton
    fun providePortfolioDatabase(@ApplicationContext context: Context): PortfolioDatabase =
        Room.databaseBuilder(context, PortfolioDatabase::class.java, "portfolio_snapshot.db")
            .setJournalMode(RoomDatabase.JournalMode.WRITE_AHEAD_LOGGING)
            .fallbackToDestructiveMigration(dropAllTables = true)
            .build()

    @Provides
    fun providePortfolioDao(db: PortfolioDatabase): PortfolioDao = db.portfolioDao()

    @Provides
    @Singleton
    fun provideHttpClient(): HttpClient = HttpClient(OkHttp) {
        install(ContentNegotiation) {
            json(
                Json {
                    ignoreUnknownKeys = true
                    isLenient = true
                }
            )
        }
    }
}
