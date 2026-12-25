/* What surrounds every page: its head, the bar at the top and the line at the bottom. */
package org.quitlock.circle.server.web

import kotlinx.html.FlowContent
import kotlinx.html.HTML
import kotlinx.html.MAIN
import kotlinx.html.a
import kotlinx.html.body
import kotlinx.html.footer
import kotlinx.html.h1
import kotlinx.html.head
import kotlinx.html.header
import kotlinx.html.html
import kotlinx.html.id
import kotlinx.html.lang
import kotlinx.html.link
import kotlinx.html.main
import kotlinx.html.meta
import kotlinx.html.nav
import kotlinx.html.noScript
import kotlinx.html.p
import kotlinx.html.script
import kotlinx.html.span
import kotlinx.html.stream.createHTML
import kotlinx.html.title
import kotlinx.html.unsafe
import org.quitlock.circle.server.Version

/** Where a page belongs in the bar at the top. */
enum class Tab { PHONES, REQUESTS, LEADERS, SERVER, ACCOUNT, NONE }

/** A page with [title] as its heading. */
fun Visit.page(title: String, tab: Tab = Tab.NONE, status: Int = 200, heading: Boolean = true, block: MAIN.() -> Unit): Answer.Page {
    val notice = takeNotice()
    return Answer.Page(document(title, group.about.name, group.settings.source, { bar(this@page, tab) }) {
        notice?.let { notice(if (it.good) Tone.GOOD else Tone.BAD) { p { +it.text } } }
        if (heading) h1 { +title }
        block()
    }, status)
}

/** A page that says what went wrong. Works without a visit, for requests refused before there is one. */
fun problemPage(source: String, visit: Visit?, title: String, text: String): String =
    document(title, "QuitLock Circle", source, { visit?.let { bar(it, Tab.NONE) } }) {
        h1 { +title }
        p { +text }
        p { a("/") { +"Back to the start" } }
    }

private fun document(title: String, group: String, source: String, bar: FlowContent.() -> Unit, block: MAIN.() -> Unit): String =
    "<!DOCTYPE html>\n" + createHTML(prettyPrint = false).html {
        lang = "en"
        top("$title · $group")
        body {
            a("#main", classes = "skip") { +"Skip to the page" }
            bar()
            main {
                id = "main"
                block()
            }
            footer {
                p { +"The phone decides. Nothing here can change one unless its member accepts it there." }
                p {
                    +"QuitLock Circle ${Version.NAME} · "
                    // The licence's offer of the source, to everyone who can open a page.
                    a(source) { +"Source code" }
                    +" (AGPL-3.0)"
                }
            }
        }
    }

private fun HTML.top(title: String) = head {
    meta(charset = "utf-8")
    title { +title }
    meta("viewport", "width=device-width, initial-scale=1")
    meta("color-scheme", "light dark")
    meta("robots", "noindex")
    link("/assets/icon.svg", "icon")
    link("/assets/style.css", "stylesheet")
    script(src = "/assets/circle.js", type = "module") {}
}

private fun FlowContent.bar(visit: Visit, tab: Tab) = header {
    a("/", classes = "brand") {
        mark()
        span { +visit.group.about.name }
    }
    val me = visit.account ?: return@header
    nav {
        attributes["aria-label"] = "Pages"
        fun item(path: String, text: String, own: Tab, count: Int = 0) = a(path) {
            if (own == tab) attributes["aria-current"] = "page"
            +text
            if (count > 0) badge("$count", Tone.WAIT)
        }
        if (me.role.leads) {
            item("/phones", "Phones", Tab.PHONES)
            item("/requests", "Requests", Tab.REQUESTS, visit.group.phones.asking().size)
        } else {
            item("/", "My phone", Tab.PHONES)
        }
        item("/leaders", "Leaders", Tab.LEADERS)
        if (visit.isAdmin) item("/server", "Server", Tab.SERVER)
        item("/account", me.nickname, Tab.ACCOUNT)
    }
    sends("/sign-out", "sign-out") { plain("Sign out") }
}

/** QuitLock's mark inside a ring: one phone, and the people around it. */
private fun FlowContent.mark() = span("mark") {
    unsafe {
        +"""<svg viewBox="0 0 32 32" aria-hidden="true"><path class="line" d="M10.5 13V9.5a5.5 5.5 0 0 1 11 0V13"/><path class="body" d="M16 10.5a9 9 0 1 0 0 18a9 9 0 1 0 0-18z"/><path class="cut" d="M21 24.5l5.5 5.5"/><path class="line" d="M21 24.5l5.5 5.5"/><path class="hole" d="M16 15.7a2.3 2.3 0 1 0 0 4.6a2.3 2.3 0 1 0 0-4.6zM14.8 19.2h2.4l0.7 4.6h-3.8z"/></svg>"""
    }
}

/** Said where a page needs the leader's key. */
fun FlowContent.needsScript() = noScript { notice(Tone.BAD) { p { +"Signing needs JavaScript. Your key stays in this browser, and a script signs with it." } } }
