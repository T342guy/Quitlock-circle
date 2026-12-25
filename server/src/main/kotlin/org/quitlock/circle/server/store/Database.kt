/*
 * SQLite, in one file, through plain JDBC. One connection behind a lock: a
 * group's server answers a few requests a minute, and one writer at a time is
 * what SQLite does anyway.
 */
package org.quitlock.circle.server.store

import dev.t342.tracemark.logger
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.attribute.PosixFilePermissions
import java.sql.Connection
import java.sql.DriverManager
import java.sql.PreparedStatement
import java.sql.ResultSet
import java.sql.SQLException
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

private val trace = logger("store.Database")

class Database private constructor(private val connection: Connection) : AutoCloseable {
    private val lock = ReentrantLock()
    private var open: Tx? = null

    /** Runs [block] as one transaction: all of it is kept, or none. Inside another, it joins that one. */
    fun <T> tx(block: Tx.() -> T): T = lock.withLock {
        open?.let { return it.block() }
        val tx = Tx(connection)
        connection.createStatement().use { it.execute("BEGIN IMMEDIATE") }
        open = tx
        var done = false
        try {
            tx.block().also {
                connection.createStatement().use { it.execute("COMMIT") }
                done = true
            }
        } finally {
            open = null
            if (!done) connection.createStatement().use { it.execute("ROLLBACK") }
        }
    }

    /**
     * Makes deletions final: `secure_delete` overwrites deleted rows, and this
     * empties the write-ahead log, which still holds them.
     */
    fun forget() = lock.withLock {
        connection.createStatement().use { it.execute("PRAGMA wal_checkpoint(TRUNCATE)") }
        Unit
    }

    /** A complete copy in a new file at [target]. */
    fun backup(target: Path) = lock.withLock {
        connection.prepareStatement("VACUUM INTO ?").use {
            it.setString(1, target.toString())
            it.execute()
        }
        onlyForOwner(target, "rw-------")
    }

    override fun close() = lock.withLock { connection.close() }

    companion object {
        const val FILE = "circle.db"

        /** The database in [folder], made or brought up to date if need be. */
        fun open(folder: Path): Database {
            if (!Files.isDirectory(folder)) {
                Files.createDirectories(folder)
                onlyForOwner(folder, "rwx------")
            }
            val file = folder.resolve(FILE)
            val isNew = !Files.exists(file)
            if (isNew) Files.createFile(file)
            onlyForOwner(file, "rw-------")
            return open("jdbc:sqlite:$file").also { trace.info("database open", "new" to isNew) }
        }

        fun inMemory(): Database = open("jdbc:sqlite::memory:")

        /** Whether [file] is an undamaged database of this server's. */
        fun isSound(file: Path): Boolean = try {
            DriverManager.getConnection("jdbc:sqlite:$file").use { connection ->
                val tx = Tx(connection)
                tx.one("PRAGMA integrity_check") { it.text("integrity_check") } == "ok" && tx.count("SELECT MAX(version) FROM schema_version") > 0
            }
        } catch (e: SQLException) {
            false
        }

        /**
         * Gathers [file] into one file, with no log beside it, so that it can be
         * moved. False if someone has it open: SQLite leaves WAL only when alone.
         */
        fun settle(file: Path): Boolean = try {
            DriverManager.getConnection("jdbc:sqlite:$file").use { connection ->
                Tx(connection).one("PRAGMA journal_mode = DELETE") { it.text("journal_mode") } == "delete"
            }
        } catch (e: SQLException) {
            false
        }

        private fun open(url: String): Database {
            val connection = DriverManager.getConnection(url)
            connection.createStatement().use {
                it.execute("PRAGMA journal_mode = WAL")
                it.execute("PRAGMA synchronous = FULL")
                it.execute("PRAGMA foreign_keys = ON")
                it.execute("PRAGMA secure_delete = ON")
                // `circle admin-link` uses the same file from another process.
                it.execute("PRAGMA busy_timeout = 10000")
            }
            return Database(connection).also(Migrations::run)
        }

        /** Nobody else on the computer may read it. Not every file system can say so. */
        private fun onlyForOwner(path: Path, permissions: String) {
            try {
                Files.setPosixFilePermissions(path, PosixFilePermissions.fromString(permissions))
            } catch (e: UnsupportedOperationException) {
                trace.warn("file permissions not set: this file system has none")
            }
        }
    }
}

/** One transaction. Values are always bound, never put into the SQL. */
class Tx(private val connection: Connection) {
    fun run(sql: String, vararg values: Any?): Int = prepare(sql, values).use { it.executeUpdate() }

    fun <T> all(sql: String, vararg values: Any?, read: (Row) -> T): List<T> = prepare(sql, values).use { statement ->
        statement.executeQuery().use { rows ->
            val row = Row(rows)
            buildList { while (rows.next()) add(read(row)) }
        }
    }

    fun <T> one(sql: String, vararg values: Any?, read: (Row) -> T): T? = all(sql, *values, read = read).firstOrNull()

    fun count(sql: String, vararg values: Any?): Long = one(sql, *values) { it.first() } ?: 0

    private fun prepare(sql: String, values: Array<out Any?>): PreparedStatement {
        val statement = connection.prepareStatement(sql)
        values.forEachIndexed { i, value ->
            when (value) {
                null -> statement.setObject(i + 1, null)
                is String -> statement.setString(i + 1, value)
                is Long -> statement.setLong(i + 1, value)
                is Int -> statement.setInt(i + 1, value)
                is Boolean -> statement.setInt(i + 1, if (value) 1 else 0)
                is ByteArray -> statement.setBytes(i + 1, value)
                is org.quitlock.core.Bytes -> statement.setBytes(i + 1, value.toByteArray())
                else -> error("no way to store a ${value::class.simpleName}")
            }
        }
        return statement
    }
}

class Row(private val rows: ResultSet) {
    fun first(): Long = rows.getLong(1)
    fun text(name: String): String = checkNotNull(rows.getString(name)) { "$name is null" }
    fun textOrNull(name: String): String? = rows.getString(name)
    fun long(name: String): Long = rows.getLong(name)
    fun longOrNull(name: String): Long? = rows.getLong(name).takeUnless { rows.wasNull() }
    fun flag(name: String): Boolean = rows.getInt(name) != 0
    fun bytes(name: String): ByteArray = checkNotNull(rows.getBytes(name)) { "$name is null" }
    fun bytesOrNull(name: String): ByteArray? = rows.getBytes(name)
}
