/* What the group's admins set on the Server page. */
package org.quitlock.circle.server.store

import org.quitlock.circle.protocol.Names

class GroupSettings(private val db: Database) {
    var name: String
        get() = read("name") ?: "QuitLock Circle"
        set(value) = write("name", Names.title(value) ?: throw PlainProblem("A group name is up to ${Names.MAX_TITLE} letters, digits and ordinary signs."))

    /** Whether new phones may ask to join. */
    var open: Boolean
        get() = read("open") != "no"
        set(value) = write("open", if (value) "yes" else "no")

    private fun read(name: String): String? = db.tx { one("SELECT value FROM setting WHERE name = ?", name) { it.text("value") } }

    private fun write(name: String, value: String) {
        db.tx { run("INSERT INTO setting (name, value) VALUES (?, ?) ON CONFLICT (name) DO UPDATE SET value = excluded.value", name, value) }
    }
}
