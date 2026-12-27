package com.portfolioos.android.crypto

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import javax.crypto.AEADBadTagException

class PosyncUnpackerTest {

    private fun loadVector(): Pair<String, ByteArray> {
        val jsonText = javaClass.classLoader!!
            .getResourceAsStream("posync_v1_vector.json")!!
            .bufferedReader()
            .use { it.readText() }
        val obj = Json.parseToJsonElement(jsonText).jsonObject
        val passphrase = obj["passphrase"]!!.jsonPrimitive.content
        val posyncHex = obj["posync_hex"]!!.jsonPrimitive.content
        val expectedProtoHex = obj["proto_hex"]!!.jsonPrimitive.content
        val snapshot = PosyncUnpacker.unpack(hexToBytes(posyncHex), passphrase.toCharArray())
        assertArrayEquals(hexToBytes(expectedProtoHex), snapshot.toByteArray())
        return passphrase to hexToBytes(posyncHex)
    }

    @Test
    fun `decrypts Phase 1 golden vector with exact field parity`() {
        val jsonText = javaClass.classLoader!!
            .getResourceAsStream("posync_v1_vector.json")!!
            .bufferedReader()
            .use { it.readText() }
        val obj = Json.parseToJsonElement(jsonText).jsonObject
        val passphrase = obj["passphrase"]!!.jsonPrimitive.content
        val posyncBytes = hexToBytes(obj["posync_hex"]!!.jsonPrimitive.content)

        val snapshot = PosyncUnpacker.unpack(posyncBytes, passphrase.toCharArray())

        assertEquals(1, snapshot.schemaVersion)
        assertEquals("1000000.00", snapshot.summary.totalInvestedInr)
        assertEquals("1250000.00", snapshot.summary.currentValueInr)
        assertEquals("NOMINAL", snapshot.summary.driftStatus)
        assertEquals(1, snapshot.holdingsCount)
        assertEquals("INF879O01027", snapshot.getHoldings(0).isin)
        assertEquals("10000.1234", snapshot.getHoldings(0).units)
        assertEquals("LTCG_112A", snapshot.getTaxLots(0).taxBucket)
    }

    @Test
    fun `tampering header throws AEADBadTagException`() {
        val (passphrase, posyncBytes) = loadVector()
        for (idx in listOf(7, 15, 23, 35, 38)) {
            val tampered = posyncBytes.clone()
            tampered[idx] = (tampered[idx].toInt() xor 0x01).toByte()
            assertThrows(AEADBadTagException::class.java) {
                PosyncUnpacker.unpack(tampered, passphrase.toCharArray())
            }
        }
    }

    @Test
    fun `tampering ciphertext throws AEADBadTagException`() {
        val (passphrase, posyncBytes) = loadVector()
        val tampered = posyncBytes.clone()
        tampered[40] = (tampered[40].toInt() xor 0x80).toByte()
        assertThrows(AEADBadTagException::class.java) {
            PosyncUnpacker.unpack(tampered, passphrase.toCharArray())
        }
    }

    @Test
    fun `wrong passphrase throws AEADBadTagException`() {
        val (_, posyncBytes) = loadVector()
        assertThrows(AEADBadTagException::class.java) {
            PosyncUnpacker.unpack(posyncBytes, "wrong-passphrase".toCharArray())
        }
    }

    @Test
    fun `unsupported format version fails fast before decryption`() {
        val (passphrase, posyncBytes) = loadVector()
        val badVersion = posyncBytes.clone()
        badVersion[6] = 0x02
        val ex = assertThrows(IllegalArgumentException::class.java) {
            PosyncUnpacker.unpack(badVersion, passphrase.toCharArray())
        }
        assertTrue(ex.message!!.contains("0x02"))
    }

    private fun hexToBytes(hex: String): ByteArray {
        val result = ByteArray(hex.length / 2)
        for (i in result.indices) {
            val idx = i * 2
            result[i] = hex.substring(idx, idx + 2).toInt(16).toByte()
        }
        return result
    }
}
