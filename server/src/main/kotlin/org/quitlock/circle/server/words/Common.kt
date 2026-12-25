/* Times and small words, as QuitLock's app says them. */
package org.quitlock.circle.server.words

import org.quitlock.core.DelayTier
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.Locale

private val UTC = DateTimeFormatter.ofPattern("d MMM yyyy, HH:mm 'UTC'", Locale.ENGLISH).withZone(ZoneOffset.UTC)

/** "24 Dec 2026, 14:03 UTC". The page's script turns it into the reader's own time. */
fun utc(ms: Long): String = UTC.format(Instant.ofEpochMilli(ms))

/** "1 d 3 h", "2 h 5 min", "40 s". */
fun duration(ms: Long): String {
    val seconds = (ms.coerceAtLeast(0) + 999) / 1000
    val d = seconds / 86_400
    val h = seconds % 86_400 / 3600
    val m = seconds % 3600 / 60
    val s = seconds % 60
    return when {
        d > 0 -> if (h > 0) "$d d $h h" else "$d d"
        h > 0 -> if (m > 0) "$h h $m min" else "$h h"
        m > 0 -> if (s > 0) "$m min $s s" else "$m min"
        else -> "$s s"
    }
}

fun tierName(tier: DelayTier): String = when (tier) {
    DelayTier.SHORT -> "short"
    DelayTier.MEDIUM -> "medium"
    DelayTier.LONG -> "long"
    DelayTier.VERY_LONG -> "very long"
}

/** "long · 1 d". */
fun tierText(tier: DelayTier): String = "${tierName(tier)} · ${duration(tier.millis)}"

/** "1 phone", "3 phones". */
fun count(n: Int, one: String, many: String = "${one}s"): String = if (n == 1) "1 $one" else "$n $many"

fun size(bytes: Long): String = when {
    bytes < 1024 -> "$bytes B"
    bytes < 1024 * 1024 -> "${bytes / 1024} KB"
    bytes < 1024L * 1024 * 1024 -> "%.1f MB".format(Locale.ENGLISH, bytes / 1024.0 / 1024.0)
    else -> "%.1f GB".format(Locale.ENGLISH, bytes / 1024.0 / 1024.0 / 1024.0)
}
