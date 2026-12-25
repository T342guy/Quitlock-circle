/*
 * Showing that a browser holds the key it registers. The words name this
 * server and the account, and the prefix differs from the one over bundles,
 * so the proof is worth nothing anywhere else (web/keys.js, `proveKey`).
 */
package org.quitlock.circle.server

import org.bouncycastle.math.ec.rfc8032.Ed25519
import org.quitlock.circle.protocol.ServerAddress
import org.quitlock.core.Bytes

object KeyProof {
    private val PREFIX = "QuitLock circle key v1".toByteArray(Charsets.US_ASCII) + byteArrayOf(0)

    fun words(server: ServerAddress, accountId: String): String = "${server.name} $accountId"

    fun holds(server: ServerAddress, accountId: String, key: Bytes, proof: Bytes): Boolean {
        val message = PREFIX + words(server, accountId).toByteArray(Charsets.UTF_8)
        return try {
            Ed25519.validatePublicKeyFull(key.toByteArray(), 0) &&
                Ed25519.verify(proof.toByteArray(), 0, key.toByteArray(), 0, message, 0, message.size)
        } catch (e: RuntimeException) {
            false // Bytes that are no public key.
        }
    }
}
