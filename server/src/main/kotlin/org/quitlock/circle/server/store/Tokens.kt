/* Secrets the server gives out: in cookies, links and one-time codes. Only their hashes are stored. */
package org.quitlock.circle.server.store

import org.quitlock.core.Bytes
import org.quitlock.core.sha256
import java.security.SecureRandom
import java.util.Base64

class Tokens(private val random: SecureRandom = SecureRandom()) {
    /** 256 random bits, for a cookie or a link. */
    fun token(): String = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes(32))

    /** A code to type by hand, such as `K7QM-2XHD`: 40 random bits, for an hour, with slowed-down guessing. */
    fun code(): String = bytes(8).map { ALPHABET[it.toInt() and 31] }.joinToString("").chunked(4).joinToString("-")

    /** An ID that says nothing about what it names. */
    fun id(): String = bytes(10).let { Bytes(it).toHex() }

    private fun bytes(count: Int) = ByteArray(count).also(random::nextBytes)

    companion object {
        /** No 0, O, 1 or I, which people mix up. */
        private const val ALPHABET = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ"

        fun hash(token: String): Bytes = sha256(token.toByteArray(Charsets.UTF_8))

        /** A code as stored, whatever case or spacing it was typed in. */
        fun hashCode(typed: String): Bytes = hash(typed.uppercase().filter(Char::isLetterOrDigit))
    }
}
