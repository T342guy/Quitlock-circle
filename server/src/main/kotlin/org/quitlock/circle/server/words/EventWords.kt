/*
 * History entries, countdowns and refusals in words: the same ones as
 * QuitLock's app (its EventWords.kt and strings.xml), so that a member and a
 * leader read the same history. A kind this version does not know shows its code.
 */
package org.quitlock.circle.server.words

import org.quitlock.circle.protocol.flag
import org.quitlock.circle.protocol.number
import org.quitlock.circle.protocol.obj
import org.quitlock.circle.protocol.text
import org.quitlock.circle.protocol.texts
import org.quitlock.core.AppRules
import org.quitlock.core.Json
import org.quitlock.core.PendingKind
import org.quitlock.core.ResultCode
import org.quitlock.core.Rule

object EventWords {
    private val NOTHING = Json.Obj(emptyMap())

    fun describe(entry: Json.Obj): String {
        val data = entry.obj("data") ?: NOTHING
        fun str(key: String) = data.text(key).orEmpty()
        return when (val kind = entry.text("kind").orEmpty()) {
            "arm" -> "Armed"
            "disarm" -> when (str("how")) {
                "exit" -> "Exit finished: protection removed"
                "dev_disarm" -> "Disarmed instantly, setup kept (dev build)"
                else -> "Removed instantly (dev build)"
            }
            "tester_mode" -> if (str("step") == "on") "Tester mode turned on (dev build)" else "Tester mode turned off (dev build)"
            "teardown" -> "All QuitLock settings undone"
            "teardown_failed" -> "Removal did not finish; trying again"
            "removal_abandoned" -> "Unfinished removal dropped: a key was enrolled again"
            "upkeep_error" -> "A background check could not finish"
            "dns_migration" -> "Moved to the new default DNS filter, ${str("to")}, with ${str("fallback")} as the fallback"
            "dns_fallback" -> when {
                str("step") == "on" -> "Switched to the fallback DNS filter, ${str("host")}: the DNS filter did not answer"
                str("why") == "fallback_no_help" ->
                    "Back on the DNS filter, ${str("host")}: the fallback did not answer either, so the network itself may be down"
                else -> "Back on the DNS filter, ${str("host")}: it answers again"
            }
            "state" -> if (str("step") == "restored") "Stored settings were damaged; the backup copy was used" else "Stored settings were damaged; QuitLock is in strict mode"
            "session_open" -> if (data.flag("adb") == true) "Session opened, with USB debugging on" else "Session opened"
            "session_close" -> "Session closed: ${closeReason(str("reason"))}"
            "debug_window_open" -> "USB debugging allowed"
            "debug_window_close" -> "USB debugging turned off: ${closeReason(str("reason"))}"
            "tamper" -> {
                val app = data.text("package")?.let { " ($it)" }.orEmpty()
                "USB debugging ended because ${data.texts("what").joinToString("; ") { TAMPER[it] ?: it }}$app"
            }
            "bundle" -> bundle(data)
            "pending_start" -> "Countdown started (${duration(data.number("delay_ms") ?: 0)}): ${pendingKind(str("kind"))}"
            "pending_cancel" -> "Cancelled: ${pendingKind(str("kind"))}"
            "pending_done" -> "Delay passed: ${pendingKind(str("kind"))}"
            "config" -> "New config in force"
            "keys" -> when (str("reason")) {
                "enrolment" -> "Keys enrolled"
                "re_pair" -> "New key paired; old keys replaced"
                "partner_remove" -> "Partner removed: solo mode"
                else -> "Enrolled keys changed"
            }
            "re_pair" -> if (str("step") == "cancelled") "Stopped waiting for a new key" else "Ready to pair a new key"
            "rule" -> "Partners' rule set (to loosen / at once / to tighten): ${Rule.parse(data["rule"])?.let(::ruleNumbers) ?: "?"}"
            "waiting" -> when (str("step")) {
                "started" -> "A change is waiting for approval"
                "approved" -> "Approved by ${role(str("role"))}"
                "completed" -> "Every approval given"
                "cancelled" -> "Waiting change cancelled"
                "expired" -> "Waiting change expired"
                else -> "Waiting change dropped: ${if (str("code") == "re_pair") "a new key was paired" else why(str("code"))}"
            }
            "phone_secret" -> {
                val step = when (str("step")) {
                    "set", "changed", "removed" -> str("step")
                    else -> "cleared"
                }
                "Phone PIN or password $step for ${role(str("role"))}"
            }
            "phone_secret_wrong" -> "Wrong PIN or password for ${role(str("role"))}"
            "partner_ready" -> when (str("step")) {
                "ready" -> "Ready for a partner key"
                "expired" -> "Stopped waiting for a partner key (time up)"
                else -> "Stopped waiting for a partner key"
            }
            "self_check" -> data.texts("problems").let { if (it.isEmpty()) "Self-check: all clear again" else "Self-check: ${it.joinToString("; ")}" }
            "app" -> when (str("step")) {
                "released" -> "Released ${str("package")}"
                "resuspended" -> "Suspended ${str("package")} again"
                else -> "Suspended ${str("package")}"
            }
            "group" -> {
                val item = when (str("item")) {
                    "add_leader" -> "a leader as a partner"
                    "suggestion" -> "a suggested change"
                    "log_request" -> "a request for the app log"
                    else -> str("item")
                }
                when (str("step")) {
                    "asked" -> "Asked to join a group"
                    "joined" -> "Joined a group"
                    "left" -> "Left the group"
                    "lost" -> "The link with the group was damaged and is gone"
                    "accepted" -> "Accepted from the group: $item"
                    "declined" -> "Declined from the group: $item"
                    else -> "The group declined or removed this phone"
                }
            }
            "update" -> when (str("step")) {
                "installed" -> "Updated to version ${str("version")}"
                "outside" -> "Replaced by version ${str("version")} outside QuitLock's own update"
                "failed" -> "An update did not install"
                else -> "Installing version ${str("version")}"
            }
            else -> kind
        }
    }

    private fun bundle(data: Json.Obj): String {
        val type = typeName(data.text("type").orEmpty())
        return when {
            data.text("code") != "ok" -> "$type refused: ${why(data.text("code").orEmpty())}"
            data.text("effect") == "delayed" -> "$type: accepted, waiting out the delay"
            data.text("effect") == "waiting" -> "$type: waiting for approval"
            data.flag("at_once") == true -> "$type: applied at once, approved by enough partners"
            else -> "$type: accepted and applied"
        }
    }

    /** What kind of change a bundle holds, from its type on the wire. */
    fun typeName(type: String): String = when (type) {
        "config" -> "Config change"
        "enrol" -> "Enrolment"
        "update" -> "App update"
        "key_add" -> "New key"
        "key_remove" -> "Key removal"
        "partner_remove" -> "Partner removal"
        "phone_secret" -> "Phone PIN or password"
        "exit" -> "Exit"
        "rule" -> "Partners' rule"
        else -> "Bundle"
    }

    /** What is counting down, from the status's `pending.kind`. */
    fun pendingKind(kind: String): String = when (PendingKind.of(kind)) {
        PendingKind.CONFIG -> "A config change that loosens protection"
        PendingKind.KEY_ADD -> "Adding a key"
        PendingKind.KEY_REMOVE -> "Removing an owner key"
        PendingKind.PARTNER_REMOVE -> "Removing a partner key"
        PendingKind.RULE -> "A weaker partners' rule"
        PendingKind.EXIT -> "Removing QuitLock"
        PendingKind.KEY_REPLACEMENT -> "Allowing a new key to be paired"
        PendingKind.UPDATE -> "Updating QuitLock"
        null -> kind
    }

    /** Why the phone refused something, from its result code. */
    fun why(code: String): String = when (ResultCode.entries.firstOrNull { it.wire == code }) {
        ResultCode.OK -> "accepted"
        ResultCode.MALFORMED -> "this is not a valid QuitLock bundle"
        ResultCode.UNSUPPORTED_VERSION, ResultCode.UNSUPPORTED_TYPE -> "it was made for a different version of QuitLock"
        ResultCode.MISSING_SIGNATURE, ResultCode.UNKNOWN_KEY, ResultCode.BAD_SIGNATURE ->
            "a signature is missing, wrong, or from a key this phone does not know"
        ResultCode.WRONG_DEVICE -> "it was made for a different phone"
        ResultCode.EXPIRED -> "it has expired. Create it again"
        ResultCode.STALE_SEQUENCE, ResultCode.SEQUENCE_IN_FUTURE ->
            "it is older than the last change this phone accepted, or its date is in the future"
        ResultCode.WRONG_STATE, ResultCode.NOT_PERMITTED -> "it cannot be used in the current state of the phone"
        ResultCode.INSUFFICIENT_SIGNATURES -> "it needs another signature"
        ResultCode.CONFIG_CHANGED -> "it was made for a different config from the one this phone has now"
        ResultCode.INVALID_CONFIG -> "the config in it is not valid"
        ResultCode.PENDING_ACTION_EXISTS -> "another change is already counting down"
        ResultCode.APK_MISMATCH -> "the app file does not match the signed update"
        ResultCode.APK_REJECTED -> "this phone will not install that app file"
        ResultCode.APPROVAL_PENDING -> "another change is already waiting for approval on this phone"
        null -> code
    }

    /** Why QuitLock keeps an app suspended, from its reason code. */
    fun suspendedBecause(reason: String): String = when (AppRules.Reason.entries.firstOrNull { it.wire == reason }) {
        AppRules.Reason.BLOCKLIST -> "on the blocklist"
        AppRules.Reason.STANDARD_BLOCKLIST -> "on QuitLock's standard blocklist, of apps that get around the DNS filter"
        AppRules.Reason.BROWSER -> "a browser QuitLock cannot configure"
        AppRules.Reason.UNTRUSTED_SOURCE -> "not installed from a trusted app store"
        AppRules.Reason.NEEDS_APPROVAL -> "new apps need approval"
        null -> reason
    }

    fun rule(rule: Rule): List<String> = listOf(
        "A change that loosens protection needs the owner and ${partners(rule.delayed)}, then waits out the delay.",
        if (rule.atOnce == 0) "Nothing that loosens protection applies at once." else "With the owner and ${partners(rule.atOnce)}, it applies at once.",
        if (rule.tighten == 0) "Partners cannot add protection without the owner." else "${partners(rule.tighten).replaceFirstChar(Char::uppercase)} can add protection without the owner.",
    )

    private fun partners(n: Int) = count(n, "partner")
    private fun ruleNumbers(rule: Rule) = listOf(rule.delayed, rule.atOnce, rule.tighten).joinToString(" / ") { if (it == 0) "–" else "$it" }
    private fun role(role: String) = if (role == "partner") "the partner" else "the owner"

    private fun closeReason(reason: String) = when (reason) {
        "time_limit" -> "time limit"
        "computer_finished" -> "the computer finished"
        "connection_lost" -> "the connection ended"
        "tamper" -> "something was changed over USB"
        "app_stopped" -> "QuitLock was stopped meanwhile"
        "error" -> "it could not start properly"
        else -> "turned off on the phone"
    }

    private val TAMPER = mapOf(
        "proxy" to "a global proxy was set",
        "private_dns" to "Private DNS was changed",
        "restrictions" to "a restriction was lifted",
        "auto_time" to "automatic time was turned off",
        "uninstall_block" to "QuitLock could be uninstalled",
        "wireless_debugging" to "wireless debugging was turned on",
        "background_restricted" to "QuitLock was restricted in the background",
        "battery_optimized" to "QuitLock was put back under battery optimization",
        "job_cancelled" to "QuitLock's periodic check was cancelled",
        "app_unsuspended" to "a suspended app was released",
        "adb_install" to "an app was installed over USB",
    )
}
