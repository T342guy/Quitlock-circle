/* The people of the group: nicknames, titles, roles, passwords and leaders' public keys. */
package org.quitlock.circle.server.store

import dev.t342.tracemark.logger
import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.protocol.Leader
import org.quitlock.circle.protocol.Names
import org.quitlock.core.Bytes

private val trace = logger("store.Accounts")

data class Account(
    val id: String,
    val role: GroupRole,
    val nickname: String,
    val title: String,
    /** A leader's key, made in their browser. The server never has the private half. */
    val publicKey: Bytes?,
    val hasPassword: Boolean,
    val created: Long,
) {
    val fullName: String get() = Names.full(nickname, title, role)
    fun asLeader() = Leader(id, nickname, title, role, publicKey)
}

class Accounts(private val db: Database, private val tokens: Tokens, private val now: () -> Long) {

    fun find(id: String): Account? = db.tx { one("SELECT * FROM account WHERE id = ?", id, read = ::account) }

    fun named(nickname: String): Account? =
        db.tx { one("SELECT * FROM account WHERE nickname_key = ?", Names.key(nickname), read = ::account) }

    /** Admins first, then by name. */
    fun leaders(): List<Account> =
        db.tx { all("SELECT * FROM account WHERE role IN ('admin', 'leader') ORDER BY role, nickname_key", read = ::account) }

    fun hasAdmin(): Boolean = db.tx { count("SELECT COUNT(*) FROM account WHERE role = 'admin' AND password_hash IS NOT NULL") > 0 }

    fun create(role: GroupRole, nickname: String, password: StoredPassword?): Account = db.tx {
        val name = nicknameFrom(nickname)
        requireFree(name, except = null)
        val id = tokens.id()
        run(
            "INSERT INTO account (id, role, nickname, nickname_key, title, created) VALUES (?, ?, ?, ?, ?, ?)",
            id, role.wire, name, Names.key(name), role.label, now(),
        )
        password?.let { setPassword(id, it) }
        trace.info("account made", "account" to id, "role" to role.wire)
        checkNotNull(find(id))
    }

    fun rename(id: String, nickname: String) = db.tx {
        val name = nicknameFrom(nickname)
        requireFree(name, except = id)
        run("UPDATE account SET nickname = ?, nickname_key = ? WHERE id = ?", name, Names.key(name), id)
        run("UPDATE phone SET alias = ? WHERE account = ?", name, id)
        trace.info("account renamed", "account" to id)
    }

    fun setTitle(id: String, title: String) = db.tx {
        val tidy = Names.title(title) ?: throw PlainProblem("A title is up to ${Names.MAX_TITLE} letters, digits and ordinary signs.")
        run("UPDATE account SET title = ? WHERE id = ?", tidy, id)
        trace.info("title changed", "account" to id)
    }

    /** Make a leader an admin, or an admin a leader. Members stay members: their account is their phone's. */
    fun setRole(id: String, role: GroupRole) = db.tx {
        val account = find(id) ?: throw PlainProblem("That person is no longer here.")
        if (!account.role.leads || !role.leads) throw PlainProblem("A member's account belongs to their phone. Invite them as a leader instead.")
        if (account.role == role) return@tx
        if (account.role == GroupRole.ADMIN) requireAnotherAdmin(id)
        // A title that only said the old role says the new one; one that was chosen stays.
        val title = if (Names.key(account.title) == Names.key(account.role.label)) role.label else account.title
        run("UPDATE account SET role = ?, title = ? WHERE id = ?", role.wire, title, id)
        trace.info("role changed", "account" to id, "role" to role.wire)
    }

    fun password(id: String): StoredPassword? = db.tx {
        one("SELECT * FROM account WHERE id = ? AND password_hash IS NOT NULL", id) {
            StoredPassword(
                Bytes(it.bytes("password_salt")), Bytes(it.bytes("password_hash")),
                it.long("password_memory").toInt(), it.long("password_passes").toInt(),
            )
        }
    }

    /** A new password signs every browser out. */
    fun setPassword(id: String, password: StoredPassword) = db.tx {
        run(
            "UPDATE account SET password_salt = ?, password_hash = ?, password_memory = ?, password_passes = ? WHERE id = ?",
            password.salt, password.hash, password.memoryKib, password.passes, id,
        )
        run("DELETE FROM session WHERE account = ?", id)
        trace.info("password set", "account" to id)
    }

    fun setKey(id: String, key: Bytes) = db.tx {
        if (count("SELECT COUNT(*) FROM account WHERE public_key = ? AND id <> ?", key, id) > 0) {
            throw PlainProblem("Someone else in this group already uses that key.")
        }
        val replaced = find(id)?.publicKey != null
        run("UPDATE account SET public_key = ? WHERE id = ?", key, id)
        trace.info("leader's key set", "account" to id, "replaced" to replaced)
    }

    /** Removes a leader. Phones keep them as a partner until each member removes them there. */
    fun removeLeader(id: String) = db.tx {
        val account = find(id) ?: return@tx
        if (!account.role.leads) throw PlainProblem("Remove a member from their phone's page.")
        if (account.role == GroupRole.ADMIN) requireAnotherAdmin(id)
        run("DELETE FROM account WHERE id = ?", id)
        trace.info("leader removed", "account" to id)
    }

    /** Whether [nickname] is free, among people and among phones waiting to join. */
    fun isFree(nickname: String, except: String? = null, exceptPhone: String? = null): Boolean = db.tx {
        val key = Names.key(nickname)
        count("SELECT COUNT(*) FROM account WHERE nickname_key = ? AND id <> ?", key, except.orEmpty()) == 0L &&
            all("SELECT alias FROM phone WHERE joined IS NULL AND id <> ?", exceptPhone.orEmpty()) { it.text("alias") }.none { Names.key(it) == key }
    }

    private fun requireFree(nickname: String, except: String?) {
        if (!isFree(nickname, except)) throw PlainProblem("Someone in this group already goes by that name.")
    }

    private fun nicknameFrom(text: String): String = Names.nickname(text)
        ?: throw PlainProblem("A nickname is up to ${Names.MAX_NICKNAME} letters, digits and ordinary signs.")

    private fun requireAnotherAdmin(id: String) = db.tx {
        if (count("SELECT COUNT(*) FROM account WHERE role = 'admin' AND password_hash IS NOT NULL AND id <> ?", id) == 0L) {
            throw PlainProblem("The group needs at least one admin. Make someone else an admin first.")
        }
    }

    private fun account(row: Row) = Account(
        id = row.text("id"),
        role = checkNotNull(GroupRole.of(row.text("role"))),
        nickname = row.text("nickname"),
        title = row.text("title"),
        publicKey = row.bytesOrNull("public_key")?.let(::Bytes),
        hasPassword = row.bytesOrNull("password_hash") != null,
        created = row.long("created"),
    )
}
