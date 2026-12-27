package com.portfolioos.android.crypto

import com.github.luben.zstd.Zstd
import com.portfolioos.sync.v1.PortfolioSnapshot
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.GeneralSecurityException
import java.util.Arrays
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec

/**
 * Unpacks and verifies `.posync` v1 binary envelopes produced by `core-node`.
 *
 * Envelope Layout (Big-Endian):
 * - 0..5   (6B): Magic ASCII "POSYNC"
 * - 6      (1B): Format version (0x01)
 * - 7..22 (16B): Salt
 * - 23..34(12B): GCM IV
 * - 35..38 (4B): uint32 ciphertext_and_tag length (<= 5 MiB)
 * - 39..end    : AES-256-GCM(Zstd.compress(protoBytes)) + 16B GCM auth tag
 */
object PosyncUnpacker {

    val MAGIC: ByteArray = "POSYNC".toByteArray(Charsets.US_ASCII)
    const val FORMAT_VERSION_1: Byte = 0x01
    const val HEADER_LENGTH: Int = 39
    const val SALT_LENGTH: Int = 16
    const val IV_LENGTH: Int = 12
    const val GCM_TAG_BITS: Int = 128
    const val GCM_TAG_BYTES: Int = 16
    const val PBKDF2_ITERATIONS: Int = 600_000
    const val AES_KEY_BITS: Int = 256
    const val MAX_CIPHERTEXT_BYTES: Long = 5_242_880L // 5 MiB
    const val MAX_DECOMPRESSED_BYTES: Long = 10_485_760L // 10 MiB

    data class ParsedHeader(
        val headerBytes: ByteArray,
        val salt: ByteArray,
        val iv: ByteArray,
        val ciphertextLength: Long
    )

    fun parseHeader(bytes: ByteArray): ParsedHeader {
        require(bytes.size >= HEADER_LENGTH + GCM_TAG_BYTES) {
            "POSYNC payload too short: ${bytes.size} bytes"
        }
        for (i in MAGIC.indices) {
            require(bytes[i] == MAGIC[i]) {
                "Invalid POSYNC magic header"
            }
        }
        val version = bytes[6]
        require(version == FORMAT_VERSION_1) {
            "Unsupported POSYNC format version: 0x%02X".format(version)
        }

        require(bytes.size - HEADER_LENGTH <= MAX_CIPHERTEXT_BYTES) {
            "POSYNC payload exceeds maximum size: ${bytes.size - HEADER_LENGTH}"
        }
        val header = bytes.copyOfRange(0, HEADER_LENGTH)
        val salt = bytes.copyOfRange(7, 7 + SALT_LENGTH)
        val iv = bytes.copyOfRange(23, 23 + IV_LENGTH)
        val ciphertextLen = ByteBuffer.wrap(header, 35, 4)
            .order(ByteOrder.BIG_ENDIAN)
            .int
            .toLong() and 0xFFFFFFFFL

        return ParsedHeader(header, salt, iv, ciphertextLen)
    }

    @Throws(GeneralSecurityException::class)
    fun deriveKey(passphrase: CharArray, salt: ByteArray): SecretKeySpec {
        require(passphrase.isNotEmpty()) { "Passphrase must not be empty" }
        require(salt.size == SALT_LENGTH) { "Salt must be $SALT_LENGTH bytes" }
        val spec = PBEKeySpec(passphrase, salt, PBKDF2_ITERATIONS, AES_KEY_BITS)
        val factory = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256")
        val keyBytes = factory.generateSecret(spec).encoded
        spec.clearPassword()
        return try {
            SecretKeySpec(keyBytes, "AES")
        } finally {
            Arrays.fill(keyBytes, 0.toByte())
        }
    }

    @Throws(GeneralSecurityException::class)
    fun unpack(bytes: ByteArray, passphrase: CharArray): PortfolioSnapshot {
        val header = parseHeader(bytes)
        val key = deriveKey(passphrase, header.salt)
        return unpackWithDerivedKey(bytes, key, header)
    }

    @Throws(GeneralSecurityException::class)
    fun unpackWithDerivedKey(
        bytes: ByteArray,
        aesKey: SecretKey,
        preParsedHeader: ParsedHeader? = null
    ): PortfolioSnapshot {
        val header = preParsedHeader ?: parseHeader(bytes)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, aesKey, GCMParameterSpec(GCM_TAG_BITS, header.iv))
        cipher.updateAAD(header.headerBytes)

        val compressed = cipher.doFinal(bytes, HEADER_LENGTH, bytes.size - HEADER_LENGTH)
        require(header.ciphertextLength == (bytes.size - HEADER_LENGTH).toLong()) {
            "POSYNC header ciphertext length mismatch"
        }

        val decompressedSize = Zstd.getFrameContentSize(compressed)
        require(decompressedSize in 0..MAX_DECOMPRESSED_BYTES) {
            "Invalid or oversized Zstd frame: $decompressedSize"
        }
        val protoBytes = Zstd.decompress(compressed, decompressedSize.toInt())
        return PortfolioSnapshot.parseFrom(protoBytes)
    }
}
