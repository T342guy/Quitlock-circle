/* Getting in: with a password, with a code from the phone, or with a link from an admin. */
package org.quitlock.circle.server.web

import kotlinx.html.FORM
import kotlinx.html.InputType
import kotlinx.html.MAIN
import kotlinx.html.a
import kotlinx.html.code
import kotlinx.html.li
import kotlinx.html.ol
import kotlinx.html.p
import org.quitlock.circle.protocol.Names
import org.quitlock.circle.server.Meters
import org.quitlock.circle.server.store.Invite
import org.quitlock.circle.server.store.Passwords
import org.quitlock.circle.server.store.PlainProblem

/** Where someone starts: a leader at the phones, a member at their own. */
fun Visit.home(): Answer {
    val me = account ?: return Answer.Go("/sign-in")
    if (me.role.leads) return Answer.Go("/phones")
    return group.phones.ofAccount(me.id)?.let { Answer.Go("/phones/${it.id}") } ?: throw NotFound()
}

fun Visit.signInPage(problem: String? = null): Answer {
    if (account != null) return home()
    return page("Sign in", status = if (problem == null) 200 else 400) {
        problem?.let { notice(Tone.BAD) { p { +it } } }
        if (!group.accounts.hasAdmin()) notice(Tone.WAIT) {
            p {
                +"This server has no admin yet. On the computer it runs on, use "
                code { +"circle admin-link" }
                +" and open the link it prints."
            }
        }
        sends("/sign-in", "narrow") {
            field("nickname", "Alias or nickname", value = form("nickname"), complete = "username", max = Names.MAX_NICKNAME)
            field("password", "Password", InputType.password, complete = "current-password")
            main("Sign in")
        }
        p { a("/code") { +"First time here, or forgot your password?" } }
    }
}

fun Visit.signInWithPassword(): Answer {
    return try {
        site.attempt(asked.caller)
        val nickname = form("nickname")
        // By the name typed, so that an unknown name waits just as a known one does.
        val key = "${asked.caller} ${Names.key(nickname).take(Names.MAX_NICKNAME)}"
        site.guard(key)
        val found = group.accounts.named(nickname)
        if (!group.passwords.matches(found?.let { group.accounts.password(it.id) }, form("password")) || found == null) {
            site.guesses.failed(key)
            Meters.signInsFailed.inc()
            throw PlainProblem("That name and password do not match.")
        }
        site.guesses.worked(key)
        Meters.signIns.inc()
        signIn(found.id)
        Answer.Go("/")
    } catch (e: PlainProblem) {
        signInPage(e.message)
    }
}

fun Visit.codePage(problem: String? = null): Answer = page("Set your password", status = if (problem == null) 200 else 400) {
    problem?.let { notice(Tone.BAD) { p { +it } } }
    card("Members") {
        p { +"Your phone can give you a code that lets you choose a password here." }
        ol {
            li { +"On your phone, open QuitLock and go to your group." }
            li { +"Tap Get a sign-in code. It works once, for an hour." }
            li { +"Type it here." }
        }
        sends("/code", "narrow") {
            field("nickname", "Alias", value = form("nickname"), hint = "The name you gave when you joined.", complete = "username", max = Names.MAX_NICKNAME)
            field("code", "Code from your phone", value = form("code"), max = 20)
            newPassword()
            main("Set password and sign in")
        }
    }
    card("Leaders") { p { +"Ask an admin of your group for a new password link." } }
}

fun Visit.useCode(): Answer = try {
    site.attempt(asked.caller)
    val nickname = form("nickname")
    val key = "${asked.caller} code ${Names.key(nickname).take(Names.MAX_NICKNAME)}"
    site.guard(key)
    val password = chosenPassword(nickname)
    val account = group.accounts.named(nickname)
    if (account == null || !group.phones.useCode(account.id, form("code"))) {
        site.guesses.failed(key)
        throw PlainProblem("That code does not work for that name. Check both, or get a new code from the phone.")
    }
    site.guesses.worked(key)
    group.accounts.setPassword(account.id, group.passwords.create(password))
    signIn(account.id)
    say("Your password is set.")
    Answer.Go("/")
} catch (e: PlainProblem) {
    codePage(e.message)
}

private fun Visit.invited(): Invite = group.access.invited(path("token"))
    ?: throw PlainProblem("This link has been used, or it is too old. Ask an admin for a new one.")

fun Visit.invitePage(problem: String? = null): Answer {
    val invite = invited()
    val existing = invite.accountId?.let { group.accounts.find(it) ?: throw NotFound() }
    val title = if (existing != null) "Set a new password" else "Welcome to ${group.about.name}"
    return page(title, status = if (problem == null) 200 else 400) {
        problem?.let { notice(Tone.BAD) { p { +it } } }
        if (existing == null) p { +"You are invited to join as ${if (invite.role.label == "Admin") "an admin" else "a leader"}. Pick the name your members will see, here and on their phones." }
        else p { +"This sets a new password for ${existing.fullName}." }
        sends("/invite/${path("token")}", "narrow") {
            if (existing == null) field("nickname", "Your nickname", value = form("nickname"), hint = "You can change it later.", complete = "username", max = Names.MAX_NICKNAME)
            newPassword()
            main(if (existing == null) "Create my account" else "Set password and sign in")
        }
    }
}

fun Visit.acceptInvite(): Answer = try {
    site.attempt(asked.caller)
    val invite = invited()
    val existing = invite.accountId?.let { group.accounts.find(it) ?: throw NotFound() }
    val password = group.passwords.create(chosenPassword(existing?.nickname ?: form("nickname")))
    val id = group.db.tx {
        // The link is used up only if everything else works too.
        if (!group.access.useInvite(path("token"))) throw PlainProblem("This link has just been used.")
        existing?.id?.also { group.accounts.setPassword(it, password) } ?: group.accounts.create(invite.role, form("nickname"), password).id
    }
    signIn(id)
    say(if (existing == null) "Welcome. Next, make your key." else "Your password is set.")
    Answer.Go(if (group.accounts.find(id)?.publicKey == null) "/account/key" else "/")
} catch (e: PlainProblem) {
    if (group.access.invited(path("token")) == null) throw e
    invitePage(e.message)
}

fun FORM.newPassword() {
    field("new", "New password", InputType.password, hint = "At least ${Passwords.MIN} characters. A few words in a row work well.", complete = "new-password", max = Passwords.MAX)
    field("again", "New password again", InputType.password, complete = "new-password", max = Passwords.MAX)
}

/** The new password in this form, if it will do for [nickname]. */
fun Visit.chosenPassword(nickname: String): String {
    val password = form("new")
    Passwords.problem(password, nickname)?.let { throw PlainProblem(it) }
    if (password != form("again")) throw PlainProblem("The two passwords are not the same.")
    return password
}
