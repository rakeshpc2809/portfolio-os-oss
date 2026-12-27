package com.portfolioos.android.ui.util

import java.math.BigDecimal
import java.math.RoundingMode
import java.time.Duration
import java.time.Instant

/**
 * Exact-decimal Indian Rupee (lakhs/crores) formatter.
 * Never converts monetary strings to Float or Double.
 */
object InrFormatter {

    fun formatInr(rawDecimal: String?, includeDecimals: Boolean = false, signed: Boolean = false): String {
        val bd = parseDecimal(rawDecimal)
        val isNegative = bd.signum() < 0
        val absVal = bd.abs()
        val scaled = if (includeDecimals) {
            absVal.setScale(2, RoundingMode.HALF_UP)
        } else {
            absVal.setScale(0, RoundingMode.HALF_UP)
        }
        val plain = scaled.toPlainString()
        val parts = plain.split(".")
        val intPart = parts[0]
        val grouped = groupIndianDigits(intPart)
        val numberStr = if (parts.size > 1) "$grouped.${parts[1]}" else grouped

        val prefix = when {
            isNegative -> "-₹"
            signed && bd.signum() > 0 -> "+₹"
            else -> "₹"
        }
        return "$prefix$numberStr"
    }

    fun formatPct(rawDecimal: String?, signed: Boolean = false): String {
        val bd = parseDecimal(rawDecimal).setScale(2, RoundingMode.HALF_UP)
        val prefix = if (signed && bd.signum() > 0) "+" else ""
        return "$prefix${bd.toPlainString()}%"
    }

    fun parseDecimal(raw: String?): BigDecimal {
        if (raw.isNullOrBlank()) return BigDecimal.ZERO
        return try {
            BigDecimal(raw.trim())
        } catch (_: NumberFormatException) {
            BigDecimal.ZERO
        }
    }

    fun isPositiveOrZero(raw: String?): Boolean = parseDecimal(raw).signum() >= 0

    fun formatRelativeSyncStatus(lastSyncedIso: String?, isOnline: Boolean): String {
        if (lastSyncedIso.isNullOrBlank()) {
            return if (isOnline) "Not synced yet" else "Offline · No cached snapshot"
        }
        val relative = try {
            val then = Instant.parse(lastSyncedIso)
            val mins = Duration.between(then, Instant.now()).toMinutes().coerceAtLeast(0)
            when {
                mins < 1 -> "just now"
                mins < 60 -> "${mins}m ago"
                mins < 1440 -> "${mins / 60}h ago"
                else -> "${mins / 1440}d ago"
            }
        } catch (_: Exception) {
            lastSyncedIso.take(16)
        }
        return if (isOnline) {
            "Synced $relative"
        } else {
            "Offline · Cached $relative"
        }
    }

    private fun groupIndianDigits(digits: String): String {
        if (digits.length <= 3) return digits
        val lastThree = digits.takeLast(3)
        val remaining = digits.dropLast(3)
        val sb = StringBuilder()
        var idx = remaining.length
        while (idx > 0) {
            val start = (idx - 2).coerceAtLeast(0)
            if (sb.isNotEmpty()) sb.insert(0, ',')
            sb.insert(0, remaining.substring(start, idx))
            idx -= 2
        }
        return "$sb,$lastThree"
    }
}
