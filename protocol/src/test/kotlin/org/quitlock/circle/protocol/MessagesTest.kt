package org.quitlock.circle.protocol

import org.quitlock.core.Bytes
import org.quitlock.core.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class MessagesTest {
    private val key = checkNotNull(LinkKey.fromSeed(ByteArray(32) { it.toByte() }))
    private val device = Bytes(ByteArray(16) { 7 })
    private val overview = Overview(
        "1.0.0", "release", Device("samsung", "SM-S938W", "Android 17 (API 37)", listOf("battery" to "80 %")),
        status = jsonOf("state" to json("armed")), config = null, lastError = "the server could not be reached",
    )

    private fun request(ask: Ask) = PhoneRequest("quitting.group.com", device, 1_800_000_000_000, ask)

    @Test
    fun everyRequestReadsBackAsItWas() {
        val asks = listOf(
            Ask.Join("Sam", overview.device),
            Ask.Sync(overview, listOf("""{"i":0}"""), Bytes(byteArrayOf(1, 2, 3)), listOf(Answer("a1", Answer.Step.ACCEPTED, "delayed")), 5),
            Ask.Sync(overview, now = 5),
            Ask.SendLog(listOf("one", "two \"quoted\" \\ line")),
            Ask.SignInCode,
            Ask.Leave,
        )
        for (ask in asks) assertEquals(request(ask), PhoneRequest.parse(request(ask).encode()), ask.op)
    }

    @Test
    fun everyReplyReadsBackAsItWas() {
        val leader = Leader("p1", "Dana", "Youth pastor", GroupRole.LEADER, Bytes(ByteArray(32) { 9 }))
        val replies = Refusal.entries.map { ServerReply.Refused(it) } + listOf(
            ServerReply.Asked("Tuesday group"),
            ServerReply.Synced("Tuesday group", "Sam", listOf(leader), listOf(Item("i1", Item.Kind.LOG_REQUEST, "p1", note = "please")), null, 12),
            ServerReply.Synced("Tuesday group", "Sam", emptyList(), emptyList(), Bytes(byteArrayOf(4)), 0),
            ServerReply.SignInCode("Sam", "ABCD-1234", 99),
            ServerReply.Done,
        )
        for (reply in replies) assertEquals(reply, ServerReply.parse(reply.encode()))
    }

    @Test
    fun aSignedMessageVerifiesAndAnyChangedByteDoesNot() {
        val bytes = key.sign(request(Ask.Leave).encode()).encode()
        assertTrue(assertNotNull(SignedMessage.decode(bytes)).verifies())
        for (at in bytes.indices) {
            val changed = bytes.copyOf().also { it[at] = (it[at].toInt() xor 1).toByte() }
            assertFalse(SignedMessage.decode(changed)?.verifies() ?: false, "byte $at changed and it still verified")
        }
    }

    @Test
    fun aLinkSignatureIsNeverABundleSignature() {
        val payload = request(Ask.Leave).encode()
        val message = key.sign(payload).encode()
        val signature = message.copyOfRange(4 + 32, 4 + 32 + 64)
        assertFalse(org.quitlock.core.Signatures.verify(payload, key.publicKey, signature))
    }

    @Test
    fun garbageIsRefusedNotThrown() {
        val valid = key.sign(request(Ask.Leave).encode()).encode()
        for (length in 0..valid.size - 1) SignedMessage.decode(valid.copyOf(length))
        assertNull(SignedMessage.decode(ByteArray(SignedMessage.MAX_BYTES + 1)))
        assertNull(PhoneRequest.parse("{}".toByteArray()))
        assertNull(PhoneRequest.parse("""{"v":2}""".toByteArray()))
        assertNull(ServerReply.parse(ByteArray(0)))
        assertNull(ServerReply.parse("""{"reply":"new_kind","v":1}""".toByteArray()))
    }

    @Test
    fun plainDropsWhatCanonicalJsonCannotHold() {
        val clean = plain("a\tb\nc\u001b[31m", 100)
        assertEquals("abc[31m", clean)
        assertNotNull(org.quitlock.core.CanonicalJson.encode(Json.Str(clean)))
    }
}
