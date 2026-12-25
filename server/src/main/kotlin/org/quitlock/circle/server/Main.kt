/* `circle`: run the server, make an admin's link, or back its data up. */
package org.quitlock.circle.server

import dev.t342.tracemark.Tracemark
import dev.t342.tracemark.logger
import io.ktor.server.cio.CIO
import io.ktor.server.cio.CIOApplicationEngine
import io.ktor.server.engine.EmbeddedServer
import io.ktor.server.engine.embeddedServer
import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.server.store.Access
import org.quitlock.circle.server.store.Database
import org.quitlock.circle.server.store.PlainProblem
import org.quitlock.circle.server.web.Site
import java.nio.file.Files
import java.nio.file.FileSystemException
import java.nio.file.Path
import java.time.Instant
import kotlin.system.exitProcess

private val trace = logger("Main")

private const val USAGE = """QuitLock Circle: a group's own server for QuitLock.

  circle                      run the server
  circle admin-link           print a link that makes a new admin
  circle admin-link <name>    print a link that sets a new password for a leader
  circle backup [file]        write a copy of all data to a new file
  circle restore < file       put a backup in the place of the data; stop the server first
  circle version

Settings come from environment variables that start with CIRCLE_: see docs/hosting.md."""

fun main(args: Array<String>) {
    try {
        when (args.firstOrNull()) {
            null, "serve" -> serve(Settings.from(System.getenv()))
            "admin-link" -> println(adminLink(Settings.from(System.getenv()), args.getOrNull(1)))
            "backup" -> println("Backed up to ${backup(Settings.dataIn(System.getenv()), args.getOrNull(1))}")
            "restore" -> {
                val kept = restore(Settings.dataIn(System.getenv()), System.`in`)
                println("Restored. Start the server, and everyone signs in again." + (kept?.let { " What was there is in $it." } ?: ""))
            }
            "version", "--version" -> println(Version.NAME)
            "help", "--help", "-h" -> println(USAGE)
            else -> throw Settings.Problem("There is no command ${args[0]}.\n\n$USAGE")
        }
    } catch (e: Settings.Problem) {
        giveUp(e.message)
    } catch (e: PlainProblem) {
        giveUp(e.message)
    } catch (e: FileSystemException) {
        // Most often a file or folder that belongs to another user.
        giveUp("Cannot use ${e.file}: ${e.reason ?: e.javaClass.simpleName}. It must belong to the user the server runs as.")
    }
}

private fun giveUp(why: String?): Nothing {
    System.err.println(why)
    exitProcess(2)
}

/** The server for [group], ready to start. */
fun httpServer(group: Group): EmbeddedServer<CIOApplicationEngine, CIOApplicationEngine.Configuration> =
    embeddedServer(CIO, port = group.settings.port, host = group.settings.bind) { Site(group).install(this) }

private fun serve(settings: Settings) {
    Logs.install(settings)
    val db = Database.open(settings.data)
    val group = Group(settings, db)
    trace.info("starting", "version" to Version.NAME, "port" to settings.port, "secure" to settings.secure, "behind_proxy" to settings.behindProxy)
    if (!settings.secure) trace.warn("running without https: only for trying it out on this computer")
    if (!group.accounts.hasAdmin()) trace.warn("there is no admin yet: run `circle admin-link`")
    val server = httpServer(group)
    // On `docker stop` or Ctrl+C: finish what is being answered, then close the database.
    Runtime.getRuntime().addShutdownHook(Thread {
        server.stop(500, 5_000)
        db.close()
        trace.info("stopped")
        Tracemark.flush()
    })
    server.start(wait = false)
    Logs.state = "running since ${Instant.ofEpochMilli(group.started)}"
    trace.info("ready")
    Thread.currentThread().join()
}

/** Works beside a running server: both use the same file. */
fun adminLink(settings: Settings, name: String?): String = openData(settings).use { db ->
    val group = Group(settings, db)
    val account = name?.let {
        group.accounts.named(it)?.takeIf { found -> found.role.leads } ?: throw Settings.Problem("No leader goes by the name $it.")
    }
    val token = group.access.invite(account?.role ?: GroupRole.ADMIN, account?.id, Access.ADMIN_LINK_MS)
    "Open this within an hour. It works once:\n${settings.address.url}/invite/$token"
}

private fun openData(settings: Settings): Database {
    Files.createDirectories(settings.data)
    return Database.open(settings.data)
}
