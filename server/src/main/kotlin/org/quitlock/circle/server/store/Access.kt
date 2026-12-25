/* Ways in: signed-in browsers, and links that let someone set a password. */
package org.quitlock.circle.server.store

import dev.t342.tracemark.logger
import org.quitlock.circle.protocol.GroupRole

private val trace = logger("store.Access")

/** A signed-in browser. [confirmedAt] is when its person last typed their password. */
data class Session(val accountId: String, val confirmedAt: Long)

/** A link for a new leader or admin, or with [accountId] for someone who is locked out. */
data class Invite(val role: GroupRole, val accountId: String?, val expires: Long)

class Access(private val db: Database, private val tokens: Tokens, private val now: () -> Long) {

    /** Signs a browser in. Returns the cookie's value. */
    fun start(accountId: String): String = db.tx {
        run("DELETE FROM session WHERE used < ? OR created < ?", now() - IDLE_MS, now() - LONGEST_MS)
        val token = tokens.token()
        run(
            "INSERT INTO session (token_hash, account, created, used, confirmed) VALUES (?, ?, ?, ?, ?)",
            Tokens.hash(token), accountId, now(), now(), now(),
        )
        token
    }

    fun session(token: String): Session? = db.tx {
        val hash = Tokens.hash(token)
        val found = one(
            "SELECT * FROM session WHERE token_hash = ? AND used >= ? AND created >= ?", hash, now() - IDLE_MS, now() - LONGEST_MS,
        ) { Triple(it.text("account"), it.long("confirmed"), it.long("used")) } ?: return@tx null
        // Not on every request: a page a minute is close enough.
        if (now() - found.third > 60_000) run("UPDATE session SET used = ? WHERE token_hash = ?", now(), hash)
        Session(found.first, found.second)
    }

    /** The person typed their password again. */
    fun confirm(token: String) = db.tx { run("UPDATE session SET confirmed = ? WHERE token_hash = ?", now(), Tokens.hash(token)) }

    fun end(token: String) = db.tx { run("DELETE FROM session WHERE token_hash = ?", Tokens.hash(token)) }

    /** The secret part of a link that makes a new account with [role], or sets [accountId]'s password anew. */
    fun invite(role: GroupRole, accountId: String?, lifetimeMs: Long): String = db.tx {
        run("DELETE FROM invite WHERE expires < ?", now())
        val token = tokens.token()
        run(
            "INSERT INTO invite (token_hash, role, account, created, expires) VALUES (?, ?, ?, ?, ?)",
            Tokens.hash(token), role.wire, accountId, now(), now() + lifetimeMs,
        )
        trace.info("link made", "role" to role.wire, "for_account" to accountId)
        token
    }

    fun invited(token: String): Invite? = db.tx {
        one("SELECT * FROM invite WHERE token_hash = ? AND expires > ?", Tokens.hash(token), now()) {
            Invite(checkNotNull(GroupRole.of(it.text("role"))), it.textOrNull("account"), it.long("expires"))
        }
    }

    /** Uses the link up. False if someone else just did. */
    fun useInvite(token: String): Boolean = db.tx { run("DELETE FROM invite WHERE token_hash = ?", Tokens.hash(token)) == 1 }

    companion object {
        private const val HOUR = 60L * 60 * 1000
        const val IDLE_MS = 3 * 24 * HOUR
        const val LONGEST_MS = 30 * 24 * HOUR
        const val INVITE_MS = 7 * 24 * HOUR
        const val ADMIN_LINK_MS = HOUR

        /** How long after typing the password a leader can sign without typing it again. */
        const val CONFIRMED_MS = 15L * 60 * 1000

        /** The same for making a key, which means writing 24 words down first. */
        const val KEY_SETUP_MS = HOUR
    }
}
