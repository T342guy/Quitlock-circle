//! SQLite, in one file. One connection behind a lock: a group's server
//! answers a few requests a minute, and one writer at a time is what SQLite
//! does anyway.

use std::cell::Cell;
use std::fs;
use std::io;
use std::path::Path;

use parking_lot::ReentrantMutex;
use rusqlite::{Connection, OpenFlags, Params, Row};
use tracing::{info, warn};

use super::migrations;
use crate::problem::{Problem, Result};

pub struct Database {
    /// The lock can be taken again by the thread that has it.
    inner: ReentrantMutex<Inner>,
}

struct Inner {
    connection: Connection,
    /// Whether a transaction is open.
    open: Cell<bool>,
}

/// One transaction. Values are always bound, never put into the SQL.
pub struct Tx<'c>(&'c Connection);

impl Tx<'_> {
    /// Changes something. Returns how many rows it changed.
    pub fn run(&self, sql: &str, values: impl Params) -> Result<usize> {
        Ok(self.0.prepare_cached(sql)?.execute(values)?)
    }

    pub fn all<T>(
        &self,
        sql: &str,
        values: impl Params,
        read: impl Fn(&Row) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut statement = self.0.prepare_cached(sql)?;
        let mut rows = statement.query(values)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(read(row)?);
        }
        Ok(found)
    }

    pub fn one<T>(
        &self,
        sql: &str,
        values: impl Params,
        read: impl Fn(&Row) -> Result<T>,
    ) -> Result<Option<T>> {
        let mut statement = self.0.prepare_cached(sql)?;
        let mut rows = statement.query(values)?;
        rows.next()?.map(read).transpose()
    }

    /// The first column of the first row, or 0.
    pub fn count(&self, sql: &str, values: impl Params) -> Result<i64> {
        let first = self.one(sql, values, |row| Ok(row.get::<_, Option<i64>>(0)?))?;
        Ok(first.flatten().unwrap_or(0))
    }
}

/// Ends a transaction that was not kept, also when its work panicked.
struct Undo<'i>(&'i Inner);

impl Drop for Undo<'_> {
    fn drop(&mut self) {
        if self.0.open.replace(false) {
            // It fails only when SQLite has rolled back by itself already.
            let _ = self.0.connection.execute_batch("ROLLBACK");
        }
    }
}

impl Database {
    pub const FILE: &str = "circle.db";

    /// The database in `folder`, made or brought up to date if need be.
    pub fn open(folder: &Path) -> Result<Database> {
        if !folder.is_dir() {
            fs::create_dir_all(folder).map_err(|e| unusable(folder, &e))?;
            only_for_owner(folder, 0o700)?;
        }
        let file = folder.join(Self::FILE);
        let is_new = !file.exists();
        if is_new {
            fs::File::create_new(&file).map_err(|e| unusable(&file, &e))?;
        }
        only_for_owner(&file, 0o600)?;
        let database = Database::with(connect(&file)?)?;
        info!(new = is_new, "database open");
        Ok(database)
    }

    /// How much the data in `folder` takes, with what SQLite has yet to
    /// gather into the file.
    pub fn size_in(folder: &Path) -> u64 {
        ["", "-wal"]
            .iter()
            .filter_map(|end| fs::metadata(folder.join(format!("{}{end}", Self::FILE))).ok())
            .map(|file| file.len())
            .sum()
    }

    pub fn in_memory() -> Result<Database> {
        Database::with(Connection::open_in_memory()?)
    }

    fn with(connection: Connection) -> Result<Database> {
        connection.execute_batch(
            "PRAGMA busy_timeout = 10000; -- `admin-link` uses the same file from another process.
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;
             PRAGMA secure_delete = ON;",
        )?;
        let database = Database {
            inner: ReentrantMutex::new(Inner {
                connection,
                open: Cell::new(false),
            }),
        };
        migrations::run(&database)?;
        Ok(database)
    }

    /// Runs `work` as one transaction: all of it is kept, or none. Inside
    /// another, it joins that one, so an error must be passed on, not dropped.
    pub fn tx<T>(&self, work: impl FnOnce(&Tx) -> Result<T>) -> Result<T> {
        let inner = self.inner.lock();
        let tx = Tx(&inner.connection);
        if inner.open.get() {
            return work(&tx);
        }
        inner.connection.execute_batch("BEGIN IMMEDIATE")?;
        inner.open.set(true);
        let undo = Undo(&inner);
        let result = work(&tx)?;
        inner.connection.execute_batch("COMMIT")?;
        inner.open.set(false);
        drop(undo);
        Ok(result)
    }

    /// Makes deletions final: `secure_delete` overwrites deleted rows, and
    /// this empties the write-ahead log, which still holds them.
    pub fn forget(&self) -> Result<()> {
        let inner = self.inner.lock();
        let mut checkpoint = inner
            .connection
            .prepare("PRAGMA wal_checkpoint(TRUNCATE)")?;
        checkpoint.query_row([], |_| Ok(()))?;
        Ok(())
    }

    /// A complete copy in a new file at `target`.
    pub fn backup(&self, target: &Path) -> Result<()> {
        let inner = self.inner.lock();
        // As bytes would do on Linux, but SQLite wants text.
        let name = target
            .to_str()
            .ok_or_else(|| Problem::plain("The backup's name must be plain text."))?;
        inner.connection.execute("VACUUM INTO ?", [name])?;
        only_for_owner(target, 0o600)
    }
}

/// Whether `file` is an undamaged database of this server's.
pub fn is_sound(file: &Path) -> bool {
    let check = || -> Result<bool> {
        let connection = connect(file)?;
        let tx = Tx(&connection);
        let found = tx.one("PRAGMA integrity_check", [], |row| {
            Ok(row.get::<_, String>(0)?)
        })?;
        Ok(found.as_deref() == Some("ok")
            && tx.count("SELECT MAX(version) FROM schema_version", [])? > 0)
    };
    check().unwrap_or(false)
}

/// Gathers `file` into one file, with no log beside it, so that it can be
/// moved. False if someone has it open: SQLite leaves WAL only when alone.
pub fn settle(file: &Path) -> bool {
    let gather = || -> Result<Option<String>> {
        let connection = connect(file)?;
        Tx(&connection).one("PRAGMA journal_mode = DELETE", [], |row| Ok(row.get(0)?))
    };
    matches!(gather(), Ok(Some(mode)) if mode == "delete")
}

fn connect(file: &Path) -> Result<Connection> {
    // Without the default's URI names: a folder may be called anything.
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    Ok(Connection::open_with_flags(file, flags)?)
}

/// Nobody else on the computer may read it.
#[cfg(unix)]
pub fn only_for_owner(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    match fs::set_permissions(path, fs::Permissions::from_mode(mode)) {
        Err(e) if e.kind() == io::ErrorKind::Unsupported => {
            warn!("file permissions not set: this file system has none");
            Ok(())
        }
        done => done.map_err(|e| unusable(path, &e)),
    }
}

#[cfg(not(unix))]
pub fn only_for_owner(_path: &Path, _mode: u32) -> Result<()> {
    warn!("file permissions not set: this system has none like them");
    Ok(())
}

/// Most often a file or folder that belongs to another user.
pub fn unusable(path: &Path, error: &io::Error) -> Problem {
    Problem::Plain(format!(
        "Cannot use {}: {error}. It must belong to the user the server runs as.",
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(db: &Database) -> i64 {
        db.tx(|tx| tx.count("SELECT COUNT(*) FROM setting", []))
            .unwrap()
    }

    fn put(tx: &Tx, name: &str) -> Result<usize> {
        tx.run("INSERT INTO setting (name, value) VALUES (?, '')", [name])
    }

    #[test]
    fn a_transaction_is_kept_whole_or_not_at_all() {
        let db = Database::in_memory().unwrap();
        let failed: Result<()> = db.tx(|tx| {
            put(tx, "one")?;
            db.tx(|inner| put(inner, "two"))?;
            Err(Problem::NotFound)
        });
        assert!(failed.is_err());
        assert_eq!(names(&db), 0);

        db.tx(|tx| {
            put(tx, "one")?;
            db.tx(|inner| put(inner, "two"))
        })
        .unwrap();
        assert_eq!(names(&db), 2);
    }

    #[test]
    fn a_panic_leaves_nothing_behind_and_the_database_usable() {
        let db = Database::in_memory().unwrap();
        let work = std::panic::AssertUnwindSafe(|| {
            db.tx(|tx| -> Result<()> {
                put(tx, "one")?;
                panic!("on purpose")
            })
        });
        assert!(std::panic::catch_unwind(work).is_err());
        assert_eq!(names(&db), 0);
        db.tx(|tx| put(tx, "two")).unwrap();
        assert_eq!(names(&db), 1);
    }
}
