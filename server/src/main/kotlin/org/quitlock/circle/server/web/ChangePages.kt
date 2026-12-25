/* Changes: suggesting one, approving one from far away, and becoming a partner. */
package org.quitlock.circle.server.web

import kotlinx.html.FORM
import kotlinx.html.FlowContent
import kotlinx.html.InputType
import kotlinx.html.a
import kotlinx.html.code
import kotlinx.html.details
import kotlinx.html.div
import kotlinx.html.hiddenInput
import kotlinx.html.id
import kotlinx.html.input
import kotlinx.html.label
import kotlinx.html.li
import kotlinx.html.option
import kotlinx.html.p
import kotlinx.html.select
import kotlinx.html.span
import kotlinx.html.strong
import kotlinx.html.summary
import kotlinx.html.textArea
import kotlinx.html.ul
import org.quitlock.circle.protocol.hex
import org.quitlock.circle.protocol.text
import org.quitlock.circle.server.store.Mailbox
import org.quitlock.circle.server.store.Phone
import org.quitlock.circle.server.store.PlainProblem
import org.quitlock.circle.server.words.ConfigWords
import org.quitlock.circle.server.words.EventWords
import org.quitlock.circle.server.words.duration
import org.quitlock.circle.server.words.tierText
import org.quitlock.core.Body
import org.quitlock.core.Bytes
import org.quitlock.core.Config
import org.quitlock.core.ConfigChange
import org.quitlock.core.ConfigDiff
import org.quitlock.core.DelayTier
import org.quitlock.core.InstallPolicy
import org.quitlock.core.Json
import org.quitlock.core.Payload
import org.quitlock.core.Role
import org.quitlock.core.Setting
import org.quitlock.core.sha256
import org.quitlock.core.wireType

/** The editor's fields for lists, by the name each has in the form. */
private class ListField(val name: String, val setting: Setting, val hint: String, val of: (Config) -> Set<String>)

private val LISTS = listOf(
    ListField("app_blocklist", Setting.APP_BLOCKLIST, "One package name a line, such as com.example.app.") { it.appBlocklist },
    ListField("app_allowlist", Setting.APP_ALLOWLIST, "One package name a line. Adding one loosens protection.") { it.appAllowlist },
    ListField("browser_allowlist", Setting.BROWSER_ALLOWLIST, "Browsers QuitLock cannot configure. Adding one loosens protection.") { it.browserAllowlist },
    ListField("trusted_installers", Setting.TRUSTED_INSTALLERS, "Package names of app stores.") { it.trustedInstallers },
    ListField("url_blocklist", Setting.URL_BLOCKLIST, "One site a line, such as example.com.") { it.urlBlocklist },
    ListField("url_allowlist", Setting.URL_ALLOWLIST, "Sites allowed even if a blocked entry covers them. Adding one loosens protection.") { it.urlAllowlist },
)

private fun configOf(phone: Phone): Config {
    val config = phone.overview?.config?.let(Config::parse) ?: throw PlainProblem("This phone has not reported its settings yet.")
    // Saying it back without what this version cannot read would remove it.
    if (config.hasUnknownKeys) throw PlainProblem("This phone has settings this server does not know, so it cannot edit them. Update the server first.")
    return config
}

/** The form, filled in with the phone's settings, or with what was typed when coming back from the review. */
fun Visit.suggestPage(problem: String? = null): Answer {
    val phone = phone()
    val config = configOf(phone)
    val typed = asked.form.takeIf { "dns_host" in it }
    fun value(name: String, now: String) = typed?.get(name) ?: now
    fun on(name: String, now: Boolean) = if (typed != null) name in typed else now
    return page("Suggest a change for ${phone.alias}", Tab.PHONES, status = if (problem == null) 200 else 400) {
        problem?.let { notice(Tone.BAD) { p { +it } } }
        p { +"${if (me.role.leads) phone.alias else "You"} will see it on the phone, and nothing changes until it is accepted there. You can look it over before it is sent." }
        sends("/phones/${phone.id}/suggest") {
            card(ConfigWords.settingName(Setting.DNS_HOST)) {
                field("dns_host", "DNS filter", value = value("dns_host", config.dnsHost), hint = "The host name of a DNS-over-TLS filter.", max = 253)
                field("dns_fallback", "Fallback DNS filter", value = value("dns_fallback", config.dnsFallback.orEmpty()), hint = "Used while the first one does not answer. From another provider, or empty for none.", required = false, max = 253)
            }
            card("Delay and installs") {
                choice("delay_tier", ConfigWords.settingName(Setting.DELAY_TIER), value("delay_tier", config.delayTier.wire), DelayTier.entries.map { it.wire to tierText(it) })
                choice("install_policy", ConfigWords.settingName(Setting.INSTALL_POLICY), value("install_policy", config.installPolicy.wire), InstallPolicy.entries.map { it.wire to ConfigWords.policyName(it) })
            }
            card("Chrome") {
                check("safesearch", ConfigWords.settingName(Setting.SAFESEARCH), on("safesearch", config.forceSafeSearch))
                check("no_incognito", ConfigWords.settingName(Setting.NO_INCOGNITO), on("no_incognito", config.disableIncognito))
                check("safe_sites", ConfigWords.settingName(Setting.SAFE_SITES), on("safe_sites", config.safeSites))
            }
            card("Apps and sites") {
                for (list in LISTS) area(list.name, ConfigWords.settingName(list.setting), value(list.name, list.of(config).sorted().joinToString("\n")), list.hint)
            }
            card("Say why") { field("note", "A few words for ${if (me.role.leads) phone.alias else "your leaders"}", value = value("note", ""), required = false, max = Mailbox.MAX_NOTE) }
            div("actions") {
                main("Look it over")
                a("/phones/${phone.id}", classes = "button") { +"Cancel" }
            }
        }
    }
}

private fun FlowContent.choice(name: String, label: String, value: String, options: List<Pair<String, String>>) = div("field") {
    label {
        htmlFor = name
        +label
    }
    select {
        id = name
        this.name = name
        for ((wire, words) in options) option {
            this.value = wire
            selected = wire == value
            +words
        }
    }
}

private fun FlowContent.check(name: String, label: String, on: Boolean) = label("check") {
    input(InputType.checkBox, name = name) { checked = on }
    span { +label }
}

private fun FlowContent.area(name: String, label: String, value: String, hint: String) = div("field") {
    label {
        htmlFor = name
        +label
    }
    textArea(rows = "${(value.lines().size + 1).coerceIn(2, 10)}") {
        id = name
        this.name = name
        attributes["spellcheck"] = "false"
        attributes["autocapitalize"] = "none"
        attributes["aria-describedby"] = "$name-hint"
        +value
    }
    p("hint") {
        id = "$name-hint"
        +hint
    }
}

/** The config typed into the editor. What is wrong with it is said by the same rules the phone has. */
private fun Visit.typedConfig(): Config {
    fun list(name: String) = form(name).lines().map(String::trim).filter(String::isNotEmpty).toSet()
    val typed = Config(
        dnsHost = form("dns_host").trim().lowercase(),
        dnsFallback = form("dns_fallback").trim().lowercase().ifEmpty { null },
        delayTier = DelayTier.entries.firstOrNull { it.wire == form("delay_tier") } ?: throw PlainProblem("Pick a delay."),
        installPolicy = InstallPolicy.entries.firstOrNull { it.wire == form("install_policy") } ?: throw PlainProblem("Pick who may install apps."),
        trustedInstallers = list("trusted_installers"),
        appBlocklist = list("app_blocklist"),
        appAllowlist = list("app_allowlist"),
        browserAllowlist = list("browser_allowlist"),
        forceSafeSearch = "safesearch" in asked.form,
        disableIncognito = "no_incognito" in asked.form,
        safeSites = "safe_sites" in asked.form,
        urlBlocklist = list("url_blocklist"),
        urlAllowlist = list("url_allowlist"),
        hasUnknownKeys = false,
    )
    if (Config.isValid(typed.toJson())) return typed
    // Name what is wrong: put each part, alone, into a config that is known to be right.
    val fine = Config.DEFAULT
    fun wrong(config: Config) = !Config.isValid(config.toJson())
    fun first(items: Set<String>, put: (Set<String>) -> Config) = items.firstOrNull { wrong(put(setOf(it))) }
    if (wrong(fine.copy(dnsHost = typed.dnsHost, dnsFallback = null))) throw PlainProblem("“${typed.dnsHost}” is not a host name.")
    typed.dnsFallback?.let { if (wrong(fine.copy(dnsHost = "dns.example.org", dnsFallback = it))) throw PlainProblem("“$it” is not a host name.") }
    if (wrong(fine.copy(dnsHost = typed.dnsHost, dnsFallback = typed.dnsFallback))) throw PlainProblem("The fallback DNS filter must be from another provider than the first one.")
    for (apps in listOf(typed.appBlocklist, typed.appAllowlist, typed.browserAllowlist, typed.trustedInstallers)) {
        first(apps) { fine.copy(appBlocklist = it) }?.let { throw PlainProblem("“$it” is not a package name. It looks like com.example.app.") }
    }
    for (sites in listOf(typed.urlBlocklist, typed.urlAllowlist)) {
        first(sites) { fine.copy(urlBlocklist = it) }?.let { throw PlainProblem("“$it” is not a site. It cannot have spaces in it.") }
    }
    throw PlainProblem("One of the lists is too long for the phone. It takes up to 1000 entries.")
}

/** What the change does, in the phone's own judgement, and the button that sends it. */
fun Visit.reviewPage(): Answer {
    val phone = phone()
    val current = configOf(phone)
    if (form("step") == "edit") return suggestPage()
    val (proposed, payload) = try {
        typedConfig().let { it to group.leaderDesk.suggestionPayload(phone, it) }
    } catch (e: PlainProblem) {
        return suggestPage(e.message)
    }
    val changes = ConfigDiff.of(current, proposed)
    val signs = me.publicKey != null && me.publicKey in phone.partnerKeys
    return page("Look it over", Tab.PHONES) {
        card("What changes on ${phone.alias}") {
            changes(changes)
            p { +whenItApplies(phone, Config.isTightening(current, proposed)) }
        }
        val action = "/phones/${phone.id}/suggestions"
        val send: FORM.() -> Unit = {
            hiddenInput(name = "note") { value = form("note") }
            div("actions") { main(if (signs) "Sign and send" else "Send") }
        }
        if (signs) {
            needsScript()
            p { +"Your browser signs it with your key, so it counts as your approval too." }
            signs(this@reviewPage, action, payload.hex(), send)
        } else {
            p { +if (me.role.leads) "You are not a partner on this phone, so this goes as a draft without your signature." else "This goes to your phone as a draft. Accept it there, and your leaders can approve it if it needs them." }
            sends(action) {
                hiddenInput(name = "payload") { value = payload.hex() }
                send()
            }
        }
        sends("/phones/${phone.id}/suggest") {
            for ((name, value) in asked.form) if (name != "step") hiddenInput(name = name) { this.value = value }
            hiddenInput(name = "step") { value = "edit" }
            plain("Change it")
        }
    }
}

fun Visit.sendSuggestion(): Answer {
    val phone = phone()
    val signature = asked.form["signature"]
    if (signature != null) confirm()
    group.leaderDesk.suggest(me, phone, payload(), signature?.let { signature() }, form("note"))
    say(if (me.role.leads) "Sent. ${phone.alias} will see it at the phone's next sync." else "Sent to your phone. Accept it there.")
    return Answer.Go("/phones/${phone.id}")
}

fun FlowContent.changes(changes: List<ConfigChange>) = ul("changes") {
    for (change in changes) li {
        if (change.tightening) badge("Tightens", Tone.GOOD) else badge("Loosens", Tone.BAD)
        span { +ConfigWords.describe(change) }
    }
}

private fun whenItApplies(phone: Phone, tightening: Boolean): String {
    val delay = phone.overview?.config?.let(Config::parse)?.delayTier?.let { duration(it.millis) } ?: "the delay"
    return when {
        phone.overview?.status?.text("state") != "armed" -> "This phone is not armed, so it applies without a delay once everyone it needs has approved."
        tightening -> "It only adds protection, so it applies as soon as it is accepted on the phone."
        else -> "It loosens protection. Once accepted, it needs the partners the phone's rule asks for, then waits $delay. The owner can cancel it at any time."
    }
}

fun Visit.takeBack(): Answer {
    val phone = phone()
    val item = group.mailbox.open(phone.id).firstOrNull { it.item.id == path("item") } ?: throw PlainProblem("That was already answered.")
    val own = item.item.from == me.id || (item.byMember && phone.accountId == me.id)
    if (!own && !isAdmin) throw NotFound()
    group.mailbox.takeBack(phone.id, item.item.id)
    say("Taken back. If the phone has it already, it goes away at the next sync.")
    return Answer.Go("/phones/${phone.id}")
}

// Approving.

fun Visit.waitingPage(): Answer {
    val phone = phone()
    val payload = group.leaderDesk.waitingPayload(phone)
    val waiting = phone.overview?.status?.get("waiting") as? Json.Obj
    if (payload == null || waiting == null) return page("Nothing is waiting", Tab.PHONES) {
        p { +"No change is waiting for approval on ${phone.alias}." }
        p { a("/phones/${phone.id}") { +"Back to ${phone.alias}" } }
    }
    val parsed = (Payload.parse(payload) as? Payload.Companion.Parsed.Ok)?.payload
    return page("A change waits on ${phone.alias}", Tab.PHONES) {
        p { a("/phones/${phone.id}") { +"Back to ${phone.alias}" } }
        card(EventWords.typeName(waiting.text("type").orEmpty())) {
            if (parsed == null) p { +"This server cannot read this change. Look at it in the QuitLock desktop app." }
            else {
                whatItDoes(this@waitingPage, phone, parsed.body)
                p("muted") {
                    +"Expires "
                    moment(parsed.expires)
                }
            }
        }
        card("Approvals") { tally(this@waitingPage, phone, waiting) }
        if (!me.role.leads) return@page
        val problem = group.leaderDesk.problemWithApproving(me, phone)
        if (problem != null) return@page muted(problem)
        needsScript()
        signs(this@waitingPage, "/phones/${phone.id}/approve", payload.hex()) {
            hiddenInput(name = "shown") { value = sha256(payload).toHex() }
            div("actions") { main("Approve") }
        }
        muted("Your browser signs exactly this change with your key. The phone collects it at its next sync. If you disagree, talk to ${phone.alias}: without your approval it goes nowhere.")
    }
}

private fun FlowContent.whatItDoes(visit: Visit, phone: Phone, body: Body) {
    when (body) {
        is Body.Config -> {
            val current = (body.replaces ?: phone.overview?.config)?.let(Config::parse)
            val proposed = Config.parse(body.config)
            if (current == null || proposed == null) return p { +"This server cannot read these settings. Look at them in the QuitLock desktop app." }
            changes(ConfigDiff.of(current, proposed))
            p { +whenItApplies(phone, Config.isTightening(current, proposed)) }
        }
        is Body.KeyAdd -> {
            p { +if (body.role == Role.PARTNER) "Makes this person a partner:" else "Lets this key speak for the owner:" }
            person(visit, body.publicKey)
        }
        is Body.KeyRemove -> {
            p { +if (body.role == Role.PARTNER) "This person is a partner no more:" else "This key speaks for the owner no more:" }
            person(visit, body.publicKey)
        }
        is Body.PartnerRemove -> {
            val key = body.publicKey
            if (key == null) p { +"Removes the partner. The owner alone then decides." } else {
                p { +"This person is a partner no more:" }
                person(visit, key)
            }
        }
        is Body.SetRule -> {
            p { +"Changes what the partners' approval is needed for:" }
            ul { EventWords.rule(body.rule).forEach { li { +it } } }
        }
        Body.Exit -> p {
            strong { +"Removes QuitLock from this phone." }
            +" All protection ends when the delay is over."
        }
        is Body.Update, is Body.PhoneSecret, is Body.Enrol -> p { +"The owner decides this alone." }
    }
    details {
        summary { +"What is signed" }
        p("muted") { +"Type ${body.wireType}, in QuitLock's own bundle format." }
        code("block") { +(visit.group.leaderDesk.waitingPayload(phone)?.let { String(it, Charsets.UTF_8) }.orEmpty()) }
    }
}

fun Visit.approve(): Answer {
    val phone = phone()
    confirm()
    group.leaderDesk.approve(me, phone, Bytes.fromHex(form("shown"), 32) ?: throw PlainProblem("This page is not complete. Reload it."), signature())
    say("Approved. ${phone.alias}'s phone collects it at its next sync.")
    return Answer.Go("/phones/${phone.id}")
}

// Becoming a partner.

fun Visit.partnerPage(): Answer {
    val phone = phone()
    if (me.publicKey == null) return Answer.Go("/account/key")
    return page("Become a partner on ${phone.alias}", Tab.PHONES) {
        p { +"Partners approve what loosens protection. ${phone.alias} sees who you are, with your key's fingerprint, and decides on the phone." }
        if (phone.partnerKeys.isNotEmpty() && phone.overview?.status?.text("state") == "armed") notice(Tone.WAIT) {
            p { +"This phone is armed and has a partner already. Another one counts as loosening: it needs the present partners' approval and the full delay, and only one change can wait at a time." }
        }
        if (me.publicKey in phone.partnerKeys) return@page muted("You are a partner on this phone.")
        if (group.leaderDesk.asked(me, phone)) return@page muted("You have asked. It is waiting on the phone.")
        needsScript()
        signs(this@partnerPage, "/phones/${phone.id}/partner", group.leaderDesk.partnerPayload(phone, me).hex()) {
            div("actions") {
                main("Ask ${phone.alias}")
                a("/phones/${phone.id}", classes = "button") { +"Cancel" }
            }
        }
    }
}

fun Visit.askToBePartner(): Answer {
    val phone = phone()
    confirm()
    group.leaderDesk.becomePartner(me, phone, payload(), signature())
    say("Asked. ${phone.alias} will see it at the phone's next sync.")
    return Answer.Go("/phones/${phone.id}")
}

fun Visit.payload(): ByteArray = hexForm("payload")
fun Visit.signature(): ByteArray = hexForm("signature")

private fun Visit.hexForm(name: String): ByteArray {
    val hex = form(name)
    return Bytes.fromHex(hex, hex.length / 2)?.toByteArray()?.takeIf { it.isNotEmpty() && hex.length % 2 == 0 }
        ?: throw PlainProblem("This page did not sign anything. Turn JavaScript on, and check that this browser has your key.")
}
