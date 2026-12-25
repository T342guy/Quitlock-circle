/*
 * Logging, through Tracemark (docs/debugging.md). Lines say what the server
 * did: codes, counts, durations and IDs. They never hold a nickname, a
 * password, a cookie, an invite or join code, a signature, or anything a phone
 * reported.
 */
package org.quitlock.circle.server

import dev.t342.tracemark.Preset
import dev.t342.tracemark.Tracemark
import dev.t342.tracemark.Metrics
import dev.t342.tracemark.dumpText
import dev.t342.tracemark.otlp.otlp

object Logs {
    /**
     * Fields whose value is never written. Nothing logs these; this is for the
     * line that one day does by mistake. It checks names only.
     */
    private val REDACTED = arrayOf(
        "password", "pin", "secret", "phrase", "token", "cookie", "session", "invite", "code_given", "join_code",
        "signature", "payload", "seed", "nickname", "alias",
    )

    /** What a dump says of the server's state. It must not wait for a lock, so it is kept ready as text. */
    @Volatile
    var state: String = "starting"

    fun install(settings: Settings) {
        // Crash dumps go to the home folder's Documents; in a container only the data folder is kept.
        System.setProperty("user.home", settings.data.toAbsolutePath().toString())
        Tracemark.install(Preset.Bare) {
            appName = "QuitLock Circle"
            appVersion = Version.NAME
            rootPackage("org.quitlock.circle")
            console()
            ringBuffer(2_000)
            dumpOnCrash = true
            dumpThreads = true
            keepDumps = 5
            logDeviceInfo = true
            redact(*REDACTED)
            dumpSection("state") { state }
            settings.logStream?.let { address ->
                otlp {
                    endpoint = address
                    token = settings.logStreamToken
                }
            }
            fromEnvironment()
        }
    }

    /** What **Download server log** gives an admin. */
    fun report(): String = Tracemark.dumpText(reason = "downloaded by an admin")
}

/** What the server counts and times. Names are fixed text, never made from a person or a phone. */
object Meters {
    val syncs = Metrics.counter("circle.syncs", "Syncs answered")
    val syncTime = Metrics.histogram("circle.sync_time", "Time to answer a phone")
    val phoneRefused = Metrics.counter("circle.phone_refused", "Messages from phones refused")
    val badSignatures = Metrics.counter("circle.bad_signatures", "Messages or approvals with a signature that did not verify")
    val signIns = Metrics.counter("circle.sign_ins", "Sign-ins that worked")
    val signInsFailed = Metrics.counter("circle.sign_ins_failed", "Sign-ins with a wrong name or password")
    val approvals = Metrics.counter("circle.approvals", "Changes signed by leaders")
    val failures = Metrics.counter("circle.failures", "Requests that ended in an error")
}
