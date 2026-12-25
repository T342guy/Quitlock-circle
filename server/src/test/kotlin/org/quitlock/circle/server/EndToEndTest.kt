package org.quitlock.circle.server

import org.quitlock.circle.protocol.Accepted
import org.quitlock.circle.protocol.Answer
import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.protocol.Item
import org.quitlock.circle.protocol.Refusal
import org.quitlock.circle.protocol.ServerReply
import org.quitlock.circle.server.store.PlainProblem
import org.quitlock.core.DelayTier
import org.quitlock.core.PendingKind
import org.quitlock.core.fingerprint
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** The whole way: a leader on the web, the server, and a phone with QuitLock's real rules. */
class EndToEndTest {
    private val rig = Rig()
    private val dana = rig.leader("Dana", GroupRole.ADMIN)
    private val sam = rig.phone("Sam")

    @Test
    fun joiningMakesTheLeaderAPartner() {
        rig.join(sam, dana)
        assertEquals(listOf(dana.key.publicKey), sam.partnerKeys)
        val seen = rig.seen(sam)
        assertEquals(setOf(dana.key.publicKey), seen.partnerKeys)
        assertEquals("Sam", rig.group.accounts.find(assertNotNull(seen.accountId))?.nickname)
        assertEquals(Answer.Step.ACCEPTED, rig.group.mailbox.recent(seen.id).single().step)
    }

    @Test
    fun theJoinCodeIsTheSameOnBothSides() {
        sam.link.join(rig.address, "Sam")
        assertEquals(sam.link.state?.joinCode, fingerprint(rig.group.phones.asking().single().linkKey))
    }

    @Test
    fun aTighteningSuggestionAppliesOnceAcceptedAndNotBefore() {
        rig.join(sam, dana)
        sam.arm()
        dana.suggest(rig.seen(sam), sam.config.copy(delayTier = DelayTier.VERY_LONG))
        rig.sync(sam)
        assertEquals(DelayTier.LONG, sam.config.delayTier)
        rig.acceptAll(sam)
        assertEquals(DelayTier.VERY_LONG, sam.config.delayTier)
        rig.sync(sam)
        assertEquals("very_long", (rig.seen(sam).overview?.status?.get("delay_tier") as org.quitlock.core.Json.Str).value)
    }

    @Test
    fun aLooseningSuggestionWaitsOutTheDelay() {
        rig.join(sam, dana)
        sam.arm()
        dana.suggest(rig.seen(sam), sam.config.copy(delayTier = DelayTier.SHORT))
        rig.sync(sam)
        assertEquals("delayed", assertIs<Accepted.Done>(rig.acceptAll(sam).single()).result.effect)
        sam.skip(DelayTier.LONG.millis - 1000)
        assertEquals(DelayTier.LONG, sam.config.delayTier)
        sam.skip(1000)
        assertEquals(DelayTier.SHORT, sam.config.delayTier)
    }

    @Test
    fun anUnsignedSuggestionStillNeedsALeadersApproval() {
        rig.join(sam, dana)
        sam.arm()
        val member = assertNotNull(rig.group.accounts.named("Sam"))
        val payload = rig.group.leaderDesk.suggestionPayload(rig.seen(sam), sam.config.copy(delayTier = DelayTier.SHORT))
        rig.group.leaderDesk.suggest(member, rig.seen(sam), payload, null, "for the trip")
        rig.sync(sam)
        assertNull(sam.link.state?.inbox?.single()?.from)
        assertEquals("waiting", assertIs<Accepted.Done>(rig.acceptAll(sam).single()).result.effect)
        assertNull(sam.countdown)
        rig.sync(sam)
        dana.approve(rig.seen(sam))
        rig.sync(sam)
        assertEquals(PendingKind.CONFIG, sam.countdown?.kind)
    }

    @Test
    fun aChangeStartedOnThePhoneIsApprovedFromFarAway() {
        rig.join(sam, dana)
        sam.arm()
        rig.clock.skip(1)
        assertTrue(sam.requestExit().waiting)
        rig.sync(sam)
        assertNull(rig.group.leaderDesk.problemWithApproving(dana.account, rig.seen(sam)))
        dana.approve(rig.seen(sam))
        assertTrue(rig.group.leaderDesk.hasApproved(dana.account, rig.seen(sam)))
        assertNull(sam.countdown, "nothing changes until the phone collects it")
        rig.sync(sam)
        assertEquals(PendingKind.EXIT, sam.countdown?.kind)
        // The member can still change their mind, with nobody's leave.
        assertTrue(sam.cancelCountdown())
    }

    @Test
    fun aSecondLeaderOnAnArmedPhoneWaitsOutTheDelay() {
        rig.join(sam, dana)
        sam.arm()
        val lee = rig.leader("Lee")
        rig.sync(sam)
        lee.askToBePartner(rig.seen(sam))
        rig.sync(sam)
        assertEquals("waiting", assertIs<Accepted.Done>(rig.acceptAll(sam).single()).result.effect)
        rig.sync(sam)
        dana.approve(rig.seen(sam))
        rig.sync(sam)
        assertEquals(PendingKind.KEY_ADD, sam.countdown?.kind)
        assertEquals(1, sam.partnerKeys.size)
        sam.skip(DelayTier.LONG.millis)
        assertEquals(setOf(dana.key.publicKey, lee.key.publicKey), sam.partnerKeys.toSet())
    }

    @Test
    fun beforeArmingASecondLeaderNeedsNoDelay() {
        rig.join(sam, dana)
        val lee = rig.leader("Lee")
        rig.sync(sam)
        lee.askToBePartner(rig.seen(sam))
        rig.sync(sam)
        rig.acceptAll(sam)
        rig.sync(sam)
        dana.approve(rig.seen(sam))
        rig.sync(sam)
        assertEquals(2, sam.partnerKeys.size)
    }

    @Test
    fun aNewNameReachesThePhoneWithTheSameKey() {
        rig.join(sam, dana)
        rig.group.accounts.rename(dana.id, "Danielle")
        rig.group.accounts.setTitle(dana.id, "Youth pastor")
        rig.sync(sam)
        val known = assertNotNull(sam.link.state?.leader(dana.id))
        assertEquals("Danielle · Youth pastor (Admin)", known.leader.fullName)
        assertEquals("Dana", known.formerly)
        assertEquals(dana.key.publicKey, known.leader.publicKey)
    }

    @Test
    fun leavingDeletesEverythingAboutThePhone() {
        rig.join(sam, dana)
        val id = rig.seen(sam).id
        sam.link.sendLog()
        assertEquals(1, rig.group.phones.logs(id).size)
        rig.clock.skip(1)
        assertTrue(sam.link.leave())
        assertNull(rig.group.phones.find(id))
        assertNull(rig.group.accounts.named("Sam"))
        rig.group.db.tx {
            for (table in listOf("history", "item", "approval", "app_log")) assertEquals(0, count("SELECT COUNT(*) FROM $table"), table)
        }
        assertEquals(1, sam.partnerKeys.size, "protection stays as it is")
    }

    @Test
    fun aDeclinedPhoneLearnsItAtItsNextSync() {
        sam.link.join(rig.address, "Sam")
        assertIs<ServerReply.Asked>(rig.sync(sam))
        rig.group.leaderDesk.decline(rig.group.phones.asking().single().id)
        assertEquals(ServerReply.Refused(Refusal.UNKNOWN_PHONE), rig.sync(sam))
        assertNull(sam.link.state)
    }

    @Test
    fun aPhoneThatComesBackKeepsItsAccount() {
        rig.join(sam, dana)
        val account = rig.seen(sam).accountId
        // The link is lost without the server hearing of it.
        rig.down = true
        sam.link.leave()
        rig.down = false
        rig.clock.skip(1)
        assertIs<ServerReply.Asked>(sam.link.join(rig.address, "Sam"))
        dana.accept(rig.group.phones.asking().single())
        assertIs<ServerReply.Synced>(rig.sync(sam))
        assertEquals(account, rig.seen(sam).accountId)
        assertEquals(1, rig.group.phones.members().size)
        assertEquals(sam.history.size, rig.group.phones.history(rig.seen(sam).id, count = 1000).size, "the history is sent again")
    }

    @Test
    fun aLogIsSentOnlyWhenTheMemberAgrees() {
        rig.join(sam, dana)
        rig.group.leaderDesk.askForLog(dana.account, rig.seen(sam), "It stopped syncing")
        rig.sync(sam)
        assertTrue(rig.group.phones.logs(rig.seen(sam).id).isEmpty())
        val item = assertNotNull(sam.link.state).inbox.single()
        assertEquals(Item.Kind.LOG_REQUEST, item.kind)
        assertEquals("It stopped syncing", item.note)
        rig.acceptAll(sam)
        assertEquals(1, rig.group.phones.logs(rig.seen(sam).id).size)
    }

    @Test
    fun aRemovedLeadersSuggestionsAreNotDelivered() {
        rig.join(sam, dana)
        val lee = rig.leader("Lee")
        lee.suggest(rig.seen(sam), sam.config.copy(delayTier = DelayTier.VERY_LONG), signed = false)
        rig.group.accounts.removeLeader(lee.id)
        rig.sync(sam)
        assertTrue(assertNotNull(sam.link.state).inbox.isEmpty())
    }

    @Test
    fun aCodeSetsAPasswordOnce() {
        rig.join(sam, dana)
        rig.clock.skip(1)
        val given = assertNotNull(sam.link.signInCode())
        val account = assertNotNull(rig.seen(sam).accountId)
        assertFalse(rig.group.phones.useCode(account, "AAAA-AAAA"))
        assertTrue(rig.group.phones.useCode(account, given.code.lowercase().replace("-", " ")))
        assertFalse(rig.group.phones.useCode(account, given.code))
    }

    @Test
    fun aSuggestionMadeForOldSettingsIsRefused() {
        rig.join(sam, dana)
        val payload = rig.group.leaderDesk.suggestionPayload(rig.seen(sam), sam.config.copy(delayTier = DelayTier.SHORT))
        rig.clock.skip(1)
        sam.propose(sam.config.copy(delayTier = DelayTier.VERY_LONG))
        rig.sync(sam)
        assertFailsWith<PlainProblem> { rig.group.leaderDesk.suggest(dana.account, rig.seen(sam), payload, dana.key.sign(payload), "") }
    }
}
