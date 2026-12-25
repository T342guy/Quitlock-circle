package org.quitlock.circle.server

import dev.t342.tracemark.captureLogs
import org.quitlock.circle.protocol.Accepted
import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.protocol.ServerReply
import org.quitlock.circle.server.store.Database
import org.quitlock.circle.server.web.Site
import org.quitlock.circle.simphone.SimKey
import org.quitlock.circle.simphone.SimPhone
import org.quitlock.core.DelayTier
import org.quitlock.core.PendingKind
import org.quitlock.core.fingerprint
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.nio.file.Files
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertContains
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** The pages over real HTTP, with the browser's signing done by the test. */
class WebTest {
    private val web = WebRig()
    private val group = web.group
    private val clock = web.rig.clock
    private val dana = TestLeader(group, "Dana", GroupRole.ADMIN)

    @AfterTest
    fun stop() = web.close()

    private fun String.bytes() = checkNotNull(org.quitlock.core.Bytes.fromHex(this, length / 2)).toByteArray()
    private fun signature(key: SimKey, payload: String) = org.quitlock.core.Bytes(key.sign(payload.bytes())).toHex()

    private fun sync(phone: SimPhone) = clock.skip(1).let { phone.link.sync() }
    private fun acceptAll(phone: SimPhone) = phone.link.state?.inbox.orEmpty().map { clock.skip(1).run { phone.link.accept(it.id, PIN) } }
    private fun idOf(alias: String) = checkNotNull(group.phones.members().firstOrNull { it.alias == alias }).id

    /** [alias] joins, and Dana accepts on the Requests page. */
    private fun join(alias: String, browser: TestBrowser): SimPhone {
        val phone = web.phone(alias)
        assertIs<ServerReply.Asked>(phone.link.join(group.settings.address, alias))
        clock.skip(1)
        val page = browser.get("/requests")
        assertContains(page.html, checkNotNull(phone.link.state).joinCode)
        val payload = page.hidden("payload")
        browser.post("/requests/${group.phones.asking().single().id}/accept", "payload" to payload, "signature" to signature(dana.key, payload))
        sync(phone)
        acceptAll(phone)
        sync(phone)
        return phone
    }

    @Test
    fun formsAreReadAsBrowsersSendThem() {
        assertEquals(mapOf("a" to "one two", "b" to "1+1=2 & más", "c" to ""), Site.fields("a=one+two&b=1%2B1%3D2+%26+m%C3%A1s&c="))
    }

    @Test
    fun joiningOverTheWeb() {
        val browser = web.browser()
        browser.signIn("Dana")
        val sam = join("Sam", browser)
        assertEquals(listOf(dana.key.publicKey), sam.partnerKeys)
        val page = browser.get("/phones/${idOf("Sam")}")
        assertContains(page.html, fingerprint(dana.key.publicKey))
        assertContains(page.html, "Dana · Admin")
        assertContains(page.html, sam.config.dnsHost)
    }

    @Test
    fun everyPageOpens() {
        val admin = web.browser()
        admin.signIn("Dana")
        TestLeader(group, "Lee", GroupRole.LEADER)
        group.accounts.create(GroupRole.LEADER, "New", group.passwords.create(PASSWORD)) // Has no key yet.
        val lee = web.browser().apply { signIn("Lee") }
        val new = web.browser().apply { signIn("New") }
        val general = listOf("/phones", "/requests", "/leaders", "/account", "/account/key")
        fun open(browser: TestBrowser, paths: List<String>) = paths.forEach {
            val page = browser.get(it)
            assertEquals(200, page.status, it)
            assertFalse("Something went wrong" in page, it)
        }
        open(web.browser(), listOf("/sign-in", "/code"))
        for (browser in listOf(admin, lee, new)) open(browser, general)

        // A phone in every state: just accepted, silent, set up, armed, waiting, counting down, removed.
        val sam = web.phone("Sam")
        sam.link.join(group.settings.address, "Sam")
        for (browser in listOf(admin, lee, new)) open(browser, general)
        dana.accept(group.phones.asking().single())
        val id = idOf("Sam")
        val phone = listOf("", "/history", "/waiting", "/partner", "/ask-log", "/remove").map { "/phones/$id$it" }
        fun openAll() = listOf(admin, lee, new).forEach { open(it, phone + general) }
        openAll()
        assertEquals(400, admin.get("/phones/$id/suggest").status, "there are no settings to change yet")
        sync(sam)
        openAll()
        open(admin, listOf("/phones/$id/suggest"))
        acceptAll(sam)
        sam.suspended = mapOf("com.example.game" to "blocklist")
        sam.arm()
        sam.link.sendLog()
        sync(sam)
        dana.suggest(checkNotNull(group.phones.find(id)), sam.config.copy(delayTier = DelayTier.VERY_LONG))
        sync(sam)
        openAll()
        assertContains(admin.get("/phones/$id").html, "com.example.game: on the blocklist")
        sam.link.state?.inbox?.forEach { sam.link.decline(it.id) }
        clock.skip(1)
        sam.requestExit()
        sync(sam)
        openAll()
        dana.approve(checkNotNull(group.phones.find(id)))
        openAll()
        sync(sam)
        openAll()
        open(admin, listOf("/server", "/server/log", "/leaders/${dana.id}", "/phones/$id/history.jsonl", "/phones/$id/logs/${group.phones.logs(id).single().id}"))
        clock.skip(20 * 60 * 1000) // Pages that ask for the password again.
        openAll()
        clock.skip(60 * 60 * 1000)
        openAll()
    }

    @Test
    fun suggestingAndApprovingOverTheWeb() {
        val browser = web.browser()
        browser.signIn("Dana")
        val sam = join("Sam", browser)
        sam.arm()
        sync(sam)
        val id = idOf("Sam")
        val now = sam.config
        val fields = arrayOf(
            "dns_host" to now.dnsHost, "dns_fallback" to now.dnsFallback.orEmpty(), "delay_tier" to "short",
            "install_policy" to now.installPolicy.wire, "trusted_installers" to now.trustedInstallers.joinToString("\r\n"),
            "app_blocklist" to "com.example.game\r\n", "app_allowlist" to "", "browser_allowlist" to "", "url_blocklist" to "", "url_allowlist" to "",
            "safesearch" to "on", "no_incognito" to "on", "safe_sites" to "on", "note" to "For the trip",
        )
        val review = browser.post("/phones/$id/suggest", *fields)
        assertContains(review.html, "Blocked apps: adds com.example.game")
        assertContains(review.html, "Delay: now short · 3 h")
        assertContains(review.html, "It loosens protection")
        val payload = review.hidden("payload")
        browser.post("/phones/$id/suggestions", "payload" to payload, "signature" to signature(dana.key, payload), "note" to "For the trip")
        sync(sam)
        assertEquals("For the trip", assertNotNull(sam.link.state).inbox.single().note)
        assertEquals("delayed", assertIs<Accepted.Done>(acceptAll(sam).single()).result.effect)
        assertTrue(sam.cancelCountdown())

        clock.skip(1)
        sam.requestExit()
        sync(sam)
        val waiting = browser.get("/phones/$id/waiting")
        assertContains(waiting.html, "Removes QuitLock from this phone.")
        val exit = waiting.hidden("payload")
        val done = browser.post("/phones/$id/approve", "payload" to exit, "shown" to waiting.hidden("shown"), "signature" to signature(dana.key, exit))
        assertContains(done.html, "Approved.")
        sync(sam)
        assertEquals(PendingKind.EXIT, sam.countdown?.kind)
    }

    @Test
    fun mistakesInTheEditorAreNamedAndNothingTypedIsLost() {
        val browser = web.browser()
        browser.signIn("Dana")
        join("Sam", browser)
        val page = browser.post(
            "/phones/${idOf("Sam")}/suggest", "dns_host" to "dns.example.org", "dns_fallback" to "", "delay_tier" to "long",
            "install_policy" to "open", "app_blocklist" to "com.example.game\r\nnot a package",
        )
        assertEquals(400, page.status)
        assertContains(page.html, "“not a package” is not a package name")
        assertContains(page.html, "com.example.game")
    }

    @Test
    fun aMemberSeesTheirOwnPhoneAndNothingElse() {
        val leader = web.browser()
        leader.signIn("Dana")
        val sam = join("Sam", leader)
        join("Pat", leader)
        clock.skip(1)
        val given = assertNotNull(sam.link.signInCode())
        val browser = web.browser()
        val mine = browser.post("/code", "nickname" to "sam", "code" to given.code, "new" to "a quiet place 42", "again" to "a quiet place 42")
        assertEquals("/phones/${idOf("Sam")}", mine.path)
        val others = listOf(
            "/phones/${idOf("Pat")}", "/phones/${idOf("Pat")}/history", "/phones/${idOf("Pat")}/history.jsonl", "/phones/${idOf("Pat")}/suggest",
            "/phones/${idOf("Pat")}/waiting", "/phones", "/requests", "/server", "/server/log", "/leaders/${dana.id}", "/account/key",
            "/phones/${idOf("Sam")}/remove", "/phones/${idOf("Sam")}/partner", "/phones/${idOf("Sam")}/ask-log",
        )
        for (path in others) assertEquals(404, browser.get(path).status, path)
        // And the forms behind them.
        browser.post("/phones/${idOf("Sam")}/remove", "password" to "a quiet place 42")
        browser.post("/phones/${idOf("Pat")}/suggestions", "payload" to "00")
        browser.post("/leaders/${dana.id}", "nickname" to "Danny", "title" to "x", "role" to "leader")
        browser.post("/server", "name" to "Mine")
        assertEquals(2, group.phones.members().size)
        assertEquals("Dana", dana.account.nickname)
        assertEquals("QuitLock Circle", group.about.name)
        assertTrue(group.mailbox.open(idOf("Pat")).isEmpty())
    }

    @Test
    fun aLeaderCannotMakeThemselvesAdmin() {
        val lee = TestLeader(group, "Lee", GroupRole.LEADER)
        val browser = web.browser()
        browser.signIn("Lee")
        browser.post("/leaders/${lee.id}", "nickname" to "Lee", "title" to "Admin", "role" to "admin")
        browser.post("/leaders/invite", "role" to "admin")
        assertEquals(GroupRole.LEADER, lee.account.role)
        assertEquals("Leader", lee.account.title)
        assertEquals(0, group.db.tx { count("SELECT COUNT(*) FROM invite") })
    }

    @Test
    fun aTitleNeverHidesTheRole() {
        TestLeader(group, "Lee", GroupRole.LEADER)
        val lee = checkNotNull(group.accounts.named("Lee"))
        val browser = web.browser()
        browser.signIn("Dana")
        browser.post("/leaders/${lee.id}", "nickname" to "Lee", "title" to "Admin", "role" to "leader")
        assertContains(browser.get("/leaders").html, "Admin (Leader)")
    }

    @Test
    fun formsFromOtherSitesAreRefused() {
        val browser = web.browser()
        browser.signIn("Dana")
        for (origin in listOf(null, "null", "https://evil.example", "${web.base}.evil.example")) {
            assertEquals(403, browser.post("/server", "name" to "Taken", origin = origin).status, "from $origin")
        }
        assertEquals("QuitLock Circle", group.about.name)
    }

    @Test
    fun nothingShowsWithoutSigningIn() {
        val browser = web.browser()
        for (path in listOf("/", "/phones", "/requests", "/leaders", "/account", "/account/key", "/server", "/server/log")) {
            assertEquals("/sign-in", browser.get(path).path, path)
        }
        assertEquals("/sign-in", browser.post("/server", "name" to "Taken").path)
        assertEquals("QuitLock Circle", group.about.name)
    }

    @Test
    fun wrongPasswordsAreSlowedDownAndTellNobodyApart() {
        val browser = web.browser()
        val known = browser.signIn("Dana", "wrong")
        val unknown = browser.signIn("Nobody", "wrong")
        assertEquals(400, known.status)
        assertEquals(known.html.replace("Dana", "X"), unknown.html.replace("Nobody", "X"))
        repeat(5) { browser.signIn("Dana", "wrong") }
        assertContains(browser.signIn("Dana").html, "Too many wrong tries")
        clock.skip(31_000)
        assertEquals("/phones", browser.signIn("Dana").path)
    }

    @Test
    fun signingAsksForThePasswordAgainAfterAWhile() {
        val browser = web.browser()
        browser.signIn("Dana")
        val phone = web.phone("Sam")
        phone.link.join(group.settings.address, "Sam")
        clock.skip(16 * 60 * 1000)
        val page = browser.get("/requests")
        assertContains(page.html, "name=\"password\"")
        val payload = page.hidden("payload")
        val fields = arrayOf("payload" to payload, "signature" to signature(dana.key, payload))
        val path = "/requests/${group.phones.asking().single().id}/accept"
        assertContains(browser.post(path, *fields).html, "That is not your password")
        assertEquals(1, group.phones.asking().size)
        browser.post(path, *fields, "password" to PASSWORD)
        assertEquals(1, group.phones.members().size)
    }

    @Test
    fun aNewPasswordSignsOtherBrowsersOut() {
        val here = web.browser()
        val there = web.browser()
        here.signIn("Dana")
        there.signIn("Dana")
        here.post("/account/password", "current" to PASSWORD, "new" to "something else 77", "again" to "something else 77")
        assertEquals("/account", here.get("/account").path)
        assertEquals("/sign-in", there.get("/account").path)
        assertEquals(400, web.browser().signIn("Dana").status)
    }

    @Test
    fun anInviteWorksOnce() {
        val browser = web.browser()
        browser.signIn("Dana")
        val token = assertNotNull(Regex("/invite/([\\w-]+)").find(browser.post("/leaders/invite", "role" to "leader").html)).groupValues[1]
        val lee = web.browser()
        assertEquals(400, lee.post("/invite/$token", "nickname" to "dana", "new" to PASSWORD, "again" to PASSWORD).status, "the name is taken")
        assertEquals("/account/key", lee.post("/invite/$token", "nickname" to "Lee", "new" to PASSWORD, "again" to PASSWORD).path)
        assertEquals(GroupRole.LEADER, group.accounts.named("Lee")?.role)
        assertEquals(400, web.browser().get("/invite/$token").status)
        assertEquals(400, web.browser().get("/invite/made-up").status)
    }

    @Test
    fun aKeyIsRegisteredOnlyWithProof() {
        val lee = SimKey("Lee")
        group.accounts.create(GroupRole.LEADER, "Lee", group.passwords.create(PASSWORD))
        val id = checkNotNull(group.accounts.named("Lee")).id
        val browser = web.browser()
        browser.signIn("Lee")
        val words = KeyProof.words(group.settings.address, id)
        fun send(key: SimKey, proof: ByteArray) =
            browser.post("/account/key", "public_key" to key.publicKey.toHex(), "proof" to org.quitlock.core.Bytes(proof).toHex())
        val prefix = "QuitLock circle key v1".toByteArray() + 0
        send(lee, lee.signRaw(prefix + "elsewhere $id".toByteArray()))
        send(lee, lee.sign(words.toByteArray()))
        send(dana.key, lee.signRaw(prefix + words.toByteArray()))
        assertNull(group.accounts.find(id)?.publicKey)
        send(lee, lee.signRaw(prefix + words.toByteArray()))
        assertEquals(lee.publicKey, group.accounts.find(id)?.publicKey)
    }

    @Test
    fun whatPeopleTypeIsNeverMarkup() {
        val browser = web.browser()
        browser.signIn("Dana")
        group.about.name = "A <script>x</script> group"
        group.accounts.rename(dana.id, "<b>Dana</b>")
        val page = browser.get("/leaders").html
        assertFalse("<b>Dana" in page || "<script>x" in page)
        assertContains(page, "&lt;b&gt;Dana&lt;/b&gt;")
    }

    @Test
    fun everyPageOffersItsSource() {
        val link = """<a href="${Version.SOURCE}">Source code</a>"""
        // Also to someone not signed in, and when something went wrong.
        val signedIn = web.browser().apply { signIn("Dana") }
        val refused = web.browser().post("/sign-in", origin = "https://evil.example")
        for (page in listOf(signedIn.get("/phones"), web.browser().get("/sign-in"), web.browser().get("/nothing"), refused)) assertContains(page.html, link)
    }

    @Test
    fun everyAnswerHasTheSafetyHeaders() {
        for (path in listOf("/sign-in", "/assets/circle.js", "/nothing")) {
            val headers = web.browser().get(path).headers
            assertContains(headers.firstValue("Content-Security-Policy").orElse(""), "script-src 'self'")
            assertEquals("nosniff", headers.firstValue("X-Content-Type-Options").orElse(""))
        }
        val cookie = web.browser().post("/sign-in", "nickname" to "Dana", "password" to PASSWORD, follow = false).headers.firstValue("Set-Cookie").get()
        assertContains(cookie, "HttpOnly")
        assertContains(cookie, "SameSite=Strict")
    }

    @Test
    fun onlyMessagesFromPhonesAreAnsweredAsSuch() {
        val client = HttpClient.newHttpClient()
        fun send(body: ByteArray) = client.send(
            HttpRequest.newBuilder(URI("${web.base}/phone")).POST(HttpRequest.BodyPublishers.ofByteArray(body)).build(), HttpResponse.BodyHandlers.ofString(),
        ).statusCode()
        assertEquals(400, send(ByteArray(0)))
        assertEquals(400, send(ByteArray(3 * 1024 * 1024)))
        assertEquals(200, client.send(HttpRequest.newBuilder(URI("${web.base}/healthz")).build(), HttpResponse.BodyHandlers.ofString()).statusCode())
    }

    @Test
    fun webLogsNameNobody() {
        val records = captureLogs {
            val browser = web.browser()
            browser.signIn("Dana", "a wrong one")
            browser.signIn("Dana")
            join("Sam", browser)
            browser.post("/leaders/invite", "role" to "leader")
            browser.post("/account/name", "nickname" to "Danielle")
            browser.get("/phones/${idOf("Sam")}")
        }
        val text = records.joinToString("\n") { "${it.message} ${it.fields} ${it.spans.map { span -> span.fields }}" }
        assertTrue(records.isNotEmpty())
        for (secret in listOf("Dana", "Sam", "Danielle", PASSWORD, "a wrong one", PIN)) {
            assertFalse(secret in text, "a log line holds $secret")
        }
        // The route's pattern may be logged, but never the link's own token.
        assertFalse(Regex("/invite/[^{]").containsMatchIn(text))
    }

    @Test
    fun everythingIsStillThereAfterARestart() {
        val folder = Files.createTempDirectory("circle-test")
        var phone: SimPhone
        WebRig(Database.open(folder)).use { first ->
            val lee = TestLeader(first.group, "Lee", GroupRole.ADMIN)
            phone = SimPhone("Kim", first.rig.transport, first.rig.clock).apply { setUp() }
            first.rig.join(phone, lee)
            first.group.db.close()
        }
        val db = Database.open(folder)
        val again = Rig(db)
        assertEquals("Kim", again.group.phones.members().single().alias)
        assertEquals("Lee", again.group.accounts.leaders().single().nickname)
        assertTrue(again.group.phones.history(again.group.phones.members().single().id).isNotEmpty())
        db.close()
        assertEquals("rw-------", java.nio.file.attribute.PosixFilePermissions.toString(Files.getPosixFilePermissions(folder.resolve("circle.db"))))
        folder.toFile().deleteRecursively()
    }
}
