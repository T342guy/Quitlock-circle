package org.quitlock.circle.server

import dev.t342.tracemark.captureLogs
import org.quitlock.circle.protocol.Ask
import org.quitlock.circle.protocol.Device
import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.protocol.LinkKey
import org.quitlock.circle.protocol.Payloads
import org.quitlock.circle.protocol.PhoneRequest
import org.quitlock.circle.protocol.Refusal
import org.quitlock.circle.protocol.ServerAddress
import org.quitlock.circle.protocol.ServerReply
import org.quitlock.circle.protocol.SignedMessage
import org.quitlock.circle.protocol.Transport
import org.quitlock.circle.protocol.jsonOf
import org.quitlock.circle.server.store.Phones
import org.quitlock.circle.server.store.PlainProblem
import org.quitlock.circle.simphone.SimKey
import org.quitlock.circle.simphone.SimPhone
import org.quitlock.core.Bytes
import org.quitlock.core.DelayTier
import org.quitlock.core.sha256
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull

/** What must fail, and fail safely. */
class HostileTest {
    private val rig = Rig()
    private val dana = rig.leader("Dana", GroupRole.ADMIN)
    private val sam = rig.phone("Sam")
    private val desk get() = rig.group.phoneDesk

    private fun request(ask: Ask, seq: Long = rig.clock.wallMs() + 1, server: String = rig.address.name, device: Bytes = rig.seen(sam).deviceId) =
        PhoneRequest(server, device, seq, ask).encode()

    private fun samsKey() = assertNotNull(LinkKey.fromSeed(assertNotNull(sam.link.state).seed.toByteArray()))

    @Test
    fun aForgedMessageIsNoMessage() {
        rig.join(sam, dana)
        val leave = samsKey().sign(request(Ask.Leave)).encode()
        leave[leave.size - 1] = (leave.last().toInt() xor 1).toByte()
        assertNull(desk.answer(leave, "x"))
        // Someone else's key, naming Sam's phone.
        assertEquals(ServerReply.Refused(Refusal.UNKNOWN_PHONE), desk.answer(LinkKey.generate().sign(request(Ask.Leave)).encode(), "x"))
        assertNotNull(rig.group.accounts.named("Sam"))
    }

    @Test
    fun aMessageCannotBeUsedTwiceOrOnAnotherServer() {
        rig.join(sam, dana)
        val log = samsKey().sign(request(Ask.SendLog(listOf("a")))).encode()
        assertEquals(ServerReply.Done, desk.answer(log, "x"))
        assertEquals(ServerReply.Refused(Refusal.STALE), desk.answer(log, "x"))
        assertEquals(1, rig.group.phones.logs(rig.seen(sam).id).size)
        val elsewhere = samsKey().sign(request(Ask.Leave, seq = rig.clock.wallMs() + 5, server = "other.group.com")).encode()
        assertEquals(ServerReply.Refused(Refusal.WRONG_SERVER), desk.answer(elsewhere, "x"))
    }

    @Test
    fun garbageIsNoMessage() {
        assertNull(desk.answer(ByteArray(0), "x"))
        assertNull(desk.answer(ByteArray(5000) { it.toByte() }, "x"))
        assertNull(desk.answer(ByteArray(SignedMessage.MAX_BYTES + 1), "x"))
        assertNull(desk.answer(LinkKey.generate().sign("not json".toByteArray()).encode(), "x"))
    }

    @Test
    fun aSignatureByAnotherKeyIsNotALeadersApproval() {
        sam.link.join(rig.address, "Sam")
        val phone = rig.group.phones.asking().single()
        val payload = rig.group.leaderDesk.partnerPayload(phone, dana.account)
        assertFailsWith<PlainProblem> { rig.group.leaderDesk.accept(dana.account, phone.id, payload, SimKey("not Dana").sign(payload)) }
        assertNull(rig.group.phones.find(phone.id)?.joined)
        assertNull(rig.group.accounts.named("Sam"), "nothing is kept of a try that failed")
    }

    @Test
    fun onlyWhatThePageOfferedCanBeSigned() {
        rig.join(sam, dana)
        val pat = rig.phone("Pat")
        pat.link.join(rig.address, "Pat")
        val phone = rig.group.phones.asking().single()
        val now = rig.clock.wallMs()
        val others = listOf(
            Payloads.payload("exit", phone.deviceId, now, jsonOf()),
            Payloads.addPartner(rig.seen(sam).deviceId, dana.key.publicKey, now),
            Payloads.addPartner(phone.deviceId, SimKey("another").publicKey, now),
            Payloads.addPartner(phone.deviceId, dana.key.publicKey, now - 2 * 60 * 60 * 1000),
            Payloads.addPartner(phone.deviceId, dana.key.publicKey, now + 60_000),
            byteArrayOf(1, 2, 3),
        )
        for (payload in others) {
            assertFailsWith<PlainProblem> { rig.group.leaderDesk.accept(dana.account, phone.id, payload, dana.key.sign(payload)) }
        }
        assertNull(rig.group.phones.find(phone.id)?.joined)
    }

    @Test
    fun aLeaderWhoIsNoPartnerCannotApprove() {
        rig.join(sam, dana)
        sam.arm()
        rig.clock.skip(1)
        sam.requestExit()
        rig.sync(sam)
        val lee = rig.leader("Lee")
        assertFailsWith<PlainProblem> { lee.approve(rig.seen(sam)) }
        // And one who is, but for a change that is no longer the one shown.
        val payload = assertNotNull(rig.group.leaderDesk.waitingPayload(rig.seen(sam)))
        sam.cancelWaiting()
        rig.clock.skip(1)
        sam.propose(sam.config.copy(delayTier = DelayTier.SHORT))
        rig.sync(sam)
        assertFailsWith<PlainProblem> { rig.group.leaderDesk.approve(dana.account, rig.seen(sam), sha256(payload), dana.key.sign(payload)) }
        rig.sync(sam)
        assertNull(sam.countdown)
    }

    @Test
    fun historyThatDoesNotFollowOnIsMarked() {
        rig.join(sam, dana)
        val id = rig.seen(sam).id
        assertNull(rig.seen(sam).chainBroken)
        val from = rig.group.phones.history(id, count = 1).size + sam.history.size.toLong() - 1
        val overview = assertNotNull(rig.seen(sam).overview)
        val invented = """{"data":{},"i":$from,"kind":"disarm","prev":"${"0".repeat(64)}","t":5}"""
        val reply = desk.answer(samsKey().sign(request(Ask.Sync(overview, listOf(invented), now = 0))).encode(), "x")
        assertIs<ServerReply.Synced>(reply)
        assertEquals(from, rig.seen(sam).chainBroken)
    }

    @Test
    fun aPhoneCannotFillTheDisk() {
        rig.join(sam, dana)
        val id = rig.seen(sam).id
        val overview = assertNotNull(rig.seen(sam).overview)
        var i = sam.history.size.toLong()
        repeat(12) { round ->
            val lines = (1..2).map { """{"data":{"x":"${"y".repeat(900_000)}"},"i":${i++},"kind":"app","prev":"${"0".repeat(64)}","t":5}""" }
            assertIs<ServerReply.Synced>(desk.answer(samsKey().sign(request(Ask.Sync(overview, lines, now = 0), seq = rig.clock.wallMs() + 10 + round)).encode(), "x"))
        }
        val kept = rig.group.db.tx { count("SELECT SUM(length(line)) FROM history WHERE phone = ?", id) }
        assert(kept in 1..Phones.MAX_HISTORY) { "$kept characters kept" }
        assertEquals(i - 1, (rig.group.phones.history(id, count = 1).single()["i"] as org.quitlock.core.Json.Num).value, "the newest stay")
    }

    @Test
    fun aHugeRequestToJoinIsNoMessage() {
        val device = Device("x".repeat(20_000), "", "")
        val ask = PhoneRequest(rig.address.name, Bytes(ByteArray(16)), rig.clock.wallMs(), Ask.Join("Big", device)).encode()
        assertNull(desk.answer(LinkKey.generate().sign(ask).encode(), "x"))
        assertEquals(0, rig.group.phones.asking().size)
    }

    @Test
    fun aliasesThatWouldMisleadAreRefused() {
        assertEquals(ServerReply.Refused(Refusal.ALIAS_TAKEN), sam.link.join(rig.address, "dana"))
        assertEquals(ServerReply.Refused(Refusal.ALIAS_INVALID), sam.link.join(rig.address, "Sam\u202E"))
        assertIs<ServerReply.Asked>(sam.link.join(rig.address, "Sam"))
        val pat = rig.phone("Pat")
        assertEquals(ServerReply.Refused(Refusal.ALIAS_TAKEN), pat.link.join(rig.address, "SAM"), "held by a phone still asking")
    }

    @Test
    fun aClosedGroupTakesNoPhones() {
        rig.group.about.open = false
        assertEquals(ServerReply.Refused(Refusal.CLOSED), sam.link.join(rig.address, "Sam"))
    }

    @Test
    fun joiningTooOftenIsSlowedDown() {
        val replies = (1..12).map { SimPhone("Phone $it", rig.transport, rig.clock).apply { setUp() }.link.join(rig.address, "Phone $it") }
        assertEquals(10, replies.count { it is ServerReply.Asked })
        assertEquals(ServerReply.Refused(Refusal.TOO_MANY), replies.last())
    }

    @Test
    fun theGroupNeverLosesItsLastAdmin() {
        assertFailsWith<PlainProblem> { rig.group.accounts.setRole(dana.id, GroupRole.LEADER) }
        assertFailsWith<PlainProblem> { rig.group.accounts.removeLeader(dana.id) }
        val lee = rig.leader("Lee")
        rig.group.accounts.setRole(lee.id, GroupRole.ADMIN)
        rig.group.accounts.setRole(dana.id, GroupRole.LEADER)
        assertEquals(GroupRole.LEADER, dana.account.role)
        assertEquals("Leader", dana.account.title)
    }

    @Test
    fun aNameTakenIsRefusedWhoeverHoldsIt() {
        val lee = rig.leader("Lee")
        assertFailsWith<PlainProblem> { rig.group.accounts.rename(lee.id, " DANA ") }
        assertEquals("Lee", lee.account.nickname)
    }

    @Test
    fun logsNameNobodyAndHoldNoSecret() {
        val seeds = mutableListOf<String>()
        val records = captureLogs {
            rig.join(sam, dana)
            sam.suspended = mapOf("com.example.private" to "blocklist")
            sam.arm()
            rig.clock.skip(1)
            sam.requestExit()
            rig.sync(sam)
            dana.approve(rig.seen(sam))
            rig.sync(sam)
            seeds += assertNotNull(sam.link.state).seed.toHex()
            seeds += assertNotNull(sam.link.signInCode()).code
            seeds += assertNotNull(rig.seen(sam)).linkKey.toHex()
        }
        assertFalse(records.isEmpty())
        // The phone's own core logs run in this process too; they are QuitLock's to keep clean.
        val text = records.filter { it.toString().isNotEmpty() }.joinToString("\n") { "${it.message} ${it.fields}" }
        for (secret in seeds + listOf("Sam", "Dana", "com.example.private", PIN)) assertFalse(secret in text, "a log line holds $secret")
    }
}
