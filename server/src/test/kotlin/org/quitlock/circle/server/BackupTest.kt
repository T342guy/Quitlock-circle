/* Backing up, and putting a backup back, without losing what is there. */
package org.quitlock.circle.server

import org.junit.jupiter.api.io.TempDir
import org.quitlock.circle.protocol.GroupRole
import org.quitlock.circle.server.store.Database
import org.quitlock.circle.server.store.PlainProblem
import java.io.ByteArrayInputStream
import java.nio.file.Files
import java.nio.file.Path
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotNull
import kotlin.test.assertNull

class BackupTest {
    @TempDir
    lateinit var folder: Path

    private fun names(data: Path): List<String> =
        Database.open(data).use { db -> db.tx { all("SELECT nickname FROM account ORDER BY nickname") { it.text("nickname") } } }

    private fun addLeader(data: Path, name: String) = Database.open(data).use { Rig(it).leader(name, GroupRole.ADMIN) }

    private fun put(data: Path, bytes: ByteArray) = restore(data, ByteArrayInputStream(bytes))

    @Test
    fun aBackupComesBackAndWhatWasThereIsKept() {
        val data = folder.resolve("data")
        addLeader(data, "Dana")
        Database.open(data).use { db -> Rig(db).group.access.invite(GroupRole.LEADER, null, 60_000) }
        val file = backup(data, null)
        addLeader(data, "Robin")

        val kept = assertNotNull(put(data, Files.readAllBytes(file)))
        assertEquals(listOf("Dana"), names(data))
        Database.open(data).use { db -> assertEquals(0, db.tx { count("SELECT COUNT(*) FROM invite") }, "old links stay dead") }

        // And the other way: what was replaced is itself a backup.
        put(data, Files.readAllBytes(kept))
        assertEquals(listOf("Dana", "Robin"), names(data))
        assertEquals(emptyList(), Files.list(data).use { all -> all.filter { "restoring" in it.toString() }.toList() })
    }

    @Test
    fun aBackupGoesIntoAnEmptyFolder() {
        val old = folder.resolve("old")
        addLeader(old, "Dana")
        val new = folder.resolve("new")
        assertNull(put(new, Files.readAllBytes(backup(old, null))))
        assertEquals(listOf("Dana"), names(new))
    }

    @Test
    fun aRunningServersDataIsLeftAlone() {
        val data = folder.resolve("data")
        addLeader(data, "Dana")
        val file = Files.readAllBytes(backup(data, null))
        Database.open(data).use { running ->
            assertFailsWith<Settings.Problem> { put(data, file) }
            running.tx { run("UPDATE account SET nickname = 'Danielle'") }
        }
        assertEquals(listOf("Danielle"), names(data))
    }

    @Test
    fun aBadFileChangesNothing() {
        val data = folder.resolve("data")
        addLeader(data, "Dana")
        val good = Files.readAllBytes(backup(data, null))
        val before = names(data)
        for (bad in listOf(ByteArray(0), "not a database".toByteArray(), good.copyOf(good.size / 2))) {
            assertFailsWith<Settings.Problem> { put(data, bad) }
        }
        assertEquals(before, names(data))
    }

    @Test
    fun dataFromANewerVersionIsRefusedInPlainWords() {
        val data = folder.resolve("data")
        Database.open(data).use { it.tx { run("INSERT INTO schema_version (version) VALUES (99)") } }
        val file = Files.readAllBytes(data.resolve(Database.FILE))
        assertFailsWith<PlainProblem> { Database.open(data) }
        assertContentEquals(file, Files.readAllBytes(data.resolve(Database.FILE)))
    }
}
