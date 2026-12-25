/*
 * `circle backup` and `circle restore`. Restoring is a command because a file
 * copied into a container belongs to the wrong user, and because putting old
 * data under a running server would ruin both.
 */
package org.quitlock.circle.server

import dev.t342.tracemark.logger
import org.quitlock.circle.server.store.Database
import java.io.InputStream
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardCopyOption
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

private val trace = logger("Backup")

/** A new file's name in the backups folder of [data], with the time in it. */
private fun newBackup(data: Path, name: String): Path {
    val folder = Files.createDirectories(data.resolve("backups"))
    val time = DateTimeFormatter.ofPattern("yyyy-MM-dd-HHmmss").withZone(ZoneOffset.UTC).format(Instant.now())
    val names = generateSequence(1) { it + 1 }.map { if (it == 1) "$name-$time.db" else "$name-$time-$it.db" }
    return names.map(folder::resolve).first { !Files.exists(it) }
}

/** A copy of everything in [data], in a new file. Works beside a running server. */
fun backup(data: Path, to: String?): Path {
    val file = to?.let(Path::of) ?: newBackup(data, "circle")
    if (Files.exists(file)) throw Settings.Problem("$file is already there.")
    Database.open(data).use { it.backup(file) }
    return file
}

/**
 * Puts the backup read from [from] in the place of the data in [data], which is
 * kept as a backup of its own. Returns where, or null if there was none.
 */
fun restore(data: Path, from: InputStream): Path? {
    Files.createDirectories(data)
    // Checked in a folder of its own first, so a bad file leaves the data as it was.
    val folder = Files.createTempDirectory(data, "restoring")
    try {
        val file = folder.resolve(Database.FILE)
        Files.copy(from, file)
        if (!Database.isSound(file)) throw Settings.Problem("That is not a whole backup of this server. Nothing was changed.")
        Database.open(folder).use { restored ->
            // Old sign-ins and links would work again, also ones ended since. Everyone signs in anew.
            restored.tx {
                run("DELETE FROM session")
                run("DELETE FROM invite")
            }
            restored.forget()
        }
        val present = data.resolve(Database.FILE)
        val kept = if (Files.exists(present)) {
            if (!Database.settle(present)) throw Settings.Problem("The server is still running. Stop it first. Nothing was changed.")
            val aside = newBackup(data, "circle-before-restore")
            Files.move(present, aside)
        } else null
        Files.move(file, present, StandardCopyOption.ATOMIC_MOVE)
        trace.info("backup restored", "replaced" to (kept != null))
        return kept
    } finally {
        folder.toFile().deleteRecursively()
    }
}
