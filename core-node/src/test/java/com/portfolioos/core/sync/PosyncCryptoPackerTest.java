package com.portfolioos.core.sync;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.portfolioos.sync.v1.BucketAllocation;
import com.portfolioos.sync.v1.FundHolding;
import com.portfolioos.sync.v1.PortfolioSnapshot;
import com.portfolioos.sync.v1.PortfolioSummary;
import com.portfolioos.sync.v1.RebalanceAction;
import com.portfolioos.sync.v1.TaxHarvestSummary;
import com.portfolioos.sync.v1.TaxLot;
import org.junit.jupiter.api.Test;

import javax.crypto.AEADBadTagException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HexFormat;

import static org.junit.jupiter.api.Assertions.*;

public class PosyncCryptoPackerTest {

    private static final char[] TEST_PASSPHRASE = "test-vector-passphrase".toCharArray();
    private static final byte[] FIXED_SALT = HexFormat.of().parseHex("00112233445566778899aabbccddeeff");
    private static final byte[] FIXED_IV = HexFormat.of().parseHex("0102030405060708090a0b0c");

    public static PortfolioSnapshot buildSampleSnapshot() {
        return PortfolioSnapshot.newBuilder()
            .setSchemaVersion(1)
            .setGeneratedAtIso("2026-12-07T18:00:00Z")
            .setSourceLedgerHmac("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
            .setSummary(PortfolioSummary.newBuilder()
                .setTotalInvestedInr("1000000.00")
                .setCurrentValueInr("1250000.00")
                .setAbsoluteReturnInr("250000.00")
                .setXirrPct("14.25")
                .setAthCorpusInr("1275000.00")
                .setDrawdownFromAthPct("-1.96")
                .setDriftStatus("NOMINAL")
                .build())
            .addBuckets(BucketAllocation.newBuilder()
                .setBucketId("EQUITY_CORE")
                .setDisplayName("Equity Core")
                .setTargetPct("65.00")
                .setActualPct("64.00")
                .setBandLowPct("58.00")
                .setBandHighPct("72.00")
                .setDriftInr("-12500.00")
                .setBreached(false)
                .build())
            .addHoldings(FundHolding.newBuilder()
                .setIsin("INF879O01027")
                .setSchemeName("Parag Parikh Flexi Cap Fund Direct Growth")
                .setBucketId("EQUITY_CORE")
                .setAssetClass("EQUITY")
                .setUnits("10000.1234")
                .setAvgNav("80.0000")
                .setLatestNav("90.0000")
                .setNavDate("2026-12-06")
                .setInvestedInr("800009.87")
                .setCurrentValueInr("900011.11")
                .setUnrealizedGainInr("100001.24")
                .setXirrPct("15.10")
                .setIsLegacyExit(false)
                .build())
            .addTaxLots(TaxLot.newBuilder()
                .setLotId("LOT-001")
                .setIsin("INF879O01027")
                .setSchemeName("Parag Parikh Flexi Cap Fund Direct Growth")
                .setPurchaseDate("2024-01-15")
                .setUnits("10000.1234")
                .setCostPerUnit("80.0000")
                .setEffectiveCostPerUnit("80.0000")
                .setCurrentValueInr("900011.11")
                .setUnrealizedGainInr("100001.24")
                .setTaxBucket("LTCG_112A")
                .setDaysToLtcg(0)
                .build())
            .setTaxSummary(TaxHarvestSummary.newBuilder()
                .setFinancialYear("FY2026-27")
                .setRealizedLtcg112AInr("25000.00")
                .setExemptionLimit112AInr("125000.00")
                .setRemainingExemptionInr("100000.00")
                .setRealizedStcg111AInr("0.00")
                .setHarvestableLtcgInr("100000.00")
                .setHarvestableLossInr("0.00")
                .build())
            .addRebalanceActions(RebalanceAction.newBuilder()
                .setIsin("INF879O01027")
                .setSchemeName("Parag Parikh Flexi Cap Fund Direct Growth")
                .setActionType("BUY_SIP_TOPUP")
                .setAmountInr("12500.00")
                .setReason("Top-up Core Equity toward 65% target")
                .build())
            .build();
    }

    @Test
    void roundTripPackAndUnpackMatchesGoldenVector() throws Exception {
        PortfolioSnapshot snapshot = buildSampleSnapshot();
        byte[] packed = PosyncCryptoPacker.pack(snapshot, TEST_PASSPHRASE, FIXED_SALT, FIXED_IV);

        // Verify header layout
        assertEquals((byte) 'P', packed[0]);
        assertEquals((byte) 'O', packed[1]);
        assertEquals((byte) 'S', packed[2]);
        assertEquals((byte) 'Y', packed[3]);
        assertEquals((byte) 'N', packed[4]);
        assertEquals((byte) 'C', packed[5]);
        assertEquals(PosyncCryptoPacker.FORMAT_VERSION_1, packed[6]);

        PortfolioSnapshot unpacked = PosyncCryptoPacker.unpack(packed, TEST_PASSPHRASE);
        assertEquals(snapshot, unpacked);

        Path vectorPath = Path.of("../test-vectors/posync_v1_vector.json");
        if (!Files.exists(vectorPath)) {
            vectorPath = Path.of("test-vectors/posync_v1_vector.json");
        }
        assertTrue(Files.exists(vectorPath), "Golden vector file must exist at test-vectors/posync_v1_vector.json");

        JsonNode vector = new ObjectMapper().readTree(Files.readString(vectorPath));
        String expectedPosyncHex = vector.get("posync_hex").asText();
        String expectedProtoHex = vector.get("proto_hex").asText();

        assertEquals(expectedProtoHex, HexFormat.of().formatHex(snapshot.toByteArray()));
        assertEquals(expectedPosyncHex, HexFormat.of().formatHex(packed));

        PortfolioSnapshot fromVector = PosyncCryptoPacker.unpack(
            HexFormat.of().parseHex(expectedPosyncHex),
            vector.get("passphrase").asText().toCharArray()
        );
        assertEquals(snapshot, fromVector);
    }

    @Test
    void tamperingHeaderOrCiphertextThrowsAeadBadTagException() throws Exception {
        PortfolioSnapshot snapshot = buildSampleSnapshot();
        byte[] packed = PosyncCryptoPacker.pack(snapshot, TEST_PASSPHRASE, FIXED_SALT, FIXED_IV);

        // Tamper with salt, IV, and length bytes in header (7..38)
        for (int idx : new int[]{7, 15, 22, 23, 30, 34, 35, 38}) {
            byte[] tampered = packed.clone();
            tampered[idx] ^= (byte) 0x01;
            assertThrows(AEADBadTagException.class, () -> PosyncCryptoPacker.unpack(tampered, TEST_PASSPHRASE),
                "Expected AEADBadTagException when tampering header byte " + idx);
        }

        // Tamper with ciphertext and GCM tag (39..end)
        for (int idx : new int[]{39, packed.length - 17, packed.length - 1}) {
            byte[] tampered = packed.clone();
            tampered[idx] ^= (byte) 0x80;
            assertThrows(AEADBadTagException.class, () -> PosyncCryptoPacker.unpack(tampered, TEST_PASSPHRASE),
                "Expected AEADBadTagException when tampering ciphertext byte " + idx);
        }
    }

    @Test
    void wrongPassphraseThrowsAeadBadTagException() throws Exception {
        PortfolioSnapshot snapshot = buildSampleSnapshot();
        byte[] packed = PosyncCryptoPacker.pack(snapshot, TEST_PASSPHRASE, FIXED_SALT, FIXED_IV);

        assertThrows(AEADBadTagException.class, () ->
            PosyncCryptoPacker.unpack(packed, "wrong-passphrase".toCharArray())
        );
    }

    @Test
    void unsupportedFormatVersionFailsFastBeforeDecryption() throws Exception {
        PortfolioSnapshot snapshot = buildSampleSnapshot();
        byte[] packed = PosyncCryptoPacker.pack(snapshot, TEST_PASSPHRASE, FIXED_SALT, FIXED_IV);
        packed[6] = 0x02;

        IllegalArgumentException ex = assertThrows(IllegalArgumentException.class, () ->
            PosyncCryptoPacker.unpack(packed, TEST_PASSPHRASE)
        );
        assertTrue(ex.getMessage().contains("0x02"));
    }
}
