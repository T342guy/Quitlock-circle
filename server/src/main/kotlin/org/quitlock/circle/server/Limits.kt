/* Slowing down guesses and floods. Kept in memory: a restart forgets them, which costs little. */
package org.quitlock.circle.server

import org.quitlock.core.SecretRules

/** A map that forgets what was used longest ago, so that strangers cannot fill the memory. */
private class Recent<V>(private val most: Int = 10_000) : LinkedHashMap<String, V>(16, 0.75f, true) {
    override fun removeEldestEntry(eldest: Map.Entry<String, V>) = size > most
}

/** Wrong guesses wait as they do for a phone PIN: five are free, then 30 seconds, doubling, up to an hour. */
class Guesses(private val now: () -> Long) {
    private class Wrong(val count: Int, val until: Long)
    private val wrong = Recent<Wrong>()

    /** How long [key] must wait before the next try, or 0. */
    @Synchronized
    fun waitMs(key: String): Long = ((wrong[key]?.until ?: 0) - now()).coerceAtLeast(0)

    @Synchronized
    fun failed(key: String) {
        val count = (wrong[key]?.count ?: 0) + 1
        wrong[key] = Wrong(count, now() + SecretRules.waitAfter(count))
    }

    @Synchronized
    fun worked(key: String) {
        wrong.remove(key)
    }
}

/** At most [most] in each [perMs]. */
class Rate(private val most: Int, private val perMs: Long, private val now: () -> Long) {
    private class Window(val start: Long, var count: Int)
    private val windows = Recent<Window>()

    @Synchronized
    fun allows(key: String): Boolean {
        val window = windows[key]?.takeIf { now() - it.start < perMs } ?: Window(now(), 0).also { windows[key] = it }
        window.count++
        return window.count <= most
    }
}
