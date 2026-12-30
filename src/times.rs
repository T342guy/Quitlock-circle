//! Times as text, in UTC, for the log and for file names. The day is worked
//! out by core, which every other page uses too.

use quitlock_core::inspect;

/// "2026-12-24 14:03:09".
pub fn seconds(ms: i64) -> String {
    let ms = ms.max(0) as u64;
    let to_the_minute = inspect::format_time(ms);
    let to_the_minute = to_the_minute.trim_end_matches(" UTC");
    format!("{to_the_minute}:{:02}", ms / 1000 % 60)
}

/// "2026-12-24 14:03:09.120".
pub fn exact(ms: i64) -> String {
    format!("{}.{:03}", seconds(ms), ms.max(0) % 1000)
}

/// "2026-12-24-140309", for a file's name.
pub fn in_a_name(ms: i64) -> String {
    seconds(ms).replace(' ', "-").replace(':', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_have_seconds() {
        let ms = 1_800_000_009_120;
        assert_eq!(seconds(ms), "2027-01-15 08:00:09");
        assert_eq!(exact(ms), "2027-01-15 08:00:09.120");
        assert_eq!(in_a_name(ms), "2027-01-15-080009");
    }
}
