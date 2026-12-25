/*
 * What leaders and members do on the web. The server only prepares a change
 * and passes it on: each one is signed in the leader's browser, checked here
 * before it is kept, and judged again by the phone.
 */
package org.quitlock.circle.server

import dev.t342.tracemark.logger
import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.protocol.Item
import org.quitlock.circle.protocol.Payloads
import org.quitlock.circle.protocol.texts
import org.quitlock.circle.protocol.obj
import org.quitlock.circle.server.store.Account
import org.quitlock.circle.server.store.Mailbox
import org.quitlock.circle.server.store.Phone
import org.quitlock.circle.server.store.PlainProblem
import org.quitlock.core.Body
import org.quitlock.core.Bytes
import org.quitlock.core.Config
import org.quitlock.core.Envelope
import org.quitlock.core.Json
import org.quitlock.core.Payload
import org.quitlock.core.Role
import org.quitlock.core.SignatureEntry
import org.quitlock.core.Signatures
import org.quitlock.core.keyId
import org.quitlock.core.sha256

private val trace = logger("LeaderDesk")

class LeaderDesk(private val group: Group) {

    /** What a leader signs to become a partner on [phone]. */
    fun partnerPayload(phone: Phone, leader: Account): ByteArray = Payloads.addPartner(phone.deviceId, keyOf(leader), group.now())

    /** Lets a phone in, and leaves the leader's `key_add` for its member to approve. */
    fun accept(leader: Account, phoneId: String, payload: ByteArray, signature: ByteArray) = group.db.tx {
        val phone = group.phones.find(phoneId)?.takeIf { it.joined == null } ?: throw PlainProblem("That request is no longer there.")
        val bundle = partnerBundle(leader, phone, payload, signature)
        val before = group.phones.member(phone.deviceId)
        if (!group.accounts.isFree(phone.alias, before?.accountId, phone.id)) {
            throw PlainProblem("Someone in this group already goes by that name. Decline this request and ask for another alias.")
        }
        // The request holds its alias against others. It must not hold it against its own account.
        run("UPDATE phone SET alias = '' WHERE id = ?", phone.id)
        val account = if (before != null) {
            // The same phone, back with a new link: its member keeps their account and password.
            run("DELETE FROM phone WHERE id = ?", before.id)
            checkNotNull(before.accountId).also { group.accounts.rename(it, phone.alias) }
        } else {
            group.accounts.create(GroupRole.MEMBER, phone.alias, password = null).id
        }
        run("UPDATE phone SET alias = ? WHERE id = ?", phone.alias, phone.id)
        group.phones.join(phone.id, account)
        group.mailbox.send(phone.id, Item.Kind.ADD_LEADER, leader.id, bundle, "", group.now() + Payloads.LIFETIME_MS)
        trace.info("phone accepted", "phone" to phone.id, "by" to leader.id, "again" to (before != null))
    }

    fun decline(phoneId: String) {
        val phone = group.phones.find(phoneId)?.takeIf { it.joined == null } ?: throw PlainProblem("That request is no longer there.")
        group.phones.remove(phone.id)
    }

    /** Asks the member of a phone already in the group to add [leader] as a partner. */
    fun becomePartner(leader: Account, phone: Phone, payload: ByteArray, signature: ByteArray) {
        if (keyOf(leader) in phone.partnerKeys) throw PlainProblem("You are already a partner on this phone.")
        if (asked(leader, phone)) throw PlainProblem("You have already asked. It is waiting on the phone.")
        group.mailbox.send(phone.id, Item.Kind.ADD_LEADER, leader.id, partnerBundle(leader, phone, payload, signature), "", group.now() + Payloads.LIFETIME_MS)
    }

    /** Whether [leader]'s request to become a partner is waiting on [phone]. */
    fun asked(leader: Account, phone: Phone): Boolean =
        group.mailbox.open(phone.id).any { it.item.kind == Item.Kind.ADD_LEADER && it.item.from == leader.id }

    private fun partnerBundle(leader: Account, phone: Phone, payload: ByteArray, signature: ByteArray): Bytes {
        val body = fresh(payload, phone).body
        val key = keyOf(leader)
        if (body !is Body.KeyAdd || body.role != Role.PARTNER || body.publicKey != key) throw NOT_WHAT_WAS_SHOWN
        return signed(leader, payload, signature)
    }

    /** What a suggestion to change [phone]'s config to [proposed] says, for signing. Checked as the phone will check it. */
    fun suggestionPayload(phone: Phone, proposed: Config): ByteArray {
        val current = phone.overview?.config ?: throw PlainProblem("This phone has not reported its settings yet.")
        val json = proposed.toJson()
        if (!Config.isValid(json)) throw PlainProblem("The phone would refuse these settings. Check the host names, app names and sites.")
        if (Config.parse(current)?.toJson() == json) throw PlainProblem("Nothing would change.")
        return Payloads.config(phone.deviceId, current, json, group.now())
    }

    /**
     * Leaves a suggestion for a phone. A leader who is a partner there signs
     * it, so it counts as their approval too. Otherwise it is a draft.
     */
    fun suggest(sender: Account, phone: Phone, payload: ByteArray, signature: ByteArray?, note: String) {
        val body = fresh(payload, phone).body as? Body.Config ?: throw NOT_WHAT_WAS_SHOWN
        if (body.replaces == null || body.replaces != phone.overview?.config) {
            throw PlainProblem("The phone's settings have changed since this page was made. Start again from the new ones.")
        }
        if (!Config.isValid(body.config)) throw NOT_WHAT_WAS_SHOWN
        val bundle = if (signature == null) Bytes(Envelope.encode(payload, emptyList())) else {
            if (sender.publicKey !in phone.partnerKeys) throw PlainProblem("You are not a partner on this phone, so your signature would not count.")
            signed(sender, payload, signature)
        }
        val from = sender.id.takeIf { sender.role.leads }
        group.mailbox.send(phone.id, Item.Kind.SUGGESTION, from, bundle, noteFrom(note), group.now() + Payloads.LIFETIME_MS)
    }

    fun askForLog(leader: Account, phone: Phone, note: String) {
        if (group.mailbox.open(phone.id).any { it.item.kind == Item.Kind.LOG_REQUEST }) throw PlainProblem("The phone has already been asked for its log.")
        group.mailbox.send(phone.id, Item.Kind.LOG_REQUEST, leader.id, null, noteFrom(note), group.now() + Payloads.LIFETIME_MS)
    }

    /** Adds [leader]'s signature to the change waiting on [phone]. [shown] is the hash of the payload the page showed. */
    fun approve(leader: Account, phone: Phone, shown: Bytes, signature: ByteArray) {
        val payload = waitingPayload(phone)?.takeIf { sha256(it) == shown }
            ?: throw PlainProblem("The change on the phone is not the one this page showed any more. Look at it again.")
        problemWithApproving(leader, phone)?.let { throw PlainProblem(it) }
        signed(leader, payload, signature)
        group.mailbox.approve(phone.id, payload, keyOf(leader), signature)
        trace.info("change approved", "phone" to phone.id, "by" to leader.id)
    }

    /** Why [leader] cannot approve what waits on [phone], in words, or null if they can. */
    fun problemWithApproving(leader: Account, phone: Phone): String? {
        val payload = waitingPayload(phone) ?: return "Nothing is waiting on this phone."
        val parsed = (Payload.parse(payload) as? Payload.Companion.Parsed.Ok)?.payload ?: return "This change cannot be read here. Approve it in the QuitLock desktop app."
        val key = leader.publicKey
        return when {
            key == null -> "Make your key first, on your account page."
            key !in phone.partnerKeys -> "You are not a partner on this phone."
            parsed.deviceId != phone.deviceId -> "This change is for another phone."
            parsed.expires <= group.now() -> "It has expired."
            // An update and a phone secret never need a partner, and nothing else is known here.
            parsed.body is Body.Update || parsed.body is Body.PhoneSecret || parsed.body is Body.Enrol -> "It does not need a partner."
            hasApproved(leader, phone) -> "You have approved it."
            "partner" !in phone.overview?.status?.obj("waiting")?.texts("needs").orEmpty() -> "It needs no more partners."
            else -> null
        }
    }

    fun hasApproved(leader: Account, phone: Phone): Boolean {
        val key = leader.publicKey ?: return false
        val envelope = phone.waiting?.let { Envelope.decode(it.toByteArray()) } ?: return false
        val id = keyId(key)
        return envelope.signatures.any { it.keyId == id } || id in group.mailbox.approvals(phone.id, envelope.payload)
    }

    fun waitingPayload(phone: Phone): ByteArray? = phone.waiting?.let { Envelope.decode(it.toByteArray()) }?.payload

    /** [payload] as made by this server a short while ago, for [phone]. It comes back from a browser, so all of it is checked. */
    private fun fresh(payload: ByteArray, phone: Phone): Payload {
        val parsed = (Payload.parse(payload) as? Payload.Companion.Parsed.Ok)?.payload ?: throw NOT_WHAT_WAS_SHOWN
        if (parsed.deviceId != phone.deviceId) throw NOT_WHAT_WAS_SHOWN
        val age = group.now() - parsed.seq
        if (age !in 0..PAGE_MS || parsed.expires != parsed.seq + Payloads.LIFETIME_MS) {
            throw PlainProblem("This page was open for too long. Reload it and try again.")
        }
        return parsed
    }

    private fun signed(leader: Account, payload: ByteArray, signature: ByteArray): Bytes {
        val key = keyOf(leader)
        if (!Signatures.verify(payload, key, signature)) {
            Meters.badSignatures.inc()
            trace.warn("signature from a browser does not verify", "account" to leader.id)
            throw PlainProblem("This browser's key is not the one the group knows for you. Restore your key from its recovery phrase.")
        }
        Meters.approvals.inc()
        return Bytes(Envelope.encode(payload, listOf(SignatureEntry(keyId(key), signature))))
    }

    private fun keyOf(leader: Account): Bytes = leader.publicKey ?: throw PlainProblem("Make your key first, on your account page.")

    private fun noteFrom(text: String): String = text.replace(Regex("\\s+"), " ").trim().filter { it >= ' ' }.take(Mailbox.MAX_NOTE)

    private companion object {
        /** How long a page with something to sign can stay open. */
        const val PAGE_MS = 60L * 60 * 1000
        val NOT_WHAT_WAS_SHOWN get() = PlainProblem("That is not what this page offered. Reload it and try again.")
    }
}
