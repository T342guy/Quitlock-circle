/* Every page and form, and who may open each. */
package org.quitlock.circle.server.web

import io.ktor.server.routing.Route
import org.quitlock.circle.server.web.Who.ADMINS
import org.quitlock.circle.server.web.Who.ANYONE
import org.quitlock.circle.server.web.Who.LEADERS
import org.quitlock.circle.server.web.Who.SIGNED_IN

class Pages(private val site: Site, private val route: Route) {
    private fun page(path: String, who: Who, page: Visit.() -> Answer) = with(site) { route.page(path, who, page) }
    private fun act(path: String, who: Who, back: (Visit) -> String = { "/" }, act: Visit.() -> Answer) = with(site) { route.act(path, who, back, act) }

    fun add() {
        val phone = { visit: Visit -> "/phones/${visit.path("phone")}" }
        val leader = { visit: Visit -> "/leaders/${visit.path("leader")}" }

        page("/", ANYONE) { home() }
        page("/sign-in", ANYONE) { signInPage() }
        act("/sign-in", ANYONE) { signInWithPassword() }
        page("/code", ANYONE) { codePage() }
        act("/code", ANYONE) { useCode() }
        page("/invite/{token}", ANYONE) { invitePage() }
        act("/invite/{token}", ANYONE, { "/sign-in" }) { acceptInvite() }
        act("/sign-out", ANYONE) {
            signOut()
            Answer.Go("/sign-in")
        }

        page("/phones", LEADERS) { phonesPage() }
        // These check that a member asks only about their own phone (Visit.phone).
        page("/phones/{phone}", SIGNED_IN) { phonePage() }
        page("/phones/{phone}/history", SIGNED_IN) { historyPage() }
        page("/phones/{phone}/history.jsonl", SIGNED_IN) { historyFile() }
        page("/phones/{phone}/logs/{log}", SIGNED_IN) { appLog() }
        page("/phones/{phone}/suggest", SIGNED_IN) { suggestPage() }
        act("/phones/{phone}/suggest", SIGNED_IN, phone) { reviewPage() }
        act("/phones/{phone}/suggestions", SIGNED_IN, phone) { sendSuggestion() }
        act("/phones/{phone}/items/{item}/take-back", SIGNED_IN, phone) { takeBack() }
        page("/phones/{phone}/waiting", SIGNED_IN) { waitingPage() }

        act("/phones/{phone}/approve", LEADERS, { "${phone(it)}/waiting" }) { approve() }
        page("/phones/{phone}/partner", LEADERS) { partnerPage() }
        act("/phones/{phone}/partner", LEADERS, { "${phone(it)}/partner" }) { askToBePartner() }
        page("/phones/{phone}/ask-log", LEADERS) { askLogPage() }
        act("/phones/{phone}/ask-log", LEADERS, phone) { askLog() }
        page("/phones/{phone}/remove", LEADERS) { removePhonePage() }
        act("/phones/{phone}/remove", LEADERS, { "${phone(it)}/remove" }) { removePhone() }

        page("/requests", LEADERS) { requestsPage() }
        act("/requests/{phone}/accept", LEADERS, { "/requests" }) { acceptRequest() }
        act("/requests/{phone}/decline", LEADERS, { "/requests" }) { declineRequest() }

        page("/leaders", SIGNED_IN) { leadersPage() }
        act("/leaders/invite", ADMINS, { "/leaders" }) { inviteLeader() }
        page("/leaders/{leader}", ADMINS) { leaderPage() }
        act("/leaders/{leader}", ADMINS, leader) { saveLeader() }
        act("/leaders/{leader}/link", ADMINS, leader) { leaderLink() }
        act("/leaders/{leader}/remove", ADMINS, leader) { removeLeader() }

        page("/account", SIGNED_IN) { accountPage() }
        act("/account/name", SIGNED_IN, { "/account" }) { saveName() }
        act("/account/password", SIGNED_IN, { "/account" }) { changePassword() }
        page("/account/key", LEADERS) { keyPage() }
        act("/account/confirm", LEADERS, { "/account/key" }) { confirmPassword() }
        act("/account/key", LEADERS, { "/account/key" }) { saveKey() }

        page("/server", ADMINS) { serverPage() }
        act("/server", ADMINS, { "/server" }) { saveServer() }
        page("/server/log", ADMINS) { serverLog() }
    }
}
