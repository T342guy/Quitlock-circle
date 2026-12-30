//! What a crash leaves behind: a file with where it happened and the last
//! lines of the log.

use std::backtrace::Backtrace;
use std::fs;
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};

use tracing::error;

use super::report;
use crate::group::now;
use crate::store::database::only_for_owner;
use crate::times;

/// How many dumps are kept, the newest.
const KEPT: usize = 5;

/// From now on, a panic is logged and leaves a dump in `folder`.
pub fn write_dumps_in(folder: PathBuf) {
    panic::set_hook(Box::new(move |crash| {
        let place = crash.location().map_or("an unknown place".into(), |at| {
            format!("{}:{}", at.file(), at.line())
        });
        error!(at = place, "the program failed: {}", words(crash));
        let text = format!(
            "{}\nIt failed at {place}: {}\n\n{}",
            report("after a crash"),
            words(crash),
            Backtrace::force_capture()
        );
        // There is nobody left to tell if this fails too.
        let _ = write(&folder, &text);
    }));
}

/// Only words fixed in the program. A message put together as it ran may
/// hold what it was working on.
fn words<'c>(crash: &'c PanicHookInfo) -> &'c str {
    let fixed = crash.payload().downcast_ref::<&'static str>();
    fixed.copied().unwrap_or("(its message is left out)")
}

fn write(folder: &Path, text: &str) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    let file = folder.join(format!("crash-{}.txt", times::in_a_name(now())));
    fs::write(&file, text)?;
    // A dump others can read is better than none.
    let _ = only_for_owner(&file, 0o600);
    let mut dumps: Vec<PathBuf> = fs::read_dir(folder)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|it| it == "txt"))
        .collect();
    // Their names begin with the time, so this is oldest first.
    dumps.sort();
    let old = dumps.len().saturating_sub(KEPT);
    dumps[..old].iter().try_for_each(fs::remove_file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_dumps_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        for i in 0..7 {
            let name = format!("crash-2020-01-0{}-000000.txt", i + 1);
            fs::write(folder.path().join(name), "old").unwrap();
        }
        write(folder.path(), "new").unwrap();
        let mut left: Vec<String> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["new", "old", "old", "old", "old"]);
    }
}
