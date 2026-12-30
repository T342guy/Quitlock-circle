//! For admins: what the group sets for itself, and how the server is doing.

use std::path::Path;

use maud::html;
use quitlock_core::circle::names::MAX_TITLE;

use super::parts::{Field, Weight, button, fact, island, length, link, moment, muted, sends, tick};
use super::shell::{Page, Tab};
use super::visit::{Answer, Visit};
use super::words::size;
use crate::problem::Result;
use crate::settings::VERSION;
use crate::store::Database;
use crate::{logs, meters};

pub fn page(visit: &mut Visit) -> Result<Answer> {
    let group = visit.group;
    let data = match Database::size_in(&group.settings.data) {
        0 => "In memory".into(),
        bytes => size(bytes) + &space_left(&group.settings.data),
    };
    let phones = format!(
        "{} in the group, {} asking",
        group.phones.members()?.len(),
        group.phones.asking()?.len()
    );
    let counted = meters::snapshot();
    let warnings = logs::recent_warnings(20);
    Page::new("Server", Tab::Server).show(
        visit,
        html! {
            div.islands {
                (island("Group", html! {
                    (sends("/server", html! {
                        (Field {
                            value: &group.about.name()?,
                            hint: "Members see it on their phones.",
                            max: Some(MAX_TITLE),
                            ..Field::new("name", "Group name")
                        })
                        (tick("open", "New phones may ask to join", group.about.is_open()?))
                        (button("Save", Weight::Held))
                    }))
                    p { "Titles, roles and invitations are on the " a href="/leaders" { "Leaders" } " page." }
                }))
                (island("Debug", html! {
                    dl.facts {
                        (fact("Version", VERSION))
                        (fact("Address", &group.settings.address.url))
                        (fact("Running for", length(visit.now() - group.started)))
                        (fact("System", format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)))
                        @if let Some(memory) = memory_in_use() { (fact("Memory in use", size(memory))) }
                        (fact("Data", data))
                        (fact("Phones", phones))
                    }
                    details {
                        summary { "Counters since it started" }
                        code.well { @if counted.is_empty() { "Nothing counted yet." } @else { (counted.join("\n")) } }
                    }
                    details {
                        summary { "Recent warnings (" (warnings.len()) ")" }
                        @if warnings.is_empty() { (muted("None.")) }
                        ul.history {
                            @for record in &warnings { li { (moment(record.time)) div { (record.words()) } } }
                        }
                    }
                    div.actions { (link("/server/log", "Download server log", Weight::Raised)) }
                    (muted("The log names nobody. It has IDs, counts and times, and never what a phone reported."))
                }))
            }
        },
    )
}

/// ", with 40.2 GB free", where the system says.
#[cfg(unix)]
fn space_left(folder: &Path) -> String {
    rustix::fs::statvfs(folder).map_or(String::new(), |disk| {
        format!(", with {} free", size(disk.f_bavail * disk.f_frsize))
    })
}

#[cfg(not(unix))]
fn space_left(_: &Path) -> String {
    String::new()
}

/// How much memory this program holds, where the system says (Linux).
fn memory_in_use() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|it| it.strip_prefix("VmRSS:"))?;
    let kb: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kb * 1024)
}

pub fn save(visit: &mut Visit) -> Result<Answer> {
    visit.group.db.tx(|_| {
        visit.group.about.set_name(visit.form("name"))?;
        visit.group.about.set_open(visit.has("open"))
    })?;
    visit.say("Saved.");
    Ok(Answer::Go("/server".into()))
}

pub fn log(_: &mut Visit) -> Result<Answer> {
    Ok(Answer::Download {
        name: "circle-server-log.txt".into(),
        text: logs::report("downloaded by an admin"),
    })
}
