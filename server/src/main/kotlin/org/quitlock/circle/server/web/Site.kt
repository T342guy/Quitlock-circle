/*
 * The website and the phones' endpoint over HTTP. Pages are plain functions
 * from a Visit to an Answer; everything about HTTP itself is here.
 */
package org.quitlock.circle.server.web

import dev.t342.tracemark.Level
import dev.t342.tracemark.coroutines.withSpan
import dev.t342.tracemark.logger
import io.ktor.http.ContentType
import io.ktor.http.Cookie
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.Parameters
import io.ktor.http.parseQueryString
import io.ktor.server.application.Application
import io.ktor.server.application.ApplicationCall
import io.ktor.server.request.contentLength
import io.ktor.server.request.header
import io.ktor.server.request.receiveChannel
import io.ktor.server.response.header
import io.ktor.server.response.respondBytes
import io.ktor.server.response.respondText
import io.ktor.server.routing.Route
import io.ktor.server.routing.RoutingCall
import io.ktor.server.routing.get
import io.ktor.server.routing.post
import io.ktor.server.routing.routing
import io.ktor.utils.io.readBuffer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.io.readByteArray
import org.quitlock.circle.protocol.SignedMessage
import org.quitlock.circle.server.Group
import org.quitlock.circle.server.Guesses
import org.quitlock.circle.server.Meters
import org.quitlock.circle.server.Rate
import org.quitlock.circle.server.store.Access
import org.quitlock.circle.server.store.PlainProblem
import org.quitlock.circle.server.words.duration

private val trace = logger("web.Site")

/** Who may open a page. */
enum class Who { ANYONE, SIGNED_IN, LEADERS, ADMINS }

class Site(private val group: Group) {
    val guesses = Guesses(group.now)
    val notices = Notices()

    /** Sign-ins and new passwords from one address. Many people may share one. */
    private val attempts = Rate(most = 60, perMs = 10 * 60 * 1000, group.now)
    private val cookieName = if (group.settings.secure) "__Host-circle" else "circle"

    /** Throws if [key] has guessed wrong too often. */
    fun guard(key: String) {
        val wait = guesses.waitMs(key)
        if (wait > 0) throw PlainProblem("Too many wrong tries. Wait ${duration(wait)} and try again.")
    }

    private val source = group.settings.source

    fun attempt(caller: String) {
        if (!attempts.allows(caller)) throw PlainProblem("Too many tries from this network. Wait ten minutes and try again.")
    }

    fun install(application: Application) {
        application.routing {
            get("/healthz") {
                val ok = withContext(Dispatchers.IO) { group.db.tx { count("SELECT 1") } == 1L }
                call.respondText(if (ok) "ok" else "not ok", status = if (ok) HttpStatusCode.OK else HttpStatusCode.ServiceUnavailable)
            }
            post("/phone") { answerPhone(call) }
            for (asset in Assets.all) get("/assets/${asset.path}") { serve(call, asset) }
            get("/favicon.ico") { serve(call, Assets.icon) }
            Pages(this@Site, this).add()
            get("{...}") { answer(call, "none", Who.ANYONE, emptyMap()) { throw NotFound() } }
        }
    }

    private suspend fun answerPhone(call: ApplicationCall) = trace.withSpan("phone", level = Level.Debug) {
        val body = body(call, SignedMessage.MAX_BYTES)
        val reply = body?.let { withContext(Dispatchers.IO) { group.phoneDesk.answer(it, caller(call)) } }
        if (reply == null) {
            call.respondText("This address is for the QuitLock app.\n", status = HttpStatusCode.BadRequest)
        } else {
            call.respondBytes(reply.encode(), ContentType.Application.OctetStream)
        }
    }

    // Pages.

    fun Route.page(path: String, who: Who, page: Visit.() -> Answer) = get(path) { answer(call, path, who, emptyMap(), page) }

    /**
     * A form. A problem in plain words goes back to [back] as a notice, unless
     * [act] deals with it.
     */
    fun Route.act(path: String, who: Who, back: (Visit) -> String, act: Visit.() -> Answer) = post(path) {
        if (call.request.header(HttpHeaders.Origin) != group.settings.address.url) {
            trace.warn("form refused: it came from another site", "route" to path)
            val address = group.settings.address.url
            return@post finish(call, Answer.Page(problemPage(source, null, "That form came from another address", "Open this site at $address and try again."), 403), null)
        }
        val signedIn = call.request.cookies[cookieName] != null
        val body = body(call, if (signedIn) MAX_FORM else MAX_FORM_SIGNED_OUT)
            ?: return@post finish(call, Answer.Page(problemPage(source, null, "That is too much for one form", "Send less at once."), 413), null)
        answer(call, path, who, fields(String(body, Charsets.UTF_8))) {
            try {
                act()
            } catch (e: PlainProblem) {
                say(e.message, good = false)
                Answer.Go(back(this))
            }
        }
    }

    private suspend fun answer(call: RoutingCall, route: String, who: Who, form: Map<String, String>, page: Visit.() -> Answer) =
        trace.withSpan("page", "route" to route, level = Level.Debug) { span ->
            val asked = Asked(
                path = call.pathParameters.flat(), query = call.request.queryParameters.flat(), form = form,
                caller = caller(call), token = call.request.cookies[cookieName],
            )
            // Pages read the database and hash passwords, which block a thread.
            val (answer, cookie) = withContext(Dispatchers.IO) {
                val visit = Visit(group, this@Site, asked)
                val answer = try {
                    when {
                        who == Who.ANYONE -> visit.page()
                        visit.account == null -> Answer.Go("/sign-in")
                        who == Who.LEADERS && !visit.me.role.leads -> throw NotFound()
                        who == Who.ADMINS && !visit.isAdmin -> throw NotFound()
                        else -> visit.page()
                    }
                } catch (e: NotFound) {
                    Answer.Page(problemPage(source, visit, "Nothing here", "The page does not exist, or it is not yours to see."), 404)
                } catch (e: PlainProblem) {
                    Answer.Page(problemPage(source, visit, "That did not work", e.message), 400)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Meters.failures.inc()
                    trace.error("page failed", "route" to route, cause = e)
                    Answer.Page(problemPage(source, visit, "Something went wrong here", "Nothing was changed. Try again. If it happens again, an admin can look at the server log."), 500)
                }
                answer to visit.cookie
            }
            span.record("status", if (answer is Answer.Page) answer.status else 303)
            finish(call, answer, cookie)
        }

    private suspend fun finish(call: ApplicationCall, answer: Answer, cookie: String?) {
        headers(call)
        call.response.header(HttpHeaders.CacheControl, "no-store")
        cookie?.let {
            call.response.cookies.append(
                Cookie(
                    cookieName, it, path = "/", httpOnly = true, secure = group.settings.secure,
                    maxAge = if (it.isEmpty()) 0 else (Access.LONGEST_MS / 1000).toInt(), extensions = mapOf("SameSite" to "Strict"),
                )
            )
        }
        when (answer) {
            is Answer.Page -> call.respondText(answer.html, ContentType.Text.Html, HttpStatusCode.fromValue(answer.status))
            is Answer.Go -> {
                call.response.header(HttpHeaders.Location, answer.path)
                call.respondText("", status = HttpStatusCode.SeeOther)
            }
            is Answer.Download -> {
                call.response.header(HttpHeaders.ContentDisposition, "attachment; filename=\"${answer.name}\"")
                call.respondText(answer.text, ContentType.Text.Plain)
            }
        }
    }

    private suspend fun serve(call: ApplicationCall, asset: Asset) {
        headers(call)
        call.response.header(HttpHeaders.ETag, asset.tag)
        // Always asked for again, and answered with "still the same": scripts must fit the page.
        call.response.header(HttpHeaders.CacheControl, if (asset.lasting) "public, max-age=2592000" else "no-cache")
        if (call.request.header(HttpHeaders.IfNoneMatch) == asset.tag) call.respondText("", status = HttpStatusCode.NotModified)
        else call.respondBytes(asset.bytes, asset.type)
    }

    /** What the browser may do with a page. Only this site's own files run, and nothing may frame it. */
    private fun headers(call: ApplicationCall) {
        call.response.header(
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; " +
                "form-action 'self'; base-uri 'none'; frame-ancestors 'none'; require-trusted-types-for 'script'",
        )
        call.response.header("X-Content-Type-Options", "nosniff")
        // Not no-referrer: a browser would then leave the origin out of forms too.
        call.response.header("Referrer-Policy", "same-origin")
        call.response.header("Cross-Origin-Opener-Policy", "same-origin")
        call.response.header("Cross-Origin-Resource-Policy", "same-origin")
        call.response.header("Permissions-Policy", "camera=(), geolocation=(), microphone=(), payment=(), usb=()")
        if (group.settings.secure) call.response.header("Strict-Transport-Security", "max-age=31536000")
    }

    /** The body, or null if it is longer than [max]. */
    private suspend fun body(call: ApplicationCall, max: Int): ByteArray? {
        if ((call.request.contentLength() ?: 0) > max) return null
        return call.receiveChannel().readBuffer(max + 1L).readByteArray().takeIf { it.size <= max }
    }

    /** Who is calling. A proxy adds the address it saw at the end; anything before that is the caller's own claim. */
    private fun caller(call: ApplicationCall): String {
        val said = if (group.settings.behindProxy) call.request.headers.getAll("X-Forwarded-For")?.lastOrNull()?.substringAfterLast(',')?.trim() else null
        return said?.ifEmpty { null } ?: call.request.local.remoteAddress
    }

    private fun Parameters.flat() = entries().associate { it.key to it.value.first() }

    companion object {
        /** A form's fields. Not Ktor's parseUrlEncodedParameters, which leaves a space, sent as `+`, a plus sign. */
        internal fun fields(form: String): Map<String, String> = parseQueryString(form, limit = 200).entries().associate { it.key to it.value.first() }

        /** A config with full lists, as hex, inside a form. */
        private const val MAX_FORM = 4 * 1024 * 1024
        private const val MAX_FORM_SIGNED_OUT = 16 * 1024
    }
}

/** Notices waiting for the next page, by session. */
class Notices {
    private val waiting = object : LinkedHashMap<String, Notice>() {
        override fun removeEldestEntry(eldest: Map.Entry<String, Notice>) = size > 1000
    }

    @Synchronized
    fun put(token: String, notice: Notice) {
        waiting[token] = notice
    }

    @Synchronized
    fun take(token: String): Notice? = waiting.remove(token)
}
