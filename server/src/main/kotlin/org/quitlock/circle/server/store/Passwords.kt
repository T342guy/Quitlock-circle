/* Web passwords, hashed with QuitLock's own Argon2id (`SecretHasher`). */
package org.quitlock.circle.server.store

import org.quitlock.core.Bytes
import org.quitlock.core.SecretHasher
import java.security.MessageDigest
import java.security.SecureRandom
import java.text.Normalizer
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit

/** A password as stored. */
data class StoredPassword(val salt: Bytes, val hash: Bytes, val memoryKib: Int, val passes: Int)

class Passwords(
    /** 64 MiB and 3 passes, as QuitLock uses for a key. Tests use less. */
    private val memoryKib: Int = 64 * 1024,
    private val passes: Int = 3,
) {
    private val hasher = SecretHasher()
    private val random = SecureRandom()

    /** Each hash takes 64 MiB: only this many at once, so that sign-ins cannot use up the memory. */
    private val atOnce = Semaphore(2, true)

    fun create(password: String): StoredPassword {
        val salt = ByteArray(16).also(random::nextBytes)
        return StoredPassword(Bytes(salt), derive(password, salt, memoryKib, passes), memoryKib, passes)
    }

    /** Whether [password] is [stored]. With nothing stored it takes just as long, so time does not tell who exists. */
    fun matches(stored: StoredPassword?, password: String): Boolean {
        val against = stored ?: NOBODY.copy(memoryKib = memoryKib, passes = passes)
        val derived = derive(password, against.salt.toByteArray(), against.memoryKib, against.passes)
        return MessageDigest.isEqual(derived.toByteArray(), against.hash.toByteArray()) && stored != null
    }

    private fun derive(password: String, salt: ByteArray, memoryKib: Int, passes: Int): Bytes {
        if (!atOnce.tryAcquire(10, TimeUnit.SECONDS)) throw PlainProblem("The server is busy. Try again in a moment.")
        try {
            return hasher.derive(normal(password), salt, memoryKib, passes)
        } finally {
            atOnce.release()
        }
    }

    companion object {
        const val MIN = 12
        const val MAX = 200
        private val NOBODY = StoredPassword(Bytes(ByteArray(16)), Bytes(ByteArray(32)), 0, 0)

        /** The same password typed on two keyboards may differ in bytes. */
        private fun normal(password: String) = Normalizer.normalize(password, Normalizer.Form.NFKC)

        /** What is wrong with [password] as a new one, in plain words, or null. */
        fun problem(password: String, nickname: String): String? = when {
            password.length < MIN -> "Use at least $MIN characters. A few words in a row work well."
            password.length > MAX -> "Use at most $MAX characters."
            password.toSet().size < 5 -> "Use more different characters."
            nickname.length >= 3 && password.lowercase().replace(nickname.lowercase(), "").length < MIN / 2 ->
                "Leave your name out of the password."
            else -> null
        }
    }
}
