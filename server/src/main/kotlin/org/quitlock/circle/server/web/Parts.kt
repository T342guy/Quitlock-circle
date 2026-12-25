/* The pieces every page is built from. The look is QuitLock's (its docs/src/dev/look.md). */
package org.quitlock.circle.server.web

import kotlinx.html.BUTTON
import kotlinx.html.ButtonType
import kotlinx.html.DIV
import kotlinx.html.DL
import kotlinx.html.FORM
import kotlinx.html.FlowContent
import kotlinx.html.FlowOrPhrasingContent
import kotlinx.html.FormMethod
import kotlinx.html.HTMLTag
import kotlinx.html.InputType
import kotlinx.html.SECTION
import kotlinx.html.button
import kotlinx.html.dd
import kotlinx.html.div
import kotlinx.html.dl
import kotlinx.html.dt
import kotlinx.html.form
import kotlinx.html.h2
import kotlinx.html.hiddenInput
import kotlinx.html.id
import kotlinx.html.input
import kotlinx.html.label
import kotlinx.html.p
import kotlinx.html.section
import kotlinx.html.span
import kotlinx.html.time
import kotlinx.html.unsafe
import org.quitlock.circle.server.words.duration
import org.quitlock.circle.server.words.utc
import java.time.Instant

/** QuitLock's line icons (its desktop/gui/src/theme/icons.rs), on a 24-unit grid. */
enum class Icon(val path: String) {
    LOCK("M7 11h10a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2zM8 11V7.5a4 4 0 0 1 8 0V11"),
    UNLOCK("M7 11h10a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2zM8 11V7.5a4 4 0 0 1 7.6-1.7"),
    HOURGLASS("M6 3h12M6 21h12M8 3v2.5a4 4 0 0 0 1.4 3L12 11l2.6-2.5A4 4 0 0 0 16 5.5V3M8 21v-2.5a4 4 0 0 1 1.4-3L12 13l2.6 2.5a4 4 0 0 1 1.4 3V21"),
    CHECK("M5 12.5l4.5 4.5L19 7"),
    APPROVALS("M12 3l7 3v5.5c0 4.4-2.9 7.8-7 9.5-4.1-1.7-7-5.1-7-9.5V6zM9 12l2.2 2.2L15.2 10"),
}

fun HTMLTag.icon(icon: Icon) = unsafe {
    // Fixed text from the enum above: nothing anyone typed.
    +"""<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="${icon.path}"/></svg>"""
}

/** The state a badge or notice is in. Its words always say it too; colour never does alone. */
enum class Tone(val css: String) { PLAIN("plain"), GOOD("petrol"), WAIT("amber"), BAD("brick") }

fun FlowOrPhrasingContent.badge(text: String, tone: Tone = Tone.PLAIN) = span("badge ${tone.css}") { +text }

/** A moment, in UTC until the page's script shows the reader's own time. */
fun FlowOrPhrasingContent.moment(ms: Long) = time {
    dateTime = Instant.ofEpochMilli(ms).toString()
    attributes["data-show"] = "time"
    +utc(ms)
}

/** "3 min ago". The full time shows on hover and to the script. */
fun FlowOrPhrasingContent.ago(ms: Long, now: Long) = time {
    dateTime = Instant.ofEpochMilli(ms).toString()
    attributes["data-show"] = "ago"
    attributes["title"] = utc(ms)
    +agoText(ms, now)
}

fun agoText(ms: Long, now: Long): String {
    val passed = now - ms
    // Whole hours and days: "2 d ago" tells as much as "2 d 3 h ago" and reads faster.
    return when {
        passed < 60_000 -> "just now"
        passed < HOUR -> "${passed / 60_000} min ago"
        passed < 48 * HOUR -> "${passed / HOUR} h ago"
        else -> "${passed / (24 * HOUR)} d ago"
    }
}

private const val HOUR = 60L * 60 * 1000

fun FlowContent.notice(tone: Tone, block: DIV.() -> Unit) = div("notice ${tone.css}") {
    if (tone == Tone.BAD) attributes["role"] = "alert"
    block()
}

/** With [hides], a part of the page that its script shows when it is time. */
fun FlowContent.card(title: String, anchor: String? = null, hides: Boolean = false, block: SECTION.() -> Unit) = section("card") {
    anchor?.let { id = it }
    if (hides) hidden() // Before the heading: a tag's attributes cannot change once something is in it.
    h2 { +title }
    block()
}

fun FlowContent.facts(block: DL.() -> Unit) = dl("facts", block = block)

fun DL.fact(name: String, value: String) = fact(name) { +value }

fun DL.fact(name: String, block: DIV.() -> Unit) {
    dt { +name }
    dd { div(block = block) }
}

/** A list of short things, one a line, or "None". */
fun FlowContent.lines(items: List<String>, css: String = "") {
    if (items.isEmpty()) span("muted") { +"None" } else items.forEach { div(css.ifEmpty { null }) { +it } }
}

fun FlowContent.muted(text: String) = p("muted") { +text }

/** A form that sends itself to [action]. */
fun FlowContent.sends(action: String, css: String? = null, block: FORM.() -> Unit) = form(action = action, method = FormMethod.post, classes = css) {
    attributes["accept-charset"] = "utf-8"
    block()
}

fun FlowContent.field(
    name: String, label: String, type: InputType = InputType.text, value: String = "", hint: String? = null,
    complete: String = "off", required: Boolean = true, max: Int? = null,
) = div("field") {
    label {
        htmlFor = name
        +label
    }
    input(type = type, name = name) {
        id = name
        if (type != InputType.password) this.value = value
        this.required = required
        max?.let { maxLength = "$it" }
        attributes["autocomplete"] = complete
        if (complete == "off") attributes["spellcheck"] = "false"
        hint?.let { attributes["aria-describedby"] = "$name-hint" }
    }
    hint?.let {
        p("hint") {
            id = "$name-hint"
            +it
        }
    }
}

/** The one filled button of a page. */
fun FlowContent.main(text: String, block: BUTTON.() -> Unit = {}) = button(type = ButtonType.submit, classes = "main") {
    block()
    +text
}

fun FlowContent.plain(text: String, block: BUTTON.() -> Unit = {}) = button(type = ButtonType.submit) {
    block()
    +text
}

/** For what lowers protection or cannot be undone. */
fun FlowContent.danger(text: String, block: BUTTON.() -> Unit = {}) = button(type = ButtonType.submit, classes = "danger") {
    block()
    +text
}

/** Asks for the password again, when it was last typed too long ago. */
fun FORM.passwordAgain(visit: Visit) {
    if (!visit.mustConfirm) return
    forWhom(visit)
    field("password", "Your password", InputType.password, hint = "Asked again before anything important.", complete = "current-password")
}

/** Tells a password manager whose password a form asks for. */
fun FORM.forWhom(visit: Visit) = input(InputType.text, name = "username") {
    value = visit.account?.nickname.orEmpty()
    readonly = true
    attributes["autocomplete"] = "username"
    hidden()
}

/**
 * A form whose [payload] is signed by the leader's key in their browser when it
 * is sent (web/circle.js). Without a script or the key, it sends nothing.
 */
fun FlowContent.signs(visit: Visit, action: String, payload: String, block: FORM.() -> Unit) = sends(action, "signs") {
    attributes["data-key"] = visit.me.publicKey?.toHex().orEmpty()
    hiddenInput(name = "payload") { value = payload }
    hiddenInput(name = "signature") { value = "" }
    passwordAgain(visit)
    p("problem") {
        attributes["role"] = "alert"
        hidden()
    }
    block()
}

fun HTMLTag.hidden() {
    attributes["hidden"] = "hidden"
}

/** How long something still has. */
fun left(until: Long, now: Long): String = duration(until - now)
