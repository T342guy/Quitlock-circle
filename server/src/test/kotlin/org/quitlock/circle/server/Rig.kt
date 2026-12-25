/* A group with leaders and simulated phones, for tests. */
package org.quitlock.circle.server

import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.protocol.Item
import org.quitlock.circle.protocol.ServerAddress
import org.quitlock.circle.protocol.ServerReply
import org.quitlock.circle.protocol.Transport
import org.quitlock.circle.server.store.Account
import org.quitlock.circle.server.store.Database
import org.quitlock.circle.server.store.Passwords
import org.quitlock.circle.server.store.Phone
import org.quitlock.circle.simphone.SimClock
import org.quitlock.circle.simphone.SimKey
import org.quitlock.circle.simphone.SimPhone
import org.quitlock.core.Config
import org.quitlock.core.sha256
import java.io.IOException
import java.nio.file.Path
import kotlin.test.assertIs
import kotlin.test.assertNotNull

const val PIN = "123456"

/** A leader with a browser: their account, and the key it keeps. */
class TestLeader(private val group: Group, name: String, role: GroupRole) {
    val key = SimKey(name)
    val id: String = group.accounts.create(role, name, group.passwords.create(PASSWORD)).id
    val account: Account get() = checkNotNull(group.accounts.find(id))

    init {
        group.accounts.setKey(id, key.publicKey)
    }

    fun accept(phone: Phone) {
        val payload = group.leaderDesk.partnerPayload(phone, account)
        group.leaderDesk.accept(account, phone.id, payload, key.sign(payload))
    }

    fun askToBePartner(phone: Phone) {
        val payload = group.leaderDesk.partnerPayload(phone, account)
        group.leaderDesk.becomePartner(account, phone, payload, key.sign(payload))
    }

    fun suggest(phone: Phone, proposed: Config, signed: Boolean = true) {
        val payload = group.leaderDesk.suggestionPayload(phone, proposed)
        group.leaderDesk.suggest(account, phone, payload, if (signed) key.sign(payload) else null, "")
    }

    fun approve(phone: Phone) {
        val payload = checkNotNull(group.leaderDesk.waitingPayload(phone))
        group.leaderDesk.approve(account, phone, sha256(payload), key.sign(payload))
    }
}

/** The server's clock and every phone's are the same one, so that skipping time skips it for all. */
class Rig(db: Database = Database.inMemory(), address: String = "https://quitting.group.com") {
    val clock = SimClock(start = 1_800_000_000_000)
    val address = checkNotNull(ServerAddress.parse(address))
    val group = Group(Settings(this.address, Path.of("unused")), db, Passwords(memoryKib = 64, passes = 1), clock::wallMs)
    var down = false
    val transport = Transport { _, message ->
        if (down) throw IOException("down")
        checkNotNull(group.phoneDesk.answer(message, "10.0.0.1")) { "the server could not read the message" }.encode()
    }

    fun leader(name: String, role: GroupRole = GroupRole.LEADER) = TestLeader(group, name, role)
    fun phone(name: String) = SimPhone(name, transport, clock).apply { setUp() }

    /** The server's view of [phone]. */
    fun seen(phone: SimPhone): Phone = assertNotNull(group.phones.withLinkKey(linkKey(phone)))

    private fun linkKey(phone: SimPhone) =
        checkNotNull(org.quitlock.circle.protocol.LinkKey.fromSeed(checkNotNull(phone.link.state).seed.toByteArray())).publicKey

    fun sync(phone: SimPhone): ServerReply? {
        clock.skip(1)
        return phone.link.sync()
    }

    /** Joins [phone] with [leader] as its first partner. */
    fun join(phone: SimPhone, leader: TestLeader) {
        assertIs<ServerReply.Asked>(phone.link.join(address, phone.name))
        clock.skip(1)
        leader.accept(group.phones.asking().first { it.alias == phone.name })
        assertIs<ServerReply.Synced>(sync(phone))
        acceptAll(phone)
        sync(phone)
    }

    /** The member accepts everything in the inbox, each approved with their PIN. */
    fun acceptAll(phone: SimPhone) = phone.link.state?.inbox.orEmpty().map { item: Item ->
        clock.skip(1)
        phone.link.accept(item.id, PIN)
    }
}
