/* One request from a browser: who it is from, what it asks, and how it is answered. */
package org.quitlock.circle.server.web

import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.server.Group
import org.quitlock.circle.server.store.Access
import org.quitlock.circle.server.store.Account
import org.quitlock.circle.server.store.Phone
import org.quitlock.circle.server.store.PlainProblem
import org.quitlock.circle.server.store.Session

sealed interface Answer {
    data class Page(val html: String, val status: Int = 200) : Answer

    /** Look at [path] next. Every change ends with this, so that reloading does not repeat it. */
    data class Go(val path: String) : Answer
    data class Download(val name: String, val text: String) : Answer
}

/** Nothing there, or nothing this person may see: the two look the same. */
class NotFound : Exception()

/** Said once, on the next page a person sees. */
data class Notice(val text: String, val good: Boolean)

/** What a request asks for, whatever framework it came through. */
class Asked(
    val path: Map<String, String>,
    val query: Map<String, String>,
    val form: Map<String, String>,
    /** The caller's address, for slowing down guesses. */
    val caller: String,
    /** The session cookie. */
    val token: String?,
)

class Visit(val group: Group, val site: Site, val asked: Asked) {
    val session: Session? = asked.token?.let(group.access::session)
    val account: Account? = session?.let { group.accounts.find(it.accountId) }

    /** The cookie to send back: a new token, "" to remove it, or null to leave it. */
    var cookie: String? = null
        private set

    /** The person signed in. Only pages that need one ask. */
    val me: Account get() = account ?: throw NotFound()
    val now: Long get() = group.now()

    fun path(name: String): String = asked.path[name] ?: throw NotFound()
    fun query(name: String): String? = asked.query[name]
    fun form(name: String): String = asked.form[name].orEmpty()

    fun signIn(accountId: String) {
        asked.token?.let(group.access::end) // A new session for a new person, always.
        cookie = group.access.start(accountId)
    }

    fun signOut() {
        asked.token?.let(group.access::end)
        cookie = ""
    }

    /** Says [text] on the next page. */
    fun say(text: String, good: Boolean = true) {
        (cookie?.ifEmpty { null } ?: asked.token)?.let { site.notices.put(it, Notice(text, good)) }
    }

    fun takeNotice(): Notice? = asked.token?.let(site.notices::take)

    /** Whether the password must be typed again before signing or changing how someone gets in. */
    val mustConfirm: Boolean get() = session == null || now - session.confirmedAt > Access.CONFIRMED_MS

    /** Checks the password typed with this form, if one is needed. */
    fun confirm() {
        if (!mustConfirm) return
        checkPassword(me, form("password"))
        asked.token?.let(group.access::confirm)
    }

    /** Throws unless [typed] is [account]'s password. Wrong ones are slowed down. */
    fun checkPassword(account: Account, typed: String) {
        val key = "${asked.caller} ${account.id}"
        site.guard(key)
        if (!group.passwords.matches(group.accounts.password(account.id), typed)) {
            site.guesses.failed(key)
            throw PlainProblem("That is not your password.")
        }
        site.guesses.worked(key)
    }

    /** The phone in the path, if this person may see it: a leader every one, a member their own. */
    fun phone(): Phone {
        val phone = group.phones.find(path("phone"))?.takeIf { it.joined != null } ?: throw NotFound()
        if (!me.role.leads && phone.accountId != me.id) throw NotFound()
        return phone
    }

    val isAdmin: Boolean get() = account?.role == GroupRole.ADMIN
}
