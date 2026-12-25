/* People: phones asking to join, the leaders, and each person's own account and key. */
package org.quitlock.circle.server.web

import kotlinx.html.ButtonType
import kotlinx.html.FlowContent
import kotlinx.html.InputType
import kotlinx.html.a
import kotlinx.html.button
import kotlinx.html.code
import kotlinx.html.details
import kotlinx.html.div
import kotlinx.html.hiddenInput
import kotlinx.html.id
import kotlinx.html.input
import kotlinx.html.label
import kotlinx.html.li
import kotlinx.html.ol
import kotlinx.html.option
import kotlinx.html.p
import kotlinx.html.select
import kotlinx.html.span
import kotlinx.html.strong
import kotlinx.html.summary
import kotlinx.html.textArea
import kotlinx.html.ul
import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.protocol.Names
import org.quitlock.circle.protocol.hex
import org.quitlock.circle.server.KeyProof
import org.quitlock.circle.server.store.Access
import org.quitlock.circle.server.store.Account
import org.quitlock.circle.server.store.PlainProblem
import org.quitlock.core.Bytes
import org.quitlock.core.fingerprint

// Phones asking to join.

fun Visit.requestsPage(): Answer = page("Requests to join", Tab.REQUESTS) {
    val asking = group.phones.asking()
    keyReminder(this@requestsPage)
    if (!group.about.open) notice(Tone.PLAIN) { p { +"New phones cannot ask to join right now. An admin can change that on the Server page." } }
    if (asking.isEmpty()) {
        p { +"Nobody is asking right now." }
        p {
            +"To join, a member opens QuitLock on their phone, goes to Settings, taps Join a group and types "
            strong { +group.settings.address.name }
            +"."
        }
        return@page
    }
    p { +"Ask each person to read you the code on their phone. Accept only if it is the same as here. That way you know it is their phone, and not someone using their name." }
    needsScript()
    for (phone in asking) card(phone.alias) {
        facts {
            fact("Code") { code("join-code") { +fingerprint(phone.linkKey) } }
            fact("Phone", listOf(phone.device.name, phone.device.system).filter(String::isNotEmpty).joinToString(", "))
            fact("Asked") { ago(phone.asked, now) }
            group.phones.member(phone.deviceId)?.let { fact("Seen before", "This phone is in the group as ${it.alias}. Accepting replaces its old link and keeps the account.") }
        }
        if (me.publicKey != null) signs(this@requestsPage, "/requests/${phone.id}/accept", group.leaderDesk.partnerPayload(phone, me).hex()) {
            p { +"Accepting lets the phone in and asks ${phone.alias} to make you a partner on it." }
            div("actions") { main("Accept ${phone.alias}") }
        }
        sends("/requests/${phone.id}/decline") { plain("Decline") }
    }
}

fun Visit.acceptRequest(): Answer {
    confirm()
    val phone = group.phones.find(path("phone")) ?: throw PlainProblem("That request is no longer there.")
    group.leaderDesk.accept(me, phone.id, payload(), signature())
    say("${phone.alias} is in. Their phone now asks them to make you a partner.")
    return Answer.Go("/phones/${phone.id}")
}

fun Visit.declineRequest(): Answer {
    group.leaderDesk.decline(path("phone"))
    say("Declined. Nothing about that phone is kept.")
    return Answer.Go("/requests")
}

// Leaders.

fun Visit.leadersPage(): Answer = page("Leaders", Tab.LEADERS) {
    p { +"The name and title are for people to read. The role in brackets is what someone can really do here, and the fingerprint is what a phone checks." }
    ul("rows") {
        for (leader in group.accounts.leaders()) li {
            strong { +leader.nickname }
            span { +Names.titleAndRole(leader.title, leader.role) }
            leader.publicKey?.let { code { +fingerprint(it) } } ?: span("muted") { +"No key yet" }
            if (isAdmin) a("/leaders/${leader.id}", classes = "button") { +"Change" }
        }
    }
    if (isAdmin) card("Invite a leader") {
        p { +"You get a link to send them. It works once, for a week." }
        sends("/leaders/invite") {
            roleChoice(GroupRole.LEADER)
            passwordAgain(this@leadersPage)
            main("Make a link")
        }
    }
}

private fun FlowContent.roleChoice(now: GroupRole) = div("field") {
    label {
        htmlFor = "role"
        +"Role"
    }
    select {
        id = "role"
        name = "role"
        for ((role, words) in listOf(
            GroupRole.LEADER to "Leader: sees every phone, suggests and approves",
            GroupRole.ADMIN to "Admin: a leader who also manages people and this server",
        )) option {
            value = role.wire
            selected = role == now
            +words
        }
    }
}

private fun Visit.typedRole(): GroupRole = GroupRole.of(form("role"))?.takeIf { it.leads } ?: throw PlainProblem("Pick a role.")

fun Visit.inviteLeader(): Answer {
    confirm()
    return linkPage("A link for a new leader", group.access.invite(typedRole(), null, Access.INVITE_MS), "Send it to them, and only to them. Whoever opens it first gets the account. It works once, for a week.", "/leaders")
}

private fun Visit.linkPage(title: String, token: String, words: String, back: String): Answer = page(title, Tab.LEADERS) {
    p { +words }
    p { code("block") { +"${group.settings.address.url}/invite/$token" } }
    muted("It is shown only now. The server does not keep it.")
    p { a(back) { +"Done" } }
}

private fun Visit.leader(): Account = group.accounts.find(path("leader"))?.takeIf { it.role.leads } ?: throw NotFound()

fun Visit.leaderPage(): Answer {
    val leader = leader()
    return page(leader.nickname, Tab.LEADERS) {
        p { +Names.titleAndRole(leader.title, leader.role) }
        card("Name and title") {
            sends("/leaders/${leader.id}") {
                field("nickname", "Nickname", value = leader.nickname, max = Names.MAX_NICKNAME, hint = "Members see it on their phones, with the old one beside it for a while.")
                field("title", "Title", value = leader.title, max = Names.MAX_TITLE, hint = "Anything that suits your group, such as Youth pastor. The role always shows beside it.")
                roleChoice(leader.role)
                passwordAgain(this@leaderPage)
                main("Save")
            }
        }
        card("Locked out?") {
            p { +"A link that lets ${leader.nickname} set a new password. It works once, for a week. Their key does not change." }
            sends("/leaders/${leader.id}/link") {
                passwordAgain(this@leaderPage)
                plain("Make a link")
            }
        }
        card("Remove") {
            p { +"${leader.nickname} can no longer sign in, and what they suggested is not delivered. They stay a partner on each phone until its owner removes them there." }
            sends("/leaders/${leader.id}/remove") {
                passwordAgain(this@leaderPage)
                danger("Remove ${leader.nickname}")
            }
        }
    }
}

fun Visit.saveLeader(): Answer {
    confirm()
    val leader = leader()
    group.db.tx {
        group.accounts.rename(leader.id, form("nickname"))
        group.accounts.setRole(leader.id, typedRole())
        // Set last, and only if it was changed: a new role renames a title that only said the old one.
        if (Names.title(form("title")) != leader.title) group.accounts.setTitle(leader.id, form("title"))
    }
    say("Saved. Phones show it after their next sync.")
    return Answer.Go("/leaders")
}

fun Visit.leaderLink(): Answer {
    confirm()
    val leader = leader()
    return linkPage("A new password for ${leader.nickname}", group.access.invite(leader.role, leader.id, Access.INVITE_MS), "Send it to ${leader.nickname}, and only to them. It works once, for a week.", "/leaders/${leader.id}")
}

fun Visit.removeLeader(): Answer {
    confirm()
    val leader = leader()
    group.accounts.removeLeader(leader.id)
    say("${leader.nickname} is removed.")
    return Answer.Go("/leaders")
}

// One's own account.

fun Visit.accountPage(): Answer = page("Your account", Tab.ACCOUNT) {
    p { +me.fullName }
    card(if (me.role.leads) "Nickname" else "Alias") {
        sends("/account/name") {
            field("nickname", "What people see", value = me.nickname, max = Names.MAX_NICKNAME)
            plain("Save")
        }
        if (me.role.leads) muted("Your title is set by an admin.")
    }
    if (me.role.leads) card("Your key") {
        me.publicKey?.let {
            facts { fact("Fingerprint") { code { +fingerprint(it) } } }
            p { a("/account/key", classes = "button") { +"Look after your key" } }
        } ?: keyReminder(this@accountPage)
    }
    card("Password") {
        sends("/account/password") {
            forWhom(this@accountPage)
            field("current", "Password now", InputType.password, complete = "current-password")
            newPassword()
            plain("Change it")
        }
        muted("Every other browser is signed out.")
    }
}

fun Visit.saveName(): Answer {
    group.accounts.rename(me.id, form("nickname"))
    say("Saved.")
    return Answer.Go("/account")
}

fun Visit.changePassword(): Answer {
    checkPassword(me, form("current"))
    group.accounts.setPassword(me.id, group.passwords.create(chosenPassword(me.nickname)))
    signIn(me.id)
    say("Your password is changed.")
    return Answer.Go("/account")
}

/**
 * Making a key, or bringing it back. All of it happens in the browser
 * (web/circle.js): the server is given only the public half, and a proof that
 * the browser can sign with it.
 */
fun Visit.keyPage(): Answer {
    if (needsPasswordFirst()) return page("Your key", Tab.ACCOUNT) {
        p { +"Type your password to go on." }
        sends("/account/confirm", "narrow") {
            forWhom(this@keyPage)
            field("password", "Your password", InputType.password, complete = "current-password")
            main("Go on")
        }
    }
    val key = me.publicKey
    return page("Your key", Tab.ACCOUNT) {
        needsScript()
        div {
            id = "key"
            attributes["data-key"] = key?.toHex().orEmpty()
            attributes["data-proof"] = KeyProof.words(group.settings.address, me.id)
            notice(Tone.BAD) {
                id = "unsupported"
                hidden()
                p { +"This browser cannot keep a key. Use a current version of Firefox, Chrome, Edge or Safari, over https." }
            }
            if (key != null) {
                card("Here", "key-here", hides = true) {
                    p { +"This browser has your key and can sign with it." }
                    facts { fact("Fingerprint") { code { +fingerprint(key) } } }
                    button(type = ButtonType.button) {
                        id = "key-forget"
                        +"Remove it from this browser"
                    }
                    muted("Do this on a computer you share. Your recovery phrase brings the key back.")
                }
                card("Bring your key to this browser", "key-restore", hides = true) {
                    p { +"Type the 24 words of your recovery phrase. They stay in this browser." }
                    div("field") {
                        label {
                            htmlFor = "phrase"
                            +"Recovery phrase"
                        }
                        textArea(rows = "4") {
                            id = "phrase"
                            attributes["autocomplete"] = "off"
                            attributes["autocapitalize"] = "none"
                            attributes["spellcheck"] = "false"
                        }
                    }
                    problemLine("restore-problem")
                    button(type = ButtonType.button, classes = "main") {
                        id = "key-bring"
                        +"Bring it back"
                    }
                }
                details {
                    summary { +"Lost your phrase? Make a new key" }
                    notice(Tone.WAIT) { p { +"Phones know you by your present key. With a new one you must become a partner again on each of them, and on armed phones that waits out the delay." } }
                    makeKey()
                }
            } else {
                p { +"Your key signs what you approve. It is made in this browser and never sent to the server, which gets only the half that checks signatures." }
                makeKey()
            }
        }
    }
}

private fun FlowContent.problemLine(name: String) = p("problem") {
    id = name
    attributes["role"] = "alert"
    hidden()
}

private fun FlowContent.makeKey() = div {
    id = "key-make"
    button(type = ButtonType.button, classes = "main") {
        id = "key-new"
        +"Make my key"
    }
    card("Write these 24 words down", "key-words", hides = true) {
        p {
            strong { +"On paper, in this order." }
            +" They are your key. Whoever has them can approve as you, and nobody can bring them back if you lose them. QuitLock's desktop app reads them too."
        }
        ol("words") { id = "words" }
        button(type = ButtonType.button, classes = "main") {
            id = "key-written"
            +"I have written them down"
        }
    }
    card("Check your paper", "key-check", hides = true) {
        sends("/account/key", "narrow") {
            id = "key-form"
            hiddenInput(name = "public_key") { value = "" }
            hiddenInput(name = "proof") { value = "" }
            for (i in 0..2) div("field") {
                // The script fills in which word each one asks for.
                label { htmlFor = "check-$i" }
                // Without a name, a field is not sent: the words stay here.
                input(InputType.text) {
                    id = "check-$i"
                    attributes["autocomplete"] = "off"
                    attributes["autocapitalize"] = "none"
                    attributes["spellcheck"] = "false"
                }
            }
            problemLine("check-problem")
            main("Keep this key")
        }
        button(type = ButtonType.button) {
            id = "key-again"
            +"Show the words again"
        }
    }
}

private fun Visit.needsPasswordFirst() = session == null || now - session.confirmedAt > Access.KEY_SETUP_MS / 2

fun Visit.confirmPassword(): Answer {
    checkPassword(me, form("password"))
    asked.token?.let(group.access::confirm)
    return Answer.Go("/account/key")
}

fun Visit.saveKey(): Answer {
    // Writing 24 words down takes a while: longer than for signing one change.
    if (session == null || now - session.confirmedAt > Access.KEY_SETUP_MS) throw PlainProblem("That took too long. Type your password and start again.")
    val key = Bytes.fromHex(form("public_key"), 32) ?: throw PlainProblem("The key did not arrive. Try again.")
    val proof = Bytes.fromHex(form("proof"), 64) ?: throw PlainProblem("The key did not arrive. Try again.")
    if (!KeyProof.holds(group.settings.address, me.id, key, proof)) throw PlainProblem("This browser could not sign with the new key. Try again, or use another browser.")
    group.accounts.setKey(me.id, key)
    say("Your key is ready.")
    return Answer.Go("/")
}
