package com.portfolioos.core.sync;

import com.github.luben.zstd.Zstd;
import com.google.protobuf.InvalidProtocolBufferException;
import com.portfolioos.sync.v1.PortfolioSnapshot;

import javax.crypto.Cipher;
import javax.crypto.SecretKeyFactory;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.PBEKeySpec;
import javax.crypto.spec.SecretKeySpec;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.SecureRandom;
import java.util.Arrays;

/**
 * Deterministic binary packer and AES-256-GCM + Zstd crypto envelope for {@link PortfolioSnapshot}.
 *
 * <p>Envelope Layout (Big-Endian):
 * <ul>
 *   <li>0..5 (6B): Magic ASCII "POSYNC"</li>
 *   <li>6 (1B): Format version (0x01)</li>
 *   <li>7..22 (16B): CSPRNG salt</li>
 *   <li>23..34 (12B): CSPRNG iv</li>
 *   <li>35..38 (4B): uint32 length of ciphertext_and_tag</li>
 *   <li>39..end: AES-256-GCM(Zstd.compress(protoBytes)) + 16B GCM auth tag</li>
 * </ul>
 * Bytes 0..38 are bound as Additional Authenticated Data (AAD).
 */
public final class PosyncCryptoPacker {

    public static final byte[] MAGIC = "POSYNC".getBytes(StandardCharsets.US_ASCII);
    public static final byte FORMAT_VERSION_1 = 0x01;
    public static final int HEADER_LENGTH = 39;
    public static final int SALT_LENGTH = 16;
    public static final int IV_LENGTH = 12;
    public static final int GCM_TAG_BITS = 128;
    public static final int GCM_TAG_BYTES = 16;
    public static final int PBKDF2_ITERATIONS = 600_000;
    public static final int AES_KEY_BITS = 256;
    private static final int MAX_DECOMPRESSED_BYTES = 64 * 1024 * 1024; // 64 MiB safety cap

    private static final SecureRandom SECURE_RANDOM = new SecureRandom();

    private PosyncCryptoPacker() {}

    public static byte[] pack(PortfolioSnapshot snapshot, char[] passphrase) throws GeneralSecurityException {
        if (snapshot == null) {
            throw new IllegalArgumentException("PortfolioSnapshot must not be null");
        }
        byte[] salt = new byte[SALT_LENGTH];
        byte[] iv = new byte[IV_LENGTH];
        SECURE_RANDOM.nextBytes(salt);
        SECURE_RANDOM.nextBytes(iv);
        return pack(snapshot, passphrase, salt, iv);
    }

    public static byte[] pack(PortfolioSnapshot snapshot, char[] passphrase, byte[] salt, byte[] iv)
        throws GeneralSecurityException {
        if (snapshot == null) {
            throw new IllegalArgumentException("PortfolioSnapshot must not be null");
        }
        if (passphrase == null || passphrase.length == 0) {
            throw new IllegalArgumentException("Passphrase must not be null or empty");
        }
        if (salt == null || salt.length != SALT_LENGTH) {
            throw new IllegalArgumentException("Salt must be exactly " + SALT_LENGTH + " bytes");
        }
        if (iv == null || iv.length != IV_LENGTH) {
            throw new IllegalArgumentException("IV must be exactly " + IV_LENGTH + " bytes");
        }

        byte[] protoBytes = snapshot.toByteArray();
        byte[] compressed = Zstd.compress(protoBytes);

        byte[] keyBytes = deriveKey(passphrase, salt);
        try {
            SecretKeySpec keySpec = new SecretKeySpec(keyBytes, "AES");
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(Cipher.ENCRYPT_MODE, keySpec, new GCMParameterSpec(GCM_TAG_BITS, iv));

            // Compute ciphertext length ahead of time: AES-GCM output = plaintext + 16B tag
            int ciphertextAndTagLen = compressed.length + GCM_TAG_BYTES;
            byte[] header = buildHeader(salt, iv, ciphertextAndTagLen);
            cipher.updateAAD(header);

            byte[] ciphertextAndTag = cipher.doFinal(compressed);
            if (ciphertextAndTag.length != ciphertextAndTagLen) {
                throw new IllegalStateException("Unexpected GCM output length: " + ciphertextAndTag.length);
            }

            byte[] envelope = new byte[HEADER_LENGTH + ciphertextAndTag.length];
            System.arraycopy(header, 0, envelope, 0, HEADER_LENGTH);
            System.arraycopy(ciphertextAndTag, 0, envelope, HEADER_LENGTH, ciphertextAndTag.length);
            return envelope;
        } finally {
            Arrays.fill(keyBytes, (byte) 0);
        }
    }

    public static PortfolioSnapshot unpack(byte[] posyncBytes, char[] passphrase)
        throws GeneralSecurityException, InvalidProtocolBufferException {
        if (posyncBytes == null || posyncBytes.length < HEADER_LENGTH + GCM_TAG_BYTES) {
            throw new IllegalArgumentException("POSYNC payload is too short");
        }
        if (passphrase == null || passphrase.length == 0) {
            throw new IllegalArgumentException("Passphrase must not be null or empty");
        }

        // Fail fast on invalid magic or unsupported format version before key derivation / decryption
        for (int i = 0; i < MAGIC.length; i++) {
            if (posyncBytes[i] != MAGIC[i]) {
                throw new IllegalArgumentException("Invalid POSYNC magic header");
            }
        }
        byte version = posyncBytes[6];
        if (version != FORMAT_VERSION_1) {
            throw new IllegalArgumentException("Unsupported POSYNC format version: 0x" + String.format("%02X", version));
        }

        byte[] header = Arrays.copyOfRange(posyncBytes, 0, HEADER_LENGTH);
        byte[] salt = Arrays.copyOfRange(posyncBytes, 7, 7 + SALT_LENGTH);
        byte[] iv = Arrays.copyOfRange(posyncBytes, 23, 23 + IV_LENGTH);
        long declaredCipherLen = Integer.toUnsignedLong(
            ByteBuffer.wrap(header, 35, 4).order(ByteOrder.BIG_ENDIAN).getInt()
        );

        byte[] keyBytes = deriveKey(passphrase, salt);
        try {
            SecretKeySpec keySpec = new SecretKeySpec(keyBytes, "AES");
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(Cipher.DECRYPT_MODE, keySpec, new GCMParameterSpec(GCM_TAG_BITS, iv));
            cipher.updateAAD(header);

            byte[] compressed = cipher.doFinal(posyncBytes, HEADER_LENGTH, posyncBytes.length - HEADER_LENGTH);
            if (declaredCipherLen != (long) (posyncBytes.length - HEADER_LENGTH)) {
                throw new IllegalArgumentException("Header ciphertext length mismatch");
            }

            long decompressedSize = Zstd.getFrameContentSize(compressed);
            if (decompressedSize < 0 || decompressedSize > MAX_DECOMPRESSED_BYTES) {
                throw new IllegalArgumentException("Invalid or oversized Zstd frame: " + decompressedSize);
            }
            byte[] protoBytes = Zstd.decompress(compressed, (int) decompressedSize);
            return PortfolioSnapshot.parseFrom(protoBytes);
        } finally {
            Arrays.fill(keyBytes, (byte) 0);
        }
    }

    private static byte[] buildHeader(byte[] salt, byte[] iv, int ciphertextAndTagLen) {
        ByteBuffer buf = ByteBuffer.allocate(HEADER_LENGTH).order(ByteOrder.BIG_ENDIAN);
        buf.put(MAGIC);
        buf.put(FORMAT_VERSION_1);
        buf.put(salt);
        buf.put(iv);
        buf.putInt(ciphertextAndTagLen);
        return buf.array();
    }

    private static byte[] deriveKey(char[] passphrase, byte[] salt) throws GeneralSecurityException {
        PBEKeySpec spec = new PBEKeySpec(passphrase, salt, PBKDF2_ITERATIONS, AES_KEY_BITS);
        try {
            SecretKeyFactory factory = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256");
            return factory.generateSecret(spec).getEncoded();
        } finally {
            spec.clearPassword();
        }
    }
}
