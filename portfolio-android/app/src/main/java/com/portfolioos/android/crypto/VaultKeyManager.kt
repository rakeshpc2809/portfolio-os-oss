package com.portfolioos.android.crypto

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import androidx.datastore.core.DataStore
import com.google.protobuf.ByteString
import com.portfolioos.android.data.prefs.SyncMetadataPrefs
import com.portfolioos.sync.v1.PortfolioSnapshot
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import java.security.KeyStore
import java.security.SecureRandom
import java.util.Arrays
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import javax.inject.Inject
import javax.inject.Singleton

/**
 * Manages Android Keystore AES-256-GCM wrapping of the derived sync key and passphrase.
 * Never persists the raw passphrase in plaintext.
 */
@Singleton
class VaultKeyManager @Inject constructor(
    private val dataStore: DataStore<SyncMetadataPrefs>
) {

    companion object {
        private const val ANDROID_KEYSTORE = "AndroidKeyStore"
        private const val KEY_ALIAS = "posync_vault_key"
        private const val GCM_TAG_BITS = 128
    }

    val isVaultConfigured: Flow<Boolean> = dataStore.data.map { prefs ->
        !prefs.wrappedVaultKeyCiphertext.isEmpty || !prefs.wrappedPassphraseCiphertext.isEmpty
    }

    suspend fun configurePassphrase(passphrase: String) {
        require(passphrase.isNotBlank()) { "Passphrase must not be blank" }
        val salt = ByteArray(PosyncUnpacker.SALT_LENGTH).also { SecureRandom().nextBytes(it) }
        val passChars = passphrase.toCharArray()
        val derivedKey = PosyncUnpacker.deriveKey(passChars, salt)
        val rawKey = derivedKey.encoded
        val passBytes = passphrase.toByteArray(Charsets.UTF_8)

        try {
            val keystoreKey = getOrCreateKeystoreKey()
            val (keyIv, keyCipher) = wrapWithKeystore(keystoreKey, rawKey)
            val (passIv, passCipher) = wrapWithKeystore(keystoreKey, passBytes)

            dataStore.updateData { current ->
                current.toBuilder()
                    .setVaultSalt(ByteString.copyFrom(salt))
                    .setWrappedVaultKeyIv(ByteString.copyFrom(keyIv))
                    .setWrappedVaultKeyCiphertext(ByteString.copyFrom(keyCipher))
                    .setWrappedPassphraseIv(ByteString.copyFrom(passIv))
                    .setWrappedPassphraseCiphertext(ByteString.copyFrom(passCipher))
                    .build()
            }
        } finally {
            Arrays.fill(passChars, '\u0000')
            Arrays.fill(rawKey, 0.toByte())
            Arrays.fill(passBytes, 0.toByte())
        }
    }

    suspend fun clearVault() {
        dataStore.updateData { current ->
            current.toBuilder()
                .clearVaultSalt()
                .clearWrappedVaultKeyIv()
                .clearWrappedVaultKeyCiphertext()
                .clearWrappedPassphraseIv()
                .clearWrappedPassphraseCiphertext()
                .build()
        }
    }

    suspend fun unpackSnapshot(posyncBytes: ByteArray): PortfolioSnapshot {
        val prefs = dataStore.data.first()
        val header = PosyncUnpacker.parseHeader(posyncBytes)
        val keystoreKey = getOrCreateKeystoreKey()

        // Fast path: if cached derived key matches the snapshot salt, unwrap and decrypt directly
        if (!prefs.wrappedVaultKeyCiphertext.isEmpty &&
            prefs.vaultSalt.toByteArray().contentEquals(header.salt)
        ) {
            val rawKey = unwrapWithKeystore(
                keystoreKey,
                prefs.wrappedVaultKeyIv.toByteArray(),
                prefs.wrappedVaultKeyCiphertext.toByteArray()
            )
            val secretKey = SecretKeySpec(rawKey, "AES")
            return try {
                PosyncUnpacker.unpackWithDerivedKey(posyncBytes, secretKey, header)
            } finally {
                Arrays.fill(rawKey, 0.toByte())
            }
        }

        // Salt rotated on core-node publish: unwrap passphrase in memory, derive key for new salt, and cache wrapped key
        require(!prefs.wrappedPassphraseCiphertext.isEmpty) {
            "Vault passphrase not configured"
        }
        val passBytes = unwrapWithKeystore(
            keystoreKey,
            prefs.wrappedPassphraseIv.toByteArray(),
            prefs.wrappedPassphraseCiphertext.toByteArray()
        )
        val passChars = String(passBytes, Charsets.UTF_8).toCharArray()
        val derivedKey = try {
            PosyncUnpacker.deriveKey(passChars, header.salt)
        } finally {
            Arrays.fill(passBytes, 0.toByte())
            Arrays.fill(passChars, '\u0000')
        }

        val rawDerived = derivedKey.encoded
        return try {
            val snapshot = PosyncUnpacker.unpackWithDerivedKey(posyncBytes, derivedKey, header)
            val (newKeyIv, newKeyCipher) = wrapWithKeystore(keystoreKey, rawDerived)
            dataStore.updateData { current ->
                current.toBuilder()
                    .setVaultSalt(ByteString.copyFrom(header.salt))
                    .setWrappedVaultKeyIv(ByteString.copyFrom(newKeyIv))
                    .setWrappedVaultKeyCiphertext(ByteString.copyFrom(newKeyCipher))
                    .build()
            }
            snapshot
        } finally {
            Arrays.fill(rawDerived, 0.toByte())
        }
    }

    private fun getOrCreateKeystoreKey(): SecretKey {
        val keyStore = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        val existing = keyStore.getKey(KEY_ALIAS, null) as? SecretKey
        if (existing != null) return existing

        val keyGenerator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setUserAuthenticationRequired(false)
            .build()
        keyGenerator.init(spec)
        return keyGenerator.generateKey()
    }

    private fun wrapWithKeystore(key: SecretKey, plaintext: ByteArray): Pair<ByteArray, ByteArray> {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key)
        val ciphertext = cipher.doFinal(plaintext)
        return cipher.iv to ciphertext
    }

    private fun unwrapWithKeystore(key: SecretKey, iv: ByteArray, ciphertext: ByteArray): ByteArray {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(GCM_TAG_BITS, iv))
        return cipher.doFinal(ciphertext)
    }
}
