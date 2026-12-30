//! Backing up, and putting a backup back, without losing what is there.

mod rig;

use std::fs;
use std::path::{Path, PathBuf};

use quitlock_circle::backup::{backup, restore};
use quitlock_circle::problem::Result;
use quitlock_circle::store::Database;
use quitlock_core::circle::Role;
use rig::{Rig, names_in, refusal};
use tempfile::TempDir;

fn rig(data: &Path) -> Rig {
    Rig::over(Database::open(data).unwrap(), "https://quitting.group.com")
}

fn add_leader(data: &Path, name: &str) {
    rig(data).leader(name, Role::Admin);
}

fn backed_up(data: &Path) -> Vec<u8> {
    fs::read(backup(data, None).unwrap()).unwrap()
}

fn put(data: &Path, bytes: &[u8]) -> Result<Option<PathBuf>> {
    restore(data, &mut &bytes[..])
}

#[test]
fn a_backup_comes_back_and_what_was_there_is_kept() {
    let folder = TempDir::new().unwrap();
    let data = folder.path();
    add_leader(data, "Dana");
    let link = rig(data).group.access.invite(Role::Leader, None, 60_000);
    link.unwrap();
    let file = backed_up(data);
    add_leader(data, "Robin");

    let kept = put(data, &file).unwrap().unwrap();
    assert_eq!(names_in(data), ["Dana"]);
    let count =
        |tx: &quitlock_circle::store::database::Tx| tx.count("SELECT COUNT(*) FROM invite", []);
    let links = Database::open(data).unwrap().tx(count);
    assert_eq!(links.unwrap(), 0, "old links stay dead");

    // And the other way: what was replaced is itself a backup.
    put(data, &fs::read(kept).unwrap()).unwrap();
    assert_eq!(names_in(data), ["Dana", "Robin"]);
    assert!(!data.join("restoring").exists());
}

#[test]
fn a_backup_goes_into_an_empty_folder() {
    let folder = TempDir::new().unwrap();
    let (old, new) = (folder.path().join("old"), folder.path().join("new"));
    add_leader(&old, "Dana");
    assert!(put(&new, &backed_up(&old)).unwrap().is_none());
    assert_eq!(names_in(&new), ["Dana"]);
}

#[test]
fn a_running_servers_data_is_left_alone() {
    let folder = TempDir::new().unwrap();
    let data = folder.path();
    add_leader(data, "Dana");
    let file = backed_up(data);
    let running = Database::open(data).unwrap();
    assert!(refusal(put(data, &file)).contains("still running"));
    running
        .tx(|tx| tx.run("UPDATE account SET nickname = 'Danielle'", []))
        .unwrap();
    drop(running);
    assert_eq!(names_in(data), ["Danielle"]);
}

#[test]
fn a_bad_file_changes_nothing() {
    let folder = TempDir::new().unwrap();
    let data = folder.path();
    add_leader(data, "Dana");
    let good = backed_up(data);
    for bad in [&[][..], b"not a database", &good[..good.len() / 2]] {
        assert!(refusal(put(data, bad)).contains("Nothing was changed"));
    }
    assert_eq!(names_in(data), ["Dana"]);
}

#[test]
fn data_from_a_newer_version_is_refused_in_plain_words() {
    let folder = TempDir::new().unwrap();
    let data = folder.path();
    let newer = "INSERT INTO schema_version (version) VALUES (99)";
    let db = Database::open(data).unwrap();
    db.tx(|tx| tx.run(newer, [])).unwrap();
    drop(db);
    let before = fs::read(data.join(Database::FILE)).unwrap();
    refusal(Database::open(data));
    assert_eq!(fs::read(data.join(Database::FILE)).unwrap(), before);
}

#[test]
fn a_backup_never_replaces_a_file() {
    let folder = TempDir::new().unwrap();
    let data = folder.path().join("data");
    add_leader(&data, "Dana");
    let there = folder.path().join("letter.txt");
    fs::write(&there, "dear").unwrap();
    assert!(refusal(backup(&data, Some(there.clone()))).contains("already there"));
    assert_eq!(fs::read_to_string(there).unwrap(), "dear");
    let nowhere = folder.path().join("nowhere");
    assert!(refusal(backup(&nowhere, None)).contains("no data"));
    assert!(!nowhere.exists());
}

#[test]
fn everything_is_still_there_after_a_restart() {
    let folder = TempDir::new().unwrap();
    let data = folder.path();
    let before = rig(data);
    let lee = before.leader("Lee", Role::Admin);
    let mut kim = before.phone("Kim");
    before.join(&mut kim, &lee);
    drop((before, lee, kim));

    let again = rig(data);
    let phones = again.group.phones.members().unwrap();
    assert_eq!(phones[0].alias, "Kim");
    assert_eq!(again.group.accounts.leaders().unwrap()[0].nickname, "Lee");
    let history = again.group.phones.history(&phones[0].id, i64::MAX, 10);
    assert!(!history.unwrap().is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = fs::metadata(data.join(Database::FILE)).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
    }
}
