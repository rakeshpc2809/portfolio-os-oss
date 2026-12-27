package com.portfolioos.android.data.drive

import io.ktor.client.HttpClient
import io.ktor.client.call.body
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.parameter
import io.ktor.client.statement.readRawBytes
import io.ktor.http.HttpHeaders
import io.ktor.http.isSuccess
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import javax.inject.Inject
import javax.inject.Singleton

@Serializable
data class DriveFileMetadata(
    val id: String,
    @SerialName("modifiedTime") val modifiedTime: String = "",
    @SerialName("md5Checksum") val md5Checksum: String = "",
    val size: String = "0"
)

@Serializable
data class DriveFilesListResponse(
    val files: List<DriveFileMetadata> = emptyList()
)

@Singleton
class DriveAppDataClient @Inject constructor(
    private val httpClient: HttpClient
) {
    companion object {
        const val SNAPSHOT_FILE_NAME = "portfolio_latest.posync"
        private const val FILES_ENDPOINT = "https://www.googleapis.com/drive/v3/files"
    }

    suspend fun findLatestSnapshotMetadata(accessToken: String): DriveFileMetadata? {
        val response = httpClient.get(FILES_ENDPOINT) {
            header(HttpHeaders.Authorization, "Bearer $accessToken")
            parameter("spaces", "appDataFolder")
            parameter("q", "name='$SNAPSHOT_FILE_NAME' and trashed=false")
            parameter("fields", "files(id,modifiedTime,md5Checksum,size)")
            parameter("pageSize", 1)
        }
        if (!response.status.isSuccess()) {
            throw IllegalStateException("Drive metadata query failed with HTTP ${response.status.value}")
        }
        val listResponse: DriveFilesListResponse = response.body()
        return listResponse.files.firstOrNull()
    }

    suspend fun downloadFileBytes(accessToken: String, fileId: String): ByteArray {
        val response = httpClient.get("$FILES_ENDPOINT/$fileId") {
            header(HttpHeaders.Authorization, "Bearer $accessToken")
            parameter("alt", "media")
        }
        if (!response.status.isSuccess()) {
            throw IllegalStateException("Drive media download failed with HTTP ${response.status.value}")
        }
        return response.readRawBytes()
    }
}
