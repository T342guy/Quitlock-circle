/*
 * What waits for a phone: things its member accepts or declines there, and
 * leaders' signatures for the change already waiting on it.
 */
package org.quitlock.circle.server.store

import dev.t342.tracemark.logger
import org.quitlock.circle.protocol.Answer
import org.quitlock.circle.protocol.Item
import org.quitlock.core.Bytes
import org.quitlock.core.Envelope
import org.quitlock.core.SignatureEntry
import org.quitlock.core.keyId
import org.quitlock.core.sha256

private val trace = logger("store.Mailbox")

/** An item with what became of it. */
data class SentItem(
    val item: Item,
    val phoneId: String,
    val byMember: Boolean,
    val created: Long,
    val expires: Long,
    /** Null until the member answers. */
    val step: Answer.Step?,
    val code: String,
    val answered: Long?,
)

class Mailbox(private val db: Database, private val tokens: Tokens, private val now: () -> Long) {

    /** Leaves [bundle] for a phone. [sender] is null when the member sent it themself, on the web. */
    fun send(phoneId: String, kind: Item.Kind, sender: String?, bundle: Bytes?, note: String, expires: Long): String = db.tx {
        if (count("SELECT COUNT(*) FROM item WHERE phone = ? AND step IS NULL AND expires > ?", phoneId, now()) >= MAX_OPEN) {
            throw PlainProblem("There are already $MAX_OPEN things waiting for an answer on this phone. Take one back first.")
        }
        val id = tokens.id()
        run(
            "INSERT INTO item (id, phone, kind, sender, by_member, bundle, note, created, expires) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            id, phoneId, kind.wire, sender, sender == null, bundle, note, now(), expires,
        )
        trace.info("left for a phone", "phone" to phoneId, "item" to id, "kind" to kind.wire, "by_member" to (sender == null))
        id
    }

    /** What a phone has yet to answer. Anything whose sender has left the group is not delivered. */
    fun open(phoneId: String): List<SentItem> = db.tx {
        all(
            "SELECT * FROM item WHERE phone = ? AND step IS NULL AND expires > ? AND (by_member = 1 OR sender IS NOT NULL) ORDER BY created",
            phoneId, now(), read = ::sent,
        )
    }

    /** The newest items, answered or not. */
    fun recent(phoneId: String, count: Int = 20): List<SentItem> =
        db.tx { all("SELECT * FROM item WHERE phone = ? ORDER BY created DESC LIMIT ?", phoneId, count, read = ::sent) }

    fun answer(phoneId: String, answers: List<Answer>) = db.tx {
        for (answer in answers) {
            val changed = run(
                "UPDATE item SET step = ?, code = ?, answered = ? WHERE id = ? AND phone = ? AND step IS NULL",
                answer.step.wire, answer.code.take(40), now(), answer.item, phoneId,
            )
            if (changed == 1) trace.info("answered", "phone" to phoneId, "item" to answer.item, "step" to answer.step.wire, "code" to answer.code)
        }
    }

    /** Takes an unanswered item back. A phone that already has it drops it at its next sync. */
    fun takeBack(phoneId: String, id: String) = db.tx {
        if (run("DELETE FROM item WHERE id = ? AND phone = ? AND step IS NULL", id, phoneId) == 0) {
            throw PlainProblem("That was already answered.")
        }
        trace.info("taken back", "phone" to phoneId, "item" to id)
    }

    /** Keeps a leader's signature over the payload waiting on the phone. The caller has verified it. */
    fun approve(phoneId: String, payload: ByteArray, key: Bytes, signature: ByteArray) = db.tx {
        run(
            "INSERT OR REPLACE INTO approval (phone, payload_hash, key_id, signature, created) VALUES (?, ?, ?, ?, ?)",
            phoneId, sha256(payload), keyId(key), signature, now(),
        )
    }

    /** The key IDs that have signed [payload] here. */
    fun approvals(phoneId: String, payload: ByteArray): Set<Bytes> = signatures(phoneId, payload).map { it.keyId }.toSet()

    /**
     * The waiting change of [phone] with the signatures given here that it
     * lacks, or null when there are none. Only from keys the phone has as
     * partners: it refuses a bundle with any signature it does not know.
     */
    fun signaturesFor(phone: Phone): Bytes? {
        val waiting = phone.waiting?.let { Envelope.decode(it.toByteArray()) } ?: return null
        val known = phone.partnerKeys.map(::keyId).toSet()
        val had = waiting.signatures.map { it.keyId }.toSet()
        val fresh = signatures(phone.id, waiting.payload).filter { it.keyId in known && it.keyId !in had }
        if (fresh.isEmpty()) return null
        return Bytes(Envelope.encode(waiting.payload, fresh))
    }

    private fun signatures(phoneId: String, payload: ByteArray): List<SignatureEntry> = db.tx {
        all("SELECT key_id, signature FROM approval WHERE phone = ? AND payload_hash = ?", phoneId, sha256(payload)) {
            SignatureEntry(Bytes(it.bytes("key_id")), it.bytes("signature"))
        }
    }

    private fun sent(row: Row) = SentItem(
        item = Item(
            id = row.text("id"),
            kind = Item.Kind.entries.first { it.wire == row.text("kind") },
            from = row.textOrNull("sender"),
            bundle = row.bytesOrNull("bundle")?.let(::Bytes),
            note = row.text("note"),
        ),
        phoneId = row.text("phone"),
        byMember = row.flag("by_member"),
        created = row.long("created"),
        expires = row.long("expires"),
        step = row.textOrNull("step")?.let { step -> Answer.Step.entries.firstOrNull { it.wire == step } },
        code = row.textOrNull("code").orEmpty(),
        answered = row.longOrNull("answered"),
    )

    companion object {
        const val MAX_OPEN = 10
        const val MAX_NOTE = 300
    }
}
