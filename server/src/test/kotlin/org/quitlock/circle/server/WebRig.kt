/* The real server on a port of its own, and browsers without a screen to visit it. */
package org.quitlock.circle.server

import org.quitlock.circle.server.store.Database
import org.quitlock.circle.simphone.HttpTransport
import org.quitlock.circle.simphone.SimPhone
import java.net.CookieManager
import java.net.CookiePolicy
import java.net.ServerSocket
import java.net.URI
import java.net.URLEncoder
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse

class WebRig(db: Database = Database.inMemory(), configure: (Settings) -> Settings = { it }) : AutoCloseable {
    private val port = ServerSocket(0).use { it.localPort }
    val base = "http://localhost:$port"
    val rig = Rig(db, base)
    val group = Group(configure(rig.group.settings.copy(port = port)), db, rig.group.passwords, rig.clock::wallMs)
    private val server = httpServer(group).also { it.start(wait = false) }

    /** A phone that really goes over HTTP. */
    fun phone(name: String) = SimPhone(name, HttpTransport(), rig.clock).apply { setUp() }

    fun browser() = TestBrowser(base)

    override fun close() = server.stop(0, 1000)
}

class TestPage(val status: Int, val path: String, val html: String, val headers: java.net.http.HttpHeaders) {
    operator fun contains(text: String) = text in html

    /** The value of the first hidden field called [name]. */
    fun hidden(name: String): String = checkNotNull(Regex("""name="$name"[^>]*value="([^"]*)"""").find(html)) { "no field $name" }.groupValues[1]
}

class TestBrowser(private val base: String) {
    private val cookies = CookieManager(null, CookiePolicy.ACCEPT_ALL)
    private val client = HttpClient.newBuilder().cookieHandler(cookies).build()

    fun get(path: String): TestPage = follow(send(HttpRequest.newBuilder(URI(base + path)).GET(), path))

    /** Sends a form as a browser does, from this site unless [origin] says otherwise. */
    fun post(path: String, vararg fields: Pair<String, String>, origin: String? = base, follow: Boolean = true): TestPage {
        val body = fields.joinToString("&") { (name, value) -> "$name=${URLEncoder.encode(value, Charsets.UTF_8)}" }
        val request = HttpRequest.newBuilder(URI(base + path)).header("Content-Type", "application/x-www-form-urlencoded")
            .POST(HttpRequest.BodyPublishers.ofString(body))
        origin?.let { request.header("Origin", it) }
        return send(request, path).let { if (follow) follow(it) else it }
    }

    fun signIn(name: String, password: String = PASSWORD) = post("/sign-in", "nickname" to name, "password" to password)

    private fun send(request: HttpRequest.Builder, path: String): TestPage {
        val answer = client.send(request.build(), HttpResponse.BodyHandlers.ofString())
        return TestPage(answer.statusCode(), path, answer.body(), answer.headers())
    }

    private fun follow(page: TestPage): TestPage =
        if (page.status == 303) get(page.headers.firstValue("Location").get()) else page
}

/** What [TestLeader]s sign in with. */
const val PASSWORD = "correct horse battery"
