/*
 * What the server does with a phone's message (docs/protocol.md). A message
 * counts for nothing until its signature verifies, and then only for the phone
 * that joined with that key.
 */
package org.quitlock.circle.server

import dev.t342.tracemark.logger
import org.quitlock.circle.protocol.Ask
import org.quitlock.circle.protocol.Names
import org.quitlock.circle.protocol.PhoneRequest
import org.quitlock.circle.protocol.Refusal
import org.quitlock.circle.protocol.ServerReply
import org.quitlock.circle.protocol.SignedMessage
import org.quitlock.core.Bytes
import kotlin.math.abs

private val trace = logger("PhoneDesk")

class PhoneDesk(private val group: Group) {
    private val joins = Rate(most = 10, perMs = 60 * 60 * 1000, group.now)
    private val messages = Rate(most = 120, perMs = 60 * 1000, group.now)

    /** The answer to [bytes] from [caller]'s address, or null when they are no message at all. */
    fun answer(bytes: ByteArray, caller: String): ServerReply? {
        val message = SignedMessage.decode(bytes) ?: return null
        if (!message.verifies()) {
            Meters.badSignatures.inc()
            trace.warn("message refused: its signature does not verify")
            return null
        }
        val request = PhoneRequest.parse(message.payload) ?: return null
        // Anyone can ask to join, so what is kept of a request is small.
        if (request.ask is Ask.Join && bytes.size > MAX_JOIN) return null
        val reply = when {
            request.server != group.settings.address.name -> ServerReply.Refused(Refusal.WRONG_SERVER)
            request.ask is Ask.Join -> join(request, request.ask as Ask.Join, message.publicKey, caller)
            else -> known(request, message.publicKey)
        }
        if (reply is ServerReply.Refused) {
            Meters.phoneRefused.inc()
            trace.info("phone refused", "op" to request.ask.op, "why" to reply.why.wire)
        }
        return reply
    }

    private fun join(request: PhoneRequest, ask: Ask.Join, linkKey: Bytes, caller: String): ServerReply {
        fun refuse(why: Refusal) = ServerReply.Refused(why)
        if (!group.about.open) return refuse(Refusal.CLOSED)
        if (!joins.allows(caller)) return refuse(Refusal.TOO_MANY)
        if (abs(request.seq - group.now()) > DAY) return refuse(Refusal.STALE)
        val alias = Names.nickname(ask.alias) ?: return refuse(Refusal.ALIAS_INVALID)
        return group.db.tx {
            if (group.phones.withLinkKey(linkKey) != null) return@tx refuse(Refusal.STALE)
            // A phone that joined before may ask again under its own name. A
            // leader still has to accept it, comparing the new join code.
            val before = group.phones.member(request.deviceId)
            val asking = group.phones.asking()
            when {
                asking.count { it.deviceId != request.deviceId } >= MOST_ASKING -> refuse(Refusal.TOO_MANY)
                !group.accounts.isFree(alias, before?.accountId, asking.firstOrNull { it.deviceId == request.deviceId }?.id) -> refuse(Refusal.ALIAS_TAKEN)
                else -> {
                    group.phones.ask(request.deviceId, linkKey, request.seq, ask, alias)
                    ServerReply.Asked(group.about.name)
                }
            }
        }
    }

    private fun known(request: PhoneRequest, linkKey: Bytes): ServerReply {
        val first = group.phones.withLinkKey(linkKey)?.takeIf { it.deviceId == request.deviceId }
            ?: return ServerReply.Refused(Refusal.UNKNOWN_PHONE)
        if (!messages.allows(first.id)) return ServerReply.Refused(Refusal.TOO_MANY)
        if (request.ask == Ask.Leave) {
            // Checked for replay too, though a phone that left is unknown anyway.
            if (request.seq <= first.lastSeq) return ServerReply.Refused(Refusal.STALE)
            group.phones.remove(first.id)
            return ServerReply.Done
        }
        return group.db.tx {
            // Read again inside the transaction, so that no other request comes between.
            val phone = group.phones.withLinkKey(linkKey) ?: return@tx ServerReply.Refused(Refusal.UNKNOWN_PHONE)
            if (request.seq <= phone.lastSeq) return@tx ServerReply.Refused(Refusal.STALE)
            group.phones.heard(phone.id, request.seq)
            if (phone.joined == null) return@tx ServerReply.Asked(group.about.name)
            when (val ask = request.ask) {
                is Ask.Sync -> sync(phone.id, ask)
                is Ask.SendLog -> {
                    group.phones.addLog(phone.id, ask.lines)
                    ServerReply.Done
                }
                Ask.SignInCode -> {
                    val (code, expires) = group.phones.newCode(phone.id)
                    ServerReply.SignInCode(phone.alias, code, expires)
                }
                is Ask.Join, Ask.Leave -> error("handled above")
            }
        }
    }

    private fun sync(id: String, ask: Ask.Sync): ServerReply = Meters.syncTime.time {
        Meters.syncs.inc()
        val historyFrom = group.phones.report(id, ask)
        group.mailbox.answer(id, ask.answers)
        val phone = checkNotNull(group.phones.find(id))
        val items = group.mailbox.open(id).map { it.item }
        val signatures = group.mailbox.signaturesFor(phone)
        trace.info(
            "phone synced", "phone" to id, "history" to ask.history.size, "answers" to ask.answers.size,
            "waiting" to (ask.waiting != null), "items" to items.size, "signatures" to (signatures != null),
        )
        ServerReply.Synced(group.about.name, phone.alias, group.accounts.leaders().map { it.asLeader() }, items, signatures, historyFrom)
    }

    private companion object {
        const val DAY = 24L * 60 * 60 * 1000
        const val MAX_JOIN = 16 * 1024

        /** Phones asking to join at one time. */
        const val MOST_ASKING = 50
    }
}
