/*
 * The database's shape. Each step runs once, in order, and is never edited
 * after a release: a change is a new step.
 */
package org.quitlock.circle.server.store

import dev.t342.tracemark.logger

private val trace = logger("store.Migrations")

object Migrations {
    fun run(database: Database) = database.tx {
        run("CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)")
        val at = count("SELECT COALESCE(MAX(version), 0) FROM schema_version").toInt()
        if (at > STEPS.size) throw PlainProblem("This data was written by a newer version of QuitLock Circle. Run that version, or a later one.")
        for (version in at + 1..STEPS.size) {
            STEPS[version - 1].split(";\n").map(String::trim).filter(String::isNotEmpty).forEach { run(it) }
            run("INSERT INTO schema_version (version) VALUES (?)", version)
            trace.info("database brought up to date", "version" to version)
        }
    }

    private val STEPS = listOf(
        // 1: people, phones, and what passes between them. Times are Unix milliseconds.
        """
        CREATE TABLE setting (name TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;

        CREATE TABLE account (
            id TEXT PRIMARY KEY,
            role TEXT NOT NULL,
            nickname TEXT NOT NULL,
            nickname_key TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL,
            password_salt BLOB,
            password_hash BLOB,
            password_memory INTEGER,
            password_passes INTEGER,
            public_key BLOB UNIQUE,
            created INTEGER NOT NULL
        ) STRICT;

        CREATE TABLE session (
            token_hash BLOB PRIMARY KEY,
            account TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
            created INTEGER NOT NULL,
            used INTEGER NOT NULL,
            confirmed INTEGER NOT NULL
        ) STRICT;

        CREATE TABLE invite (
            token_hash BLOB PRIMARY KEY,
            role TEXT NOT NULL,
            account TEXT REFERENCES account (id) ON DELETE CASCADE,
            created INTEGER NOT NULL,
            expires INTEGER NOT NULL
        ) STRICT;

        CREATE TABLE phone (
            id TEXT PRIMARY KEY,
            device_id BLOB NOT NULL,
            link_key BLOB NOT NULL UNIQUE,
            alias TEXT NOT NULL,
            account TEXT UNIQUE REFERENCES account (id) ON DELETE CASCADE,
            device TEXT NOT NULL,
            asked INTEGER NOT NULL,
            joined INTEGER,
            last_seq INTEGER NOT NULL,
            last_heard INTEGER NOT NULL,
            clock_ahead INTEGER NOT NULL DEFAULT 0,
            overview TEXT,
            waiting BLOB,
            chain_broken INTEGER,
            code_hash BLOB,
            code_expires INTEGER
        ) STRICT;

        CREATE UNIQUE INDEX phone_member ON phone (device_id) WHERE joined IS NOT NULL;

        CREATE TABLE history (
            phone TEXT NOT NULL REFERENCES phone (id) ON DELETE CASCADE,
            i INTEGER NOT NULL,
            line TEXT NOT NULL,
            PRIMARY KEY (phone, i)
        ) STRICT, WITHOUT ROWID;

        CREATE TABLE item (
            id TEXT PRIMARY KEY,
            phone TEXT NOT NULL REFERENCES phone (id) ON DELETE CASCADE,
            kind TEXT NOT NULL,
            sender TEXT REFERENCES account (id) ON DELETE SET NULL,
            by_member INTEGER NOT NULL,
            bundle BLOB,
            note TEXT NOT NULL,
            created INTEGER NOT NULL,
            expires INTEGER NOT NULL,
            step TEXT,
            code TEXT,
            answered INTEGER
        ) STRICT;

        CREATE INDEX item_of_phone ON item (phone, created);

        CREATE TABLE approval (
            phone TEXT NOT NULL REFERENCES phone (id) ON DELETE CASCADE,
            payload_hash BLOB NOT NULL,
            key_id BLOB NOT NULL,
            signature BLOB NOT NULL,
            created INTEGER NOT NULL,
            PRIMARY KEY (phone, payload_hash, key_id)
        ) STRICT, WITHOUT ROWID;

        CREATE TABLE app_log (
            id TEXT PRIMARY KEY,
            phone TEXT NOT NULL REFERENCES phone (id) ON DELETE CASCADE,
            received INTEGER NOT NULL,
            text TEXT NOT NULL
        ) STRICT;
        """,
    )
}
