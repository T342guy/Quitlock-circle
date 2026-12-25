/* What a phone remembers of the group it joined (docs/protocol.md, "On the phone"). */
package org.quitlock.circle.protocol

import org.quitlock.core.Bytes

/** A leader the phone knows, with the name they had before, so a rename is seen. */
data class KnownLeader(val leader: Leader, val formerly: String? = null)

/** Everything the link stores. [seed] is secret: private storage only, never in a backup or a log. */
data class LinkState(
    val server: ServerAddress,
    val alias: String,
    val seed: Bytes,
    /** False while a leader has yet to accept the phone. */
    val joined: Boolean = false,
    val seq: Long = 0,
    val group: String = "",
    val leaders: List<KnownLeader> = emptyList(),
    /** What the group sent and the member has not answered. */
    val inbox: List<Item> = emptyList(),
    /** Answers the server has not heard yet. */
    val answers: List<Answer> = emptyList(),
    /** The first history entry the server lacks. */
    val historyFrom: Long = 0,
    /** Unix milliseconds of the last sync that worked. */
    val lastSync: Long? = null,
    /** Why the last sync failed, or null if it did not. */
    val lastError: String? = null,
) {
    /** What the member reads out to a leader while joining. */
    val joinCode: String get() = joinCode(key.publicKey)
    internal val key: LinkKey get() = checkNotNull(LinkKey.fromSeed(seed.toByteArray())) { "the stored link key is damaged" }

    fun leader(id: String?): KnownLeader? = leaders.firstOrNull { it.leader.id == id }

    /** Never the key, should this ever be logged by mistake. */
    override fun toString() = "LinkState(joined=$joined, inbox=${inbox.size}, answers=${answers.size})"
}

/** Durable storage for the link. [save] must be atomic; null means the phone is in no group. */
interface LinkStore {
    fun load(): LinkState?
    fun save(state: LinkState?)
}
