//! `backup` and `restore`. Restoring is a command because a file copied into
//! a container belongs to the wrong user, and because putting old data under
//! a running server would ruin both.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use tracing::info;

use crate::group::now;
use crate::problem::{Problem, Result};
use crate::store::Database;
use crate::store::database::{is_sound, only_for_owner, settle, unusable};
use crate::times;

/// A new file's name in the backups folder of `data`, with the time in it.
fn new_backup(data: &Path, name: &str) -> Result<PathBuf> {
    let folder = data.join("backups");
    fs::create_dir_all(&folder).map_err(|why| unusable(&folder, &why))?;
    let name = format!("{name}-{}", times::in_a_name(now()));
    let names = std::iter::once(format!("{name}.db"))
        .chain((2..).map(|number| format!("{name}-{number}.db")));
    let free = names.map(|name| folder.join(name)).find(|it| !it.exists());
    free.ok_or_else(|| Problem::failed("no name is left for a backup"))
}

/// A copy of everything in `data`, in a new file. Works beside a running
/// server.
pub fn backup(data: &Path, to: Option<PathBuf>) -> Result<PathBuf> {
    if !data.join(Database::FILE).exists() {
        return Err(Problem::Plain(format!(
            "There is no data in {}. CIRCLE_DATA says where it is.",
            data.display()
        )));
    }
    let file = match to {
        Some(file) => file,
        None => new_backup(data, "circle")?,
    };
    if file.exists() {
        return Err(Problem::Plain(format!(
            "{} is already there.",
            file.display()
        )));
    }
    Database::open(data)?.backup(&file)?;
    Ok(file)
}

/// Puts the backup read from `from` in the place of the data in `data`, which
/// is kept as a backup of its own. Returns where, or None if there was none.
pub fn restore(data: &Path, from: &mut impl Read) -> Result<Option<PathBuf>> {
    let folder = data.join("restoring");
    let done = put_back(data, &folder, from);
    // Nothing in it is needed any more, whether it worked or not.
    let _ = fs::remove_dir_all(&folder);
    done
}

fn put_back(data: &Path, folder: &Path, from: &mut impl Read) -> Result<Option<PathBuf>> {
    // Checked in a folder of its own first, so that a bad file leaves the
    // data as it was. One left by a restore that was cut short goes.
    let _ = fs::remove_dir_all(folder);
    fs::create_dir_all(folder).map_err(|why| unusable(folder, &why))?;
    only_for_owner(folder, 0o700)?;
    let file = folder.join(Database::FILE);
    File::create_new(&file)
        .and_then(|mut to| io::copy(from, &mut to))
        .map_err(|why| unusable(&file, &why))?;
    if !is_sound(&file) {
        return Err(Problem::plain(
            "That is not a whole backup of this server. Nothing was changed.",
        ));
    }
    let restored = Database::open(folder)?;
    // Old sign-ins and links would work again, also ones ended since.
    // Everyone signs in anew.
    restored.tx(|tx| {
        tx.run("DELETE FROM session", [])?;
        tx.run("DELETE FROM invite", [])?;
        Ok(())
    })?;
    restored.forget()?;
    drop(restored);
    let present = data.join(Database::FILE);
    let kept = match present.exists() {
        false => None,
        true => {
            if !settle(&present) {
                return Err(Problem::plain(
                    "The server is still running. Stop it first. Nothing was changed.",
                ));
            }
            let aside = new_backup(data, "circle-before-restore")?;
            fs::rename(&present, &aside).map_err(|why| unusable(&present, &why))?;
            Some(aside)
        }
    };
    fs::rename(&file, &present).map_err(|why| unusable(&present, &why))?;
    info!(replaced = kept.is_some(), "backup restored");
    Ok(kept)
}
