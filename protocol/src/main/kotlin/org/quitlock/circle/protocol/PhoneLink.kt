/*
 * The phone's side of a group server: joining, reporting, and holding what the
 * group sends until the member decides. The Android app and the simulated phone
 * both use it.
 *
 * The rule it keeps: nothing a server sends reaches QuitLock's acceptance path
 * until the member accepts it on the phone. The one exception adds leaders'
 * signatures to the very change already waiting there, which is checked byte for
 * byte first (docs/protocol.md, "On the phone").
 */
package org.quitlock.circle.protocol

import dev.t342.tracemark.logger
import org.quitlock.core.Approval
import org.quitlock.core.Body
import org.quitlock.core.BundleResult
import org.quitlock.core.Bytes
import org.quitlock.core.Envelope
import org.quitlock.core.Payload
import org.quitlock.core.ResultCode
import org.quitlock.core.Role
import org.quitlock.core.SecretCheck
import org.quitlock.core.Signatures
import org.quitlock.core.keyId
import java.io.IOException

/** Codes, counts and IDs only: never a name, a key, a join code or what is reported. */
private val trace = logger("circle.PhoneLink")

/** What the link needs from QuitLock on this phone. */
interface PhoneSide {
    /** Null until the phone is set up, and then it cannot join. */
    val deviceId: Bytes?
    fun overview(): Overview

    /** A page of history lines from entry [from], exactly as stored. */
    fun history(from: Long): List<String>

    /** The envelope of the change waiting on the phone, or null. */
    fun waiting(): ByteArray?

    /** Offer a bundle to the one acceptance path (`BundleProcessor.process`). */
    fun offer(bundle: ByteArray): BundleResult

    /** Check the owner's phone PIN or password, counting wrong tries. */
    fun checkOwner(secret: String): SecretCheck

    /** Approve the waiting change as the owner. */
    fun approveAsOwner(secret: String): Approval

    /** The app log, a line at a time. */
    fun appLog(): List<String>
}

/** Carries one message to the server and brings back the answer. */
fun interface Transport {
    @Throws(IOException::class)
    fun send(address: ServerAddress, message: ByteArray): ByteArray
}

/** What accepting something from the group did. */
sealed interface Accepted {
    /** QuitLock took it: at once, after the delay, or once others approve ([BundleResult.effect]). */
    data class Done(val result: BundleResult) : Accepted

    /** The PIN or password was not right. Nothing changed. */
    data class NotApproved(val why: SecretCheck) : Accepted

    /** Another change is waiting on the phone. Finish or cancel that one first. */
    data object Busy : Accepted

    /** It is no longer there. */
    data object Gone : Accepted
}

class PhoneLink(
    private val phone: PhoneSide,
    private val transport: Transport,
    private val store: LinkStore,
    private val nowMs: () -> Long,
) {
    val state: LinkState? get() = store.load()

    /** Ask to join the group at [server] as [alias]. Null if the server could not be reached or understood. */
    @Synchronized
    fun join(server: ServerAddress, alias: String): ServerReply? {
        check(store.load() == null) { "leave the current group first" }
        checkNotNull(phone.deviceId) { "the phone is not set up" }
        val key = LinkKey.generate()
        store.save(LinkState(server, alias, Bytes(key.seed())))
        val reply = send(Ask.Join(alias, phone.overview().device))
        // Kept only when the server took the request: a failed try leaves nothing behind.
        if (reply is ServerReply.Asked) store.save(store.load()?.copy(group = reply.group, lastError = null))
        else store.save(null)
        trace.info("asked to join", "reply" to (reply?.wire ?: "none"))
        return reply
    }

    /** Report how the phone is and collect what is new. Null if that failed; [LinkState.lastError] says why. */
    @Synchronized
    fun sync(): ServerReply? {
        var reply: ServerReply? = null
        // Again while there is more history than one message holds.
        for (round in 1..MAX_ROUNDS) {
            val before = store.load() ?: return reply
            val lines = if (before.joined) phone.history(before.historyFrom) else emptyList()
            reply = send(Ask.Sync(phone.overview().copy(lastError = before.lastError), lines, phone.waiting()?.let(::Bytes), before.answers, nowMs()))
            when (reply) {
                is ServerReply.Synced -> take(reply, before.answers)
                is ServerReply.Refused -> refused(reply.why)
                else -> {}
            }
            val after = store.load() ?: return reply
            if (reply !is ServerReply.Synced || phone.history(after.historyFrom).isEmpty()) break
            // The server took none of them: sending them again now would change nothing.
            if (after.historyFrom == before.historyFrom && before.joined) break
        }
        return reply
    }

    private fun take(reply: ServerReply.Synced, sent: List<Answer>) {
        val before = store.load() ?: return
        val known = before.leaders.associateBy { it.leader.id }
        val leaders = reply.leaders.map { leader ->
            val old = known[leader.id]
            KnownLeader(leader, if (old != null && old.leader.nickname != leader.nickname) old.leader.nickname else old?.formerly)
        }
        val answers = before.answers - sent.toSet()
        val answered = (answers + sent).map { it.item }.toSet()
        val failed = mutableListOf<Answer>()
        val inbox = reply.items.filter { it.id !in answered }.filter { item ->
            val problem = problemWith(item, leaders)
            if (problem != null) failed += Answer(item.id, Answer.Step.FAILED, problem)
            problem == null
        }
        store.save(
            before.copy(
                joined = true, group = reply.group, alias = reply.alias, leaders = leaders, inbox = inbox,
                answers = answers + failed, historyFrom = reply.historyFrom, lastSync = nowMs(), lastError = null,
            )
        )
        trace.info("synced", "leaders" to leaders.size, "inbox" to inbox.size, "unusable" to failed.size, "history_from" to reply.historyFrom)
        reply.signatures?.let { addSignatures(it.toByteArray()) }
    }

    /** Leaders' signatures for the change waiting on the phone. Dropped unless it is that very change. */
    private fun addSignatures(bundle: ByteArray) {
        val waiting = phone.waiting()?.let(Envelope::decode)
        val offered = Envelope.decode(bundle)
        if (waiting == null || offered == null || offered.trailingBytes != 0 || !waiting.payload.contentEquals(offered.payload)) {
            trace.warn("signatures ignored: not for the waiting change", "waiting" to (waiting != null))
            return
        }
        val result = phone.offer(bundle)
        trace.info("leaders' signatures added", "count" to offered.signatures.size, "code" to result.code.wire, "effect" to result.effect)
    }

    private fun refused(why: Refusal) {
        trace.warn("sync refused", "why" to why.wire)
        // Declined or removed: the group has nothing of this phone any more, so the link ends too.
        if (why == Refusal.UNKNOWN_PHONE) store.save(null)
        else store.save(store.load()?.copy(lastError = why.wire))
    }

    /**
     * Why [item] cannot be shown, or null if it can. What it changes on the
     * phone is still decided by QuitLock; this keeps out anything that is not
     * what it says, before a person is asked about it.
     */
    private fun problemWith(item: Item, leaders: List<KnownLeader>): String? {
        if (item.kind == Item.Kind.LOG_REQUEST) return null
        val envelope = item.bundle?.let { Envelope.decode(it.toByteArray()) } ?: return ResultCode.MALFORMED.wire
        val payload = (Payload.parse(envelope.payload) as? Payload.Companion.Parsed.Ok)?.payload ?: return ResultCode.MALFORMED.wire
        if (payload.deviceId != phone.deviceId) return ResultCode.WRONG_DEVICE.wire
        if (payload.expires <= nowMs()) return ResultCode.EXPIRED.wire
        val keys = leaders.mapNotNull { it.leader.publicKey }.associateBy(::keyId)
        val signers = envelope.signatures.map { entry ->
            keys[entry.keyId]?.takeIf { Signatures.verify(envelope.payload, it, entry.signature) } ?: return ResultCode.BAD_SIGNATURE.wire
        }
        val body = payload.body
        val fits = when (item.kind) {
            // The key added must be that of the leader it says it is from, and signed by it.
            Item.Kind.ADD_LEADER -> body is Body.KeyAdd && body.role == Role.PARTNER && body.publicKey in signers &&
                body.publicKey == leaders.firstOrNull { it.leader.id == item.from }?.leader?.publicKey
            Item.Kind.SUGGESTION -> body is Body.Config && body.replaces != null
            Item.Kind.LOG_REQUEST -> true
        }
        return if (fits) null else ResultCode.NOT_PERMITTED.wire
    }

    /** Accept [id] as the owner, with their phone PIN or password. Slow on purpose: call it off the main thread. */
    @Synchronized
    fun accept(id: String, secret: String): Accepted {
        val item = store.load()?.inbox?.firstOrNull { it.id == id } ?: return Accepted.Gone
        // Checked first, so a wrong PIN leaves nothing waiting on the phone.
        val check = phone.checkOwner(secret)
        if (check != SecretCheck.Right) return Accepted.NotApproved(check)
        if (item.kind == Item.Kind.LOG_REQUEST) {
            sendLog()
            answer(item, Answer(id, Answer.Step.ACCEPTED))
            return Accepted.Done(BundleResult(ResultCode.OK))
        }
        if (phone.waiting() != null) return Accepted.Busy
        val offered = phone.offer(checkNotNull(item.bundle).toByteArray())
        val result = if (offered.code == ResultCode.OK && offered.waiting && Role.OWNER in offered.needs) {
            (phone.approveAsOwner(secret) as? Approval.Done)?.result ?: offered
        } else offered
        val step = if (result.code == ResultCode.OK) Answer.Step.ACCEPTED else Answer.Step.FAILED
        answer(item, Answer(id, step, if (step == Answer.Step.ACCEPTED) result.effect else result.code.wire))
        trace.info("item accepted", "kind" to item.kind.wire, "code" to result.code.wire, "effect" to result.effect)
        return Accepted.Done(result)
    }

    /** Decline [id]. Needs no PIN: it changes nothing. */
    @Synchronized
    fun decline(id: String) {
        val item = store.load()?.inbox?.firstOrNull { it.id == id } ?: return
        answer(item, Answer(id, Answer.Step.DECLINED))
        trace.info("item declined", "kind" to item.kind.wire)
    }

    private fun answer(item: Item, answer: Answer) {
        val state = store.load() ?: return
        store.save(state.copy(inbox = state.inbox - item, answers = state.answers + answer))
    }

    /** Send the app log. Only ever because the member asked for it or accepted a request. */
    @Synchronized
    fun sendLog(): Boolean {
        // The newest lines, when it is longer than a message.
        val lines = ArrayDeque<String>()
        var size = 0
        for (line in phone.appLog().asReversed()) {
            val clean = plain(line, MAX_LINE)
            size += clean.length + 8
            if (size > MAX_LOG) break
            lines.addFirst(clean)
        }
        return send(Ask.SendLog(lines.toList())) == ServerReply.Done
    }

    /** A one-time code for setting a web password, or null if the server did not give one. */
    @Synchronized
    fun signInCode(): ServerReply.SignInCode? = send(Ask.SignInCode) as? ServerReply.SignInCode

    /**
     * Leave the group, at once: the link is gone whether or not the server can
     * be reached. Protection and partners stay as they are. True if the server
     * confirmed that it deleted the phone's data.
     */
    @Synchronized
    fun leave(): Boolean {
        val told = send(Ask.Leave) == ServerReply.Done
        store.save(null)
        trace.info("left the group", "server_told" to told)
        return told
    }

    /** Send [ask], or null when the server cannot be reached or understood, with the reason kept. */
    private fun send(ask: Ask): ServerReply? {
        val state = store.load() ?: return null
        val deviceId = phone.deviceId ?: return null
        val seq = maxOf(nowMs(), state.seq + 1)
        // Saved before sending: a number is never used twice, even if the app stops here.
        store.save(state.copy(seq = seq))
        val message = state.key.sign(PhoneRequest(state.server.name, deviceId, seq, ask).encode())
        val problem = try {
            ServerReply.parse(transport.send(state.server, message.encode()))?.let { return it }
            "the server's answer could not be read"
        } catch (e: IOException) {
            trace.warn("server not reached", "op" to ask.op, "error" to e.javaClass.simpleName)
            "the server could not be reached"
        }
        store.save(store.load()?.copy(lastError = problem))
        return null
    }

    private companion object {
        const val MAX_ROUNDS = 30
        const val MAX_LINE = 4000
        const val MAX_LOG = 1024 * 1024
    }
}
