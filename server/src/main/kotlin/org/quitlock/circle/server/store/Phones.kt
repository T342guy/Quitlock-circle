/* The phones: those asking to join, those that did, and what each last reported. */
package org.quitlock.circle.server.store

import dev.t342.tracemark.logger
import org.quitlock.circle.protocol.Ask
import org.quitlock.circle.protocol.Device
import org.quitlock.circle.protocol.Overview
import org.quitlock.circle.protocol.number
import org.quitlock.circle.protocol.texts
import org.quitlock.core.Bytes
import org.quitlock.core.CanonicalJson
import org.quitlock.core.Envelope
import org.quitlock.core.EventLog
import org.quitlock.core.Json
import org.quitlock.core.sha256

private val trace = logger("store.Phones")

data class Phone(
    val id: String,
    val deviceId: Bytes,
    val linkKey: Bytes,
    val alias: String,
    /** The member's account, once the phone has joined. */
    val accountId: String?,
    val device: Device,
    val asked: Long,
    /** Null while a leader has yet to accept it. */
    val joined: Long?,
    val lastSeq: Long,
    val lastHeard: Long,
    /** How far the phone's clock is ahead of the server's, in milliseconds. */
    val clockAhead: Long,
    /** Null until its first sync as a member. */
    val overview: Overview?,
    /** The envelope of the change waiting on the phone, or null. */
    val waiting: Bytes?,
    /** The history entry where the chain first did not hold, or null. */
    val chainBroken: Long?,
) {
    /** Public keys that are partners on the phone, as it last reported. */
    val partnerKeys: Set<Bytes>
        get() = overview?.status?.texts("partner_keys").orEmpty().mapNotNull { Bytes.fromHex(it, 32) }.toSet()
}

data class AppLog(val id: String, val received: Long, val size: Long)

class Phones(private val db: Database, private val tokens: Tokens, private val now: () -> Long) {

    fun find(id: String): Phone? = db.tx { one("SELECT * FROM phone WHERE id = ?", id, read = ::phone) }
    fun withLinkKey(key: Bytes): Phone? = db.tx { one("SELECT * FROM phone WHERE link_key = ?", key, read = ::phone) }
    fun ofAccount(accountId: String): Phone? = db.tx { one("SELECT * FROM phone WHERE account = ?", accountId, read = ::phone) }
    fun member(deviceId: Bytes): Phone? = db.tx { one("SELECT * FROM phone WHERE device_id = ? AND joined IS NOT NULL", deviceId, read = ::phone) }
    fun members(): List<Phone> = db.tx { all("SELECT * FROM phone WHERE joined IS NOT NULL ORDER BY alias COLLATE NOCASE", read = ::phone) }

    /** Phones asking to join, oldest first. */
    fun asking(): List<Phone> = db.tx {
        run("DELETE FROM phone WHERE joined IS NULL AND asked < ?", now() - ASK_MS)
        all("SELECT * FROM phone WHERE joined IS NULL ORDER BY asked", read = ::phone)
    }

    fun ask(deviceId: Bytes, linkKey: Bytes, seq: Long, join: Ask.Join, alias: String): Phone = db.tx {
        // Asking again, for example under another name, replaces the first time.
        run("DELETE FROM phone WHERE joined IS NULL AND device_id = ?", deviceId)
        val id = tokens.id()
        run(
            "INSERT INTO phone (id, device_id, link_key, alias, device, asked, last_seq, last_heard) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            id, deviceId, linkKey, alias, encode(join.device.toJson()), now(), seq, now(),
        )
        trace.info("phone asks to join", "phone" to id)
        checkNotNull(find(id))
    }

    /** Lets [id] in as [accountId]'s phone. */
    fun join(id: String, accountId: String) = db.tx {
        run("UPDATE phone SET joined = ?, account = ? WHERE id = ?", now(), accountId, id)
        trace.info("phone joined", "phone" to id, "account" to accountId)
    }

    /** Notes that a message arrived, so that it cannot be used again. */
    fun heard(id: String, seq: Long) = db.tx { run("UPDATE phone SET last_seq = ?, last_heard = ? WHERE id = ?", seq, now(), id) }

    /** Keeps what a phone reported. Returns the first history entry still missing. */
    fun report(id: String, sync: Ask.Sync): Long = db.tx {
        run(
            "UPDATE phone SET overview = ?, device = ?, waiting = ?, clock_ahead = ? WHERE id = ?",
            encode(sync.overview.toJson()), encode(sync.overview.device.toJson()), sync.waiting, sync.now - now(), id,
        )
        // Signatures are over one payload: for any other they are worth nothing.
        val payload = sync.waiting?.let { Envelope.decode(it.toByteArray()) }?.payload
        run("DELETE FROM approval WHERE phone = ? AND payload_hash <> ?", id, payload?.let(::sha256) ?: Bytes(ByteArray(0)))
        addHistory(id, sync.history)
        historyFrom(id)
    }

    private fun Tx.addHistory(id: String, lines: List<String>) {
        if (lines.isEmpty()) return
        val from = historyFrom(id)
        val fresh = lines.mapNotNull { line ->
            val index = (CanonicalJson.parse(line.toByteArray(Charsets.UTF_8)) as? Json.Obj)?.number("i")
            if (index != null && index >= from && line.length <= MAX_LINE) index to line else null
        }
        if (fresh.isEmpty()) return
        // The last line kept links the new ones to it. After a gap (a phone keeps
        // only its newest entries) there is nothing to link to.
        val before = one("SELECT line FROM history WHERE phone = ? AND i = ?", id, fresh.first().first - 1) { it.text("line") }
        val chain = listOfNotNull(before) + fresh.map { it.second }
        EventLog.verify(chain)?.let { at ->
            val index = fresh[(at - (chain.size - fresh.size)).coerceIn(fresh.indices)].first
            run("UPDATE phone SET chain_broken = COALESCE(chain_broken, ?) WHERE id = ?", index, id)
            trace.warn("history does not follow on", "phone" to id, "entry" to index)
        }
        for ((index, line) in fresh) run("INSERT OR IGNORE INTO history (phone, i, line) VALUES (?, ?, ?)", id, index, line)
        run("DELETE FROM history WHERE phone = ? AND i <= ?", id, historyFrom(id) - 1 - EventLog.MAX_ENTRIES)
        // Entries are short, unless a phone is out to fill the disk. Then the oldest go too.
        run(
            "DELETE FROM history WHERE phone = ? AND i <= (SELECT MAX(i) FROM " +
                "(SELECT i, SUM(length(line)) OVER (ORDER BY i DESC) AS size FROM history WHERE phone = ?) WHERE size > ?)",
            id, id, MAX_HISTORY,
        )
    }

    private fun Tx.historyFrom(id: String): Long = count("SELECT COALESCE(MAX(i) + 1, 0) FROM history WHERE phone = ?", id)

    /** History entries before [before], newest first. */
    fun history(id: String, before: Long = Long.MAX_VALUE, count: Int = 100): List<Json.Obj> = db.tx {
        all("SELECT line FROM history WHERE phone = ? AND i < ? ORDER BY i DESC LIMIT ?", id, before, count) { it.text("line") }
    }.mapNotNull { CanonicalJson.parse(it.toByteArray(Charsets.UTF_8)) as? Json.Obj }

    /** Every line exactly as the phone stored it, for `quitlock log verify`. */
    fun historyFile(id: String): String =
        db.tx { all("SELECT line FROM history WHERE phone = ? ORDER BY i", id) { it.text("line") } }.joinToString("") { "$it\n" }

    /** A new one-time code to set a password with. The one before it stops working. */
    fun newCode(id: String): Pair<String, Long> = db.tx {
        val code = tokens.code()
        val expires = now() + CODE_MS
        run("UPDATE phone SET code_hash = ?, code_expires = ? WHERE id = ?", Tokens.hashCode(code), expires, id)
        code to expires
    }

    /** Uses up [code] for the phone of [accountId]. False if it is not the one, or too old. */
    fun useCode(accountId: String, code: String): Boolean = db.tx {
        run(
            "UPDATE phone SET code_hash = NULL, code_expires = NULL WHERE account = ? AND code_hash = ? AND code_expires > ?",
            accountId, Tokens.hashCode(code), now(),
        ) == 1
    }

    fun addLog(id: String, lines: List<String>) = db.tx {
        run("INSERT INTO app_log (id, phone, received, text) VALUES (?, ?, ?, ?)", tokens.id(), id, now(), lines.joinToString("\n"))
        run("DELETE FROM app_log WHERE phone = ? AND id NOT IN (SELECT id FROM app_log WHERE phone = ? ORDER BY received DESC, id LIMIT ?)", id, id, KEEP_LOGS)
        trace.info("app log received", "phone" to id, "lines" to lines.size)
    }

    fun logs(id: String): List<AppLog> = db.tx {
        all("SELECT id, received, length(text) AS size FROM app_log WHERE phone = ? ORDER BY received DESC", id) {
            AppLog(it.text("id"), it.long("received"), it.long("size"))
        }
    }

    fun log(id: String, logId: String): String? =
        db.tx { one("SELECT text FROM app_log WHERE phone = ? AND id = ?", id, logId) { it.text("text") } }

    /** Deletes everything held of a phone, its member's account included. */
    fun remove(id: String) {
        db.tx {
            val account = find(id)?.accountId
            run("DELETE FROM phone WHERE id = ?", id)
            account?.let { run("DELETE FROM account WHERE id = ? AND role = 'member'", it) }
        }
        db.forget()
        trace.info("phone removed, with everything it sent", "phone" to id)
    }

    private fun phone(row: Row) = Phone(
        id = row.text("id"),
        deviceId = Bytes(row.bytes("device_id")),
        linkKey = Bytes(row.bytes("link_key")),
        alias = row.text("alias"),
        accountId = row.textOrNull("account"),
        device = Device.parse(decode(row.text("device"))),
        asked = row.long("asked"),
        joined = row.longOrNull("joined"),
        lastSeq = row.long("last_seq"),
        lastHeard = row.long("last_heard"),
        clockAhead = row.long("clock_ahead"),
        overview = row.textOrNull("overview")?.let { Overview.parse(decode(it)) },
        waiting = row.bytesOrNull("waiting")?.let(::Bytes),
        chainBroken = row.longOrNull("chain_broken"),
    )

    private fun encode(json: Json.Obj) = String(CanonicalJson.encode(json), Charsets.UTF_8)
    private fun decode(text: String) = checkNotNull(CanonicalJson.parse(text.toByteArray(Charsets.UTF_8)) as? Json.Obj)

    companion object {
        /** An unanswered request to join is dropped after this long. */
        const val ASK_MS = 7L * 24 * 60 * 60 * 1000
        const val CODE_MS = 60L * 60 * 1000
        private const val KEEP_LOGS = 5

        /** Longer than any entry QuitLock writes except a config with thousands of entries. */
        private const val MAX_LINE = 1024 * 1024

        /** Characters of history kept of one phone. 5000 ordinary entries take a tenth of it. */
        const val MAX_HISTORY = 16 * 1024 * 1024
    }
}
