/* Everything the server is made of, put together once and passed around. */
package org.quitlock.circle.server

import org.quitlock.circle.server.store.Access
import org.quitlock.circle.server.store.Accounts
import org.quitlock.circle.server.store.Database
import org.quitlock.circle.server.store.GroupSettings
import org.quitlock.circle.server.store.Mailbox
import org.quitlock.circle.server.store.Passwords
import org.quitlock.circle.server.store.Phones
import org.quitlock.circle.server.store.Tokens

class Group(
    val settings: Settings,
    val db: Database,
    val passwords: Passwords = Passwords(),
    val now: () -> Long = System::currentTimeMillis,
) {
    private val tokens = Tokens()
    val accounts = Accounts(db, tokens, now)
    val access = Access(db, tokens, now)
    val about = GroupSettings(db)
    val phones = Phones(db, tokens, now)
    val mailbox = Mailbox(db, tokens, now)
    val phoneDesk = PhoneDesk(this)
    val leaderDesk = LeaderDesk(this)
    val started = now()
}
