/* The phones: the list a leader starts from, and everything about one of them. */
package org.quitlock.circle.server.web

import kotlinx.html.DIV
import kotlinx.html.FlowContent
import kotlinx.html.MAIN
import kotlinx.html.a
import kotlinx.html.code
import kotlinx.html.details
import kotlinx.html.div
import kotlinx.html.h1
import kotlinx.html.h3
import kotlinx.html.li
import kotlinx.html.ol
import kotlinx.html.p
import kotlinx.html.span
import kotlinx.html.strong
import kotlinx.html.summary
import kotlinx.html.ul
import org.quitlock.circle.protocol.Answer.Step
import org.quitlock.circle.protocol.Item
import org.quitlock.circle.protocol.PhoneRequest
import org.quitlock.circle.protocol.number
import org.quitlock.circle.protocol.obj
import org.quitlock.circle.protocol.list
import org.quitlock.circle.protocol.text
import org.quitlock.circle.protocol.texts
import org.quitlock.circle.server.store.Phone
import org.quitlock.circle.server.store.SentItem
import org.quitlock.circle.server.words.ConfigWords
import org.quitlock.circle.server.words.EventWords
import org.quitlock.circle.server.words.count
import org.quitlock.circle.server.words.duration
import org.quitlock.circle.server.words.size
import org.quitlock.circle.server.words.tierText
import org.quitlock.core.Bytes
import org.quitlock.core.Config
import org.quitlock.core.DelayTier
import org.quitlock.core.Json
import org.quitlock.core.Rule
import org.quitlock.core.fingerprint
import kotlin.math.abs

/** How a phone is doing, from its last report. */
class State(val words: String, val means: String, val tone: Tone, val icon: Icon)

fun stateOf(phone: Phone): State {
    val status = phone.overview?.status
    return when {
        status == null -> State("Not heard from yet", "It has joined, and sends its first report the next time it syncs.", Tone.PLAIN, Icon.UNLOCK)
        status.text("state") == "armed" -> State("Armed", "Protection is on. Loosening it needs approval and time.", Tone.GOOD, Icon.LOCK)
        status.text("state") == "unarmed" -> State("Not armed", "Set up, but protection is not on yet.", Tone.PLAIN, Icon.UNLOCK)
        else -> State("Not protected", "QuitLock is no longer in charge of this phone.", Tone.BAD, Icon.UNLOCK)
    }
}

/** What stands out about a phone, for its row and the top of its page. */
private fun FlowContent.flags(visit: Visit, phone: Phone) {
    val status = phone.overview?.status ?: return
    if (status.obj("pending") != null) badge("Counting down", Tone.WAIT)
    if (status.obj("waiting") != null) badge("Waiting for approval", Tone.WAIT)
    if (status.texts("self_check").isNotEmpty()) badge("Self-check found something", Tone.BAD)
    if (phone.chainBroken != null) badge("History has a gap", Tone.BAD)
    if (visit.me.role.leads && visit.me.publicKey !in phone.partnerKeys) badge("You are not a partner")
}

fun Visit.phonesPage(): Answer = page("Phones", Tab.PHONES) {
    val phones = group.phones.members()
    val asking = group.phones.asking()
    keyReminder(this@phonesPage)
    if (asking.isNotEmpty()) notice(Tone.WAIT) {
        p {
            +"${count(asking.size, "phone asks", "phones ask")} to join. "
            a("/requests") { +"See who" }
        }
    }
    val mine = phones.filter { group.leaderDesk.problemWithApproving(me, it) == null }
    if (mine.isNotEmpty()) card("Waiting for you") {
        ul("rows") {
            for (phone in mine) li {
                a("/phones/${phone.id}/waiting") { strong { +phone.alias } }
                span("muted") { +EventWords.typeName(phone.overview?.status?.obj("waiting")?.text("type").orEmpty()) }
            }
        }
    }
    if (phones.isEmpty()) {
        card("No phones yet") {
            p { +"A member joins from their own phone, and only from there:" }
            ol {
                li { +"In QuitLock, they open Settings and tap Join a group." }
                li {
                    +"They type this address: "
                    strong { +group.settings.address.name }
                }
                li { +"Their request shows up here, and you accept it together." }
            }
            muted("Join before arming if you can. On an armed phone, each leader after the first waits out the full delay.")
        }
        return@page
    }
    ul("rows phones") {
        for (phone in phones) li {
            val state = stateOf(phone)
            a("/phones/${phone.id}") { strong { +phone.alias } }
            div("badges") {
                badge(state.words, state.tone)
                flags(this@phonesPage, phone)
            }
            span("muted") {
                +"${phone.device.name} · heard from "
                ago(phone.lastHeard, now)
            }
        }
    }
}

/** A leader without a key can look, but cannot accept, suggest or approve. */
fun FlowContent.keyReminder(visit: Visit) {
    if (visit.me.role.leads && visit.me.publicKey == null) notice(Tone.WAIT) {
        p {
            +"You have no key yet, so you cannot accept phones or approve changes. "
            a("/account/key") { +"Make your key" }
        }
    }
}

fun Visit.phonePage(): Answer {
    val phone = phone()
    val leads = me.role.leads
    return page(phone.alias, Tab.PHONES, heading = false) {
        div("state ${stateOf(phone).tone.css}") {
            val state = stateOf(phone)
            span("disc") { icon(state.icon) }
            div {
                h1 { +phone.alias }
                p("big") { +state.words }
                p { +state.means }
                div("badges") { flags(this@phonePage, phone) }
            }
        }
        waitingCards(this@phonePage, phone)
        div("actions") {
            if (phone.overview?.config != null) a("/phones/${phone.id}/suggest", classes = "button") { +"Suggest a change" }
            if (leads && me.publicKey != null && me.publicKey !in phone.partnerKeys) a("/phones/${phone.id}/partner", classes = "button") { +"Become a partner" }
            if (leads) a("/phones/${phone.id}/ask-log", classes = "button") { +"Ask for an app log" }
        }
        who(this@phonePage, phone)
        device(phone)
        protection(phone)
        activity(this@phonePage, phone)
        debug(this@phonePage, phone)
        if (leads) card("Remove this phone") {
            p { +"This deletes everything ${phone.alias}'s phone has sent, and their account here. The phone keeps its protection, and its partners." }
            a("/phones/${phone.id}/remove", classes = "button danger") { +"Remove from the group" }
        } else card("Leave the group") {
            p { +"Leave from your phone, in QuitLock's group screen. It works at once, needs nobody's approval, and deletes everything held here about your phone." }
        }
    }
}

private fun MAIN.waitingCards(visit: Visit, phone: Phone) {
    val status = phone.overview?.status ?: return
    status.obj("pending")?.let { pending ->
        val deadline = (pending.number("deadline") ?: 0) - phone.clockAhead
        card("Counting down") {
            p { strong { +EventWords.pendingKind(pending.text("kind").orEmpty()) } }
            p {
                if (deadline > visit.now) {
                    +"Takes effect in "
                    span("timer") { +left(deadline, visit.now) }
                } else +"Its time is up, and the phone has not been heard from since."
            }
            muted("Only the phone can cancel it.")
        }
    }
    status.obj("waiting")?.let { waiting ->
        card("Waiting for approval") {
            p { strong { +EventWords.typeName(waiting.text("type").orEmpty()) } }
            tally(visit, phone, waiting)
            if (phone.waiting != null) a("/phones/${phone.id}/waiting", classes = "button") {
                +if (visit.me.role.leads && visit.group.leaderDesk.problemWithApproving(visit.me, phone) == null) "Look and approve" else "Look at it"
            }
        }
    }
}

private fun FlowContent.who(visit: Visit, phone: Phone) = card("Who") {
    facts {
        fact("Alias", phone.alias)
        fact("Group", "${visit.group.about.name} (${visit.group.settings.address.name})")
        fact("Joined") { phone.joined?.let { moment(it) } }
        fact("Last heard from") { ago(phone.lastHeard, visit.now) }
        fact("Partners on this phone") {
            if (phone.partnerKeys.isEmpty()) span("muted") { +"None yet" }
            phone.partnerKeys.forEach { person(visit, it) }
        }
    }
}

/** Whose key this is, with its fingerprint. A key nobody here has is shown as just that. */
fun FlowContent.person(visit: Visit, key: Bytes) = div("person") {
    val leader = visit.group.accounts.leaders().firstOrNull { it.publicKey == key }
    span { +(leader?.fullName ?: "Someone outside this group") }
    code { +fingerprint(key) }
}

private fun FlowContent.device(phone: Phone) = card("Phone") {
    val device = phone.device
    facts {
        fact("Model", device.name)
        if (device.system.isNotEmpty()) fact("System", device.system)
        for ((name, value) in device.details) fact(name.replaceFirstChar(Char::uppercase), value)
        phone.overview?.let { fact("QuitLock", if (it.build == "release") it.appVersion else "${it.appVersion} (${it.build} build)") }
    }
}

private fun FlowContent.protection(phone: Phone) = card("Protection") {
    val overview = phone.overview ?: return@card muted("Nothing reported yet.")
    val status = overview.status
    facts {
        fact("State", stateOf(phone).words)
        fact("Approval", if (status.texts("partner_keys").isEmpty()) "Solo: the owner alone" else "With ${count(status.texts("partner_keys").size, "partner")}")
        Rule.parse(status["rule"])?.let { rule -> fact("Partners' rule") { lines(EventWords.rule(rule)) } }
        fact("Self-check") {
            val problems = status.texts("self_check")
            if (problems.isEmpty()) +"All protections in place" else lines(problems)
        }
        if (status["dns_fallback_in_use"] == Json.Bool(true)) fact("DNS now", "On the fallback filter: the first one did not answer")
        val config = overview.config?.let(Config::parse)
        if (config == null) DelayTier.entries.firstOrNull { it.wire == status.text("delay_tier") }?.let { fact("Delay", tierText(it)) }
        else for ((name, values) in ConfigWords.facts(config)) fact(name) { lines(values) }
        status.list("suspended")?.let { apps ->
            fact("Suspended apps") {
                lines(apps.filterIsInstance<Json.Obj>().map { "${it.text("package").orEmpty()}: ${EventWords.suspendedBecause(it.text("reason").orEmpty())}" })
            }
        }
    }
    muted("As the phone last reported it.")
}

private fun FlowContent.activity(visit: Visit, phone: Phone) = card("Activity") {
    val sent = visit.group.mailbox.recent(phone.id)
    if (sent.isNotEmpty()) {
        h3 { +"Sent to this phone" }
        ul("rows") { sent.forEach { li { item(visit, phone, it) } } }
    }
    h3 { +"History" }
    val entries = visit.group.phones.history(phone.id, count = 10)
    if (entries.isEmpty()) muted("Nothing yet.") else {
        historyRows(entries)
        p { a("/phones/${phone.id}/history") { +"The whole history" } }
    }
}

private fun FlowContent.item(visit: Visit, phone: Phone, sent: SentItem) {
    val from = sent.item.from?.let(visit.group.accounts::find)
    val sender = when {
        sent.byMember -> phone.alias
        from != null -> from.nickname
        else -> "Someone who has left"
    }
    span {
        +when (sent.item.kind) {
            Item.Kind.ADD_LEADER -> "$sender asks to be a partner"
            Item.Kind.SUGGESTION -> "$sender suggests a change"
            Item.Kind.LOG_REQUEST -> "$sender asks for the app log"
        }
        if (sent.item.note.isNotEmpty()) +": “${sent.item.note}”"
    }
    div("badges") {
        when {
            sent.step == Step.ACCEPTED -> badge("Accepted", Tone.GOOD)
            sent.step == Step.DECLINED -> badge("Declined")
            sent.step == Step.FAILED -> badge("Did not work: ${EventWords.why(sent.code)}", Tone.BAD)
            sent.expires <= visit.now -> badge("Expired")
            else -> badge("Not answered yet", Tone.WAIT)
        }
    }
    span("muted") { ago(sent.answered ?: sent.created, visit.now) }
    val own = sent.item.from == visit.me.id || (sent.byMember && phone.accountId == visit.me.id)
    if (sent.step == null && sent.expires > visit.now && (own || visit.isAdmin)) {
        sends("/phones/${phone.id}/items/${sent.item.id}/take-back") { plain("Take back") }
    }
}

fun FlowContent.historyRows(entries: List<Json.Obj>) = ul("history") {
    for (entry in entries) li {
        moment(entry.number("t") ?: 0)
        span { +EventWords.describe(entry) }
    }
}

private fun FlowContent.debug(visit: Visit, phone: Phone) = card("Debug") {
    val overview = phone.overview
    facts {
        fact("Last sync") { ago(phone.lastHeard, visit.now) }
        fact("Last error", overview?.lastError ?: "None")
        fact("Clock", when {
            overview == null -> "Not known yet"
            abs(phone.clockAhead) < 60_000 -> "Right"
            else -> "${duration(abs(phone.clockAhead))} ${if (phone.clockAhead > 0) "ahead" else "behind"}"
        })
        fact("History", phone.chainBroken?.let { "Entry $it does not follow on from the one before" } ?: "Every entry follows on from the one before")
        fact("Group protocol", "Version ${PhoneRequest.VERSION}")
        fact("Device ID") { code { +phone.deviceId.toHex() } }
        fact("Phone's ID in the server log") { code { +phone.id } }
        fact("App logs") {
            val logs = visit.group.phones.logs(phone.id)
            if (logs.isEmpty()) span("muted") { +"None sent" }
            for (log in logs) div {
                a("/phones/${phone.id}/logs/${log.id}") { moment(log.received) }
                +" · ${size(log.size)}"
            }
        }
    }
    if (overview != null) details {
        summary { +"Status as the phone sent it" }
        code("block") { +String(org.quitlock.core.CanonicalJson.encode(overview.status), Charsets.UTF_8) }
    }
}

fun Visit.historyPage(): Answer {
    val phone = phone()
    val before = query("before")?.toLongOrNull() ?: Long.MAX_VALUE
    val entries = group.phones.history(phone.id, before, PER_PAGE)
    return page("History of ${phone.alias}", Tab.PHONES) {
        p { a("/phones/${phone.id}") { +"Back to ${phone.alias}" } }
        phone.chainBroken?.let {
            notice(Tone.BAD) { p { +"Entry $it does not follow on from the one before. Entries may be missing, or the phone's storage was damaged." } }
        }
        if (entries.isEmpty()) muted("Nothing more.") else historyRows(entries)
        div("actions") {
            val last = entries.lastOrNull()?.number("i") ?: 0
            if (entries.size == PER_PAGE && last > 0) a("/phones/${phone.id}/history?before=$last", classes = "button") { +"Older" }
            a("/phones/${phone.id}/history.jsonl", classes = "button") { +"Download" }
        }
        p("muted") {
            +"The server keeps the newest 5000 entries, as the phone does. "
            code { +"quitlock log verify" }
            +" can check a download."
        }
    }
}

private const val PER_PAGE = 100

fun Visit.historyFile(): Answer = phone().let { Answer.Download("history-${it.id}.jsonl", group.phones.historyFile(it.id)) }

fun Visit.appLog(): Answer {
    val phone = phone()
    val log = group.phones.log(phone.id, path("log")) ?: throw NotFound()
    return Answer.Download("app-log-${phone.id}-${path("log")}.txt", log)
}

/** How many have approved, of how many it takes, and who. Counted as the phone counts it. */
fun FlowContent.tally(visit: Visit, phone: Phone, waiting: Json.Obj) {
    val tally = tallyOf(phone, waiting)
    p { +"${tally.approved} of ${tally.required} approvals" }
    ul("marks") {
        for (mark in tally.marks) li {
            val here = mark.partnerKey?.let { key ->
                visit.group.leaderDesk.waitingPayload(phone)?.let { org.quitlock.core.keyId(key) in visit.group.mailbox.approvals(phone.id, it) }
            } == true
            span("disc small ${if (mark.approved || here) "petrol" else "plain"}") { if (mark.approved || here) icon(Icon.CHECK) }
            val key = mark.partnerKey
            div {
                if (mark.owner) span { +"${phone.alias} (owner)" } else if (key != null) person(visit, key) else span { +"The partner" }
                span("muted") { +if (mark.approved) "Approved" else if (here) "Approved here. The phone collects it at its next sync" else "Has not approved" }
            }
        }
    }
}

private fun tallyOf(phone: Phone, waiting: Json.Obj): org.quitlock.core.ApprovalTally {
    fun roles(key: String) = waiting.texts(key).mapNotNull { wire -> org.quitlock.core.Role.entries.firstOrNull { it.wire == wire } }.toSet()
    fun keys(from: Json.Obj?, key: String) = from?.texts(key).orEmpty().mapNotNull { Bytes.fromHex(it, 32) }
    return org.quitlock.core.ApprovalTally.of(
        roles("approved"), roles("needs"), keys(waiting, "approved_partners"),
        (waiting.number("partners_needed") ?: 0).toInt(), keys(phone.overview?.status, "partner_keys"),
    )
}
