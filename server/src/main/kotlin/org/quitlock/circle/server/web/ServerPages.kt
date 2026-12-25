/* For admins: what the group sets for itself, how the server is doing, and removing a phone. */
package org.quitlock.circle.server.web

import dev.t342.tracemark.Level
import dev.t342.tracemark.Metrics
import dev.t342.tracemark.Record
import dev.t342.tracemark.Tracemark
import kotlinx.html.InputType
import kotlinx.html.a
import kotlinx.html.code
import kotlinx.html.details
import kotlinx.html.div
import kotlinx.html.input
import kotlinx.html.label
import kotlinx.html.li
import kotlinx.html.p
import kotlinx.html.span
import kotlinx.html.summary
import kotlinx.html.ul
import org.quitlock.circle.protocol.Names
import org.quitlock.circle.server.Logs
import org.quitlock.circle.server.Version
import org.quitlock.circle.server.store.Mailbox
import org.quitlock.circle.server.words.duration
import org.quitlock.circle.server.words.size
import java.nio.file.Files

fun Visit.serverPage(): Answer = page("Server", Tab.SERVER) {
    card("Group") {
        sends("/server") {
            field("name", "Group name", value = group.about.name, hint = "Members see it on their phones.", max = Names.MAX_TITLE)
            label("check") {
                input(InputType.checkBox, name = "open") { checked = group.about.open }
                span { +"New phones may ask to join" }
            }
            main("Save")
        }
        p {
            +"Titles, roles and invitations are on the "
            a("/leaders") { +"Leaders" }
            +" page."
        }
    }
    card("Debug") {
        facts {
            fact("Version", Version.NAME)
            fact("Address", group.settings.address.url)
            fact("Running for", duration(now - group.started))
            fact("Java", "${Runtime.version()} on ${System.getProperty("os.name")} ${System.getProperty("os.arch")}")
            fact("Memory in use", Runtime.getRuntime().let { size(it.totalMemory() - it.freeMemory()) + " of " + size(it.maxMemory()) })
            fact("Data") {
                val file = group.settings.data.resolve("circle.db")
                +if (Files.exists(file)) "${size(Files.size(file))}, with ${size(Files.getFileStore(file).usableSpace)} free" else "In memory"
            }
            fact("Phones", "${group.phones.members().size} in the group, ${group.phones.asking().size} asking")
        }
        details {
            summary { +"Counters since it started" }
            code("block") { +Metrics.snapshot().joinToString("\n").ifEmpty { "Nothing counted yet." } }
        }
        val warnings = Tracemark.ringBuffer?.snapshot().orEmpty().filter { it.level >= Level.Warn }.takeLast(20).asReversed()
        details {
            summary { +"Recent warnings (${warnings.size})" }
            if (warnings.isEmpty()) muted("None.") else ul("history") {
                for (record in warnings) li {
                    moment(record.epochMillis)
                    span { +inWords(record) }
                }
            }
        }
        div("actions") { a("/server/log", classes = "button") { +"Download server log" } }
        muted("The log names nobody. It has IDs, counts and times, and never what a phone reported.")
    }
}

private fun inWords(record: Record): String =
    "${record.level.name}: ${record.message}" + record.fields.joinToString("") { (name, value) -> " $name=$value" }

fun Visit.saveServer(): Answer {
    group.about.name = form("name")
    group.about.open = "open" in asked.form
    say("Saved.")
    return Answer.Go("/server")
}

fun serverLog(): Answer = Answer.Download("circle-server-log.txt", Logs.report())

// Asking for an app log, and removing a phone.

fun Visit.askLogPage(): Answer {
    val phone = phone()
    return page("Ask for ${phone.alias}'s app log", Tab.PHONES) {
        p { +"QuitLock's log helps to find out why something does not work. ${phone.alias} gets a request on the phone and decides whether to send it." }
        sends("/phones/${phone.id}/ask-log", "narrow") {
            field("note", "Say why", required = false, max = Mailbox.MAX_NOTE)
            div("actions") {
                main("Ask")
                a("/phones/${phone.id}", classes = "button") { +"Cancel" }
            }
        }
    }
}

fun Visit.askLog(): Answer {
    val phone = phone()
    group.leaderDesk.askForLog(me, phone, form("note"))
    say("Asked. ${phone.alias} will see it at the phone's next sync.")
    return Answer.Go("/phones/${phone.id}")
}

fun Visit.removePhonePage(): Answer {
    val phone = phone()
    return page("Remove ${phone.alias}?", Tab.PHONES) {
        p { +"This deletes the history, settings and app logs ${phone.alias}'s phone has sent, and their account here. It cannot be undone." }
        p { +"The phone keeps its protection and its partners. To join again, ${phone.alias} asks again from the phone." }
        sends("/phones/${phone.id}/remove") {
            passwordAgain(this@removePhonePage)
            div("actions") {
                danger("Remove ${phone.alias}")
                a("/phones/${phone.id}", classes = "button") { +"Cancel" }
            }
        }
    }
}

fun Visit.removePhone(): Answer {
    confirm()
    val phone = phone()
    group.phones.remove(phone.id)
    say("${phone.alias} is removed, with everything the phone had sent.")
    return Answer.Go("/phones")
}
