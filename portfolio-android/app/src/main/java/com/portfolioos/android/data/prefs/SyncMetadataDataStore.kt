package com.portfolioos.android.data.prefs

import android.content.Context
import androidx.datastore.core.CorruptionException
import androidx.datastore.core.DataStore
import androidx.datastore.core.Serializer
import androidx.datastore.dataStore
import com.google.protobuf.InvalidProtocolBufferException
import java.io.InputStream
import java.io.OutputStream

object SyncMetadataPrefsSerializer : Serializer<SyncMetadataPrefs> {
    override val defaultValue: SyncMetadataPrefs = SyncMetadataPrefs.getDefaultInstance()

    override suspend fun readFrom(input: InputStream): SyncMetadataPrefs {
        try {
            return SyncMetadataPrefs.parseFrom(input)
        } catch (e: InvalidProtocolBufferException) {
            throw CorruptionException("Cannot read SyncMetadataPrefs proto.", e)
        }
    }

    override suspend fun writeTo(t: SyncMetadataPrefs, output: OutputStream) {
        t.writeTo(output)
    }
}

val Context.syncMetadataDataStore: DataStore<SyncMetadataPrefs> by dataStore(
    fileName = "sync_metadata_prefs.pb",
    serializer = SyncMetadataPrefsSerializer
)
