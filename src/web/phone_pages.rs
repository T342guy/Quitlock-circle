//! The phones: the list a leader starts from, and everything about one of
//! them.

use maud::{Html, html};
use quitlock_core::circle::{ItemKind, Step, VERSION as PROTOCOL};
use quitlock_core::eventlog::{self, Described, Entry};
use quitlock_core::session::explain;
use quitlock_core::status::{self, PhoneStatus, Waiting};
use quitlock_core::tally::{self, Who};

use super::account_pages::key_reminder;
use super::parts::{
    Icon, Tone, Weight, ago, banded, button, capital, fact, fingerprint, island, length, lines,
    link, moment, muted, notice, ring, sends, tag,
};
use super::shell::{Page, Tab, title};
use super::visit::{Answer, Visit};
use super::words;
use crate::leader_desk::waiting_payload;
use crate::problem::{Problem, Result};
use crate::store::{MINUTE, Phone, SentItem};

/// How a phone is doing, from its last report.
struct State {
    words: &'static str,
    means: &'static str,
    tone: Tone,
    icon: Icon,
}

fn state_of(phone: &Phone) -> State {
    let state = |words, means, tone, icon| State {
        words,
        means,
        tone,
        icon,
    };
    match phone.status().map(|status| status.state.as_str()) {
        None => state(
            "Not heard from yet",
            "It has joined, and sends its first report the next time it syncs.",
            Tone::Idle,
            Icon::Hourglass,
        ),
        Some("armed") => state(
            "Armed",
            "Protection is on. Loosening it needs approval and time.",
            Tone::Held,
            Icon::Lock,
        ),
        Some("unarmed") => state(
            "Not armed",
            "Set up, but protection is not on yet.",
            Tone::Idle,
            Icon::Unlock,
        ),
        Some(_) => state(
            "Not protected",
            "QuitLock is no longer in charge of this phone.",
            Tone::Loosening,
            Icon::Unlock,
        ),
    }
}

/// What stands out about a phone, for its row and the top of its page.
fn flags(visit: &Visit, phone: &Phone) -> Html {
    let Some(status) = phone.status() else {
        return html! {};
    };
    let problems = status.self_check.as_ref().is_some_and(|it| !it.is_empty());
    html! {
        @if status.pending.is_some() { (tag("Counting down", Tone::Waiting)) }
        @if status.waiting.is_some() { (tag("Waiting for approval", Tone::Waiting)) }
        @if problems { (tag("Self-check found something", Tone::Loosening)) }
        @if phone.chain_broken.is_some() { (tag("History has a gap", Tone::Loosening)) }
        @if visit.leads() && !phone.has_partner(visit.my_key()) { (tag("You are not a partner", Tone::Idle)) }
    }
}

pub fn list(visit: &mut Visit) -> Result<Answer> {
    let me = visit.me()?;
    let phones = visit.group.phones.members()?;
    let asking = visit.group.phones.asking()?.len();
    let mut mine = Vec::new();
    for phone in &phones {
        if visit.desk().can_approve(me, phone)? {
            mine.push(phone);
        }
    }
    Page::new("Phones", Tab::Phones).show(
        visit,
        html! {
            (key_reminder(me))
            @if asking > 0 {
                (notice(Tone::Waiting, html! {
                    (words::count(asking, "phone asks", "phones ask")) " to join. "
                    a href="/requests" { "See who" }
                }))
            }
            @if !mine.is_empty() {
                (banded("Waiting for you", html! {
                    ul.rows {
                        @for phone in mine {
                            li {
                                div {
                                    strong { (phone.alias) }
                                    div.muted { (waiting_words(phone)) }
                                }
                                (link(&format!("/phones/{}/waiting", phone.id), "Look and approve", Weight::Raised))
                            }
                        }
                    }
                }))
            }
            @if phones.is_empty() { (how_to_join(visit)) }
            ul.phones {
                @for phone in &phones {
                    @let state = state_of(phone);
                    li.island {
                        (square(&state))
                        div {
                            h2 { a href={ "/phones/" (phone.id) } { (phone.alias) } }
                            div.tags {
                                (tag(state.words, state.tone))
                                (flags(visit, phone))
                            }
                            p.muted { (phone.device.name()) " · heard from " (ago(phone.last_heard, visit.now())) }
                        }
                    }
                }
            }
        },
    )
}

fn how_to_join(visit: &Visit) -> Html {
    island(
        "No phones yet",
        html! {
            p { "A member joins from their own phone, and only from there:" }
            ol {
                li { "In QuitLock, they open Settings and tap Join a group." }
                li { "They type this address: " strong { (visit.group.settings.address.name) } }
                li { "Their request shows up here, and you accept it together." }
            }
            (muted("Join before arming if you can. On an armed phone, each leader after the first waits out the full delay."))
        },
    )
}

/// The state's icon on a square in its colour.
fn square(state: &State) -> Html {
    html! { span.square.(state.tone.class()) { (state.icon) } }
}

fn waiting_words(phone: &Phone) -> String {
    let waiting = phone.status().and_then(|status| status.waiting.as_ref());
    capital(status::waiting_kind_text(
        waiting.map_or("", |waiting| &waiting.kind),
    ))
}

pub fn one(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let at = format!("/phones/{}", phone.id);
    let leads = visit.leads();
    let state = state_of(&phone);
    let has_config = phone
        .report
        .as_ref()
        .is_some_and(|it| it.overview.config.is_some());
    let can_ask = leads && visit.my_key().is_some() && !phone.has_partner(visit.my_key());
    let page = Page {
        heading: false,
        ..Page::new(&phone.alias, Tab::Phones)
    };
    page.show(
        visit,
        html! {
            section.island.state {
                (square(&state))
                div {
                    h1 { (phone.alias) }
                    p.big.(state.tone.class()) { (state.words) }
                    p { (state.means) }
                    div.tags { (flags(visit, &phone)) }
                    div.actions {
                        @if has_config { (link(&format!("{at}/suggest"), "Suggest a change", Weight::Raised)) }
                        @if can_ask { (link(&format!("{at}/partner"), "Become a partner", Weight::Raised)) }
                        @if leads { (link(&format!("{at}/ask-log"), "Ask for an app log", Weight::Raised)) }
                    }
                }
            }
            div.islands {
                (counting_down(visit, &phone)?)
                (waiting(visit, &phone)?)
                (who(visit, &phone)?)
                (device(&phone))
                (protection(&phone))
                (activity(visit, &phone)?)
                (debug(visit, &phone)?)
                @if leads {
                    (island("Remove this phone", html! {
                        p { "This deletes everything the phone of " (phone.alias) " has sent, and their account here. The phone keeps its protection, and its partners." }
                        div.actions { (link(&format!("{at}/remove"), "Remove from the group", Weight::Plain)) }
                    }))
                } @else {
                    (island("Leave the group", html! {
                        p { "Leave from your phone, in QuitLock's group screen. It works at once, needs nobody's approval, and deletes everything held here about your phone." }
                    }))
                }
            }
        },
    )
}

fn counting_down(visit: &Visit, phone: &Phone) -> Result<Html> {
    let Some(pending) = phone.status().and_then(|status| status.pending.as_ref()) else {
        return Ok(html! {});
    };
    // The phone counts by its own clock, which may be off.
    let ends = pending
        .deadline
        .map(|deadline| deadline as i64 - phone.clock_ahead)
        .or_else(|| Some(phone.last_heard + pending.remaining_ms? as i64));
    let left = ends.unwrap_or_default() - visit.now();
    let what = eventlog::pending_kind(&pending.kind);
    // How long it runs in all is in the history, where it started.
    let history = described(&visit.group.phones.history(&phone.id, i64::MAX, 500)?);
    let total = status::countdown_total(&history, left.max(0) as u64) as i64;
    Ok(banded(
        "Counting down",
        html! {
            @if left > 0 {
                (ring(left, total, what))
            } @else {
                p { strong { (capital(what)) } }
                p { "Its time is up, and the phone has not been heard from since." }
            }
            (muted("Only the phone can cancel it."))
        },
    ))
}

fn waiting(visit: &Visit, phone: &Phone) -> Result<Html> {
    let Some(waiting) = phone.status().and_then(|status| status.waiting.as_ref()) else {
        return Ok(html! {});
    };
    let me = visit.me()?;
    let can_approve = me.role.leads() && visit.desk().can_approve(me, phone)?;
    let look = match can_approve {
        true => "Look and approve",
        false => "Look at it",
    };
    Ok(banded(
        "Waiting for approval",
        html! {
            h2 { (waiting_words(phone)) }
            (approvals(visit, phone, waiting)?)
            @if phone.waiting.is_some() {
                div.actions { (link(&format!("/phones/{}/waiting", phone.id), look, Weight::Raised)) }
            }
        },
    ))
}

/// How many have approved, of how many it takes, and who. Counted as the
/// phone counts it.
pub fn approvals(visit: &Visit, phone: &Phone, waiting: &Waiting) -> Result<Html> {
    let tally = tally::tally(waiting, phone.partner_keys());
    let payload = waiting_payload(phone);
    let mut marks = Vec::new();
    for mark in &tally.marks {
        // Signed on this site, and not collected by the phone yet.
        let here = match (&mark.who, &payload) {
            (Who::Partner(Some(key)), Some(payload)) => {
                visit.group.mailbox.has_signed(&phone.id, payload, key)?
            }
            _ => false,
        };
        let who = match &mark.who {
            Who::Owner => html! { (phone.alias) " (owner)" },
            Who::Partner(Some(key)) => person(visit, key)?,
            Who::Partner(None) => html! { "The partner" },
        };
        let (icon, words) = match (mark.approved, here) {
            (true, _) => (Some(Icon::Check), "Approved"),
            // Not in the count above before the phone has it.
            (_, true) => (
                Some(Icon::Hourglass),
                "Approved here. The phone collects it at its next sync",
            ),
            _ => (None, "Has not approved"),
        };
        marks.push((mark.approved, icon, who, words));
    }
    Ok(html! {
        p.count-line { (tally.count_text()) }
        ul.approvals {
            @for (approved, icon, who, words) in marks {
                li {
                    span.mark.approved[approved] { @if let Some(icon) = icon { (icon) } }
                    div { (who) div.muted { (words) } }
                }
            }
        }
    })
}

fn who(visit: &Visit, phone: &Phone) -> Result<Html> {
    let settings = &visit.group.settings;
    let partners: Vec<Html> = phone
        .partner_keys()
        .iter()
        .map(|key| person(visit, key))
        .collect::<Result<_>>()?;
    Ok(island(
        "Who",
        html! {
            dl.facts {
                (fact("Alias", &phone.alias))
                (fact("Group", format!("{} ({})", visit.group.about.name()?, settings.address.name)))
                @if let Some(joined) = phone.joined { (fact("Joined", moment(joined))) }
                (fact("Last heard from", ago(phone.last_heard, visit.now())))
                (fact("Partners on this phone", html! {
                    @if partners.is_empty() { span.muted { "None yet" } }
                    @for partner in &partners { (partner) }
                }))
            }
        },
    ))
}

/// Whose key this is, with its fingerprint. A key nobody here has is shown as
/// just that.
pub fn person(visit: &Visit, key: &[u8; 32]) -> Result<Html> {
    let leaders = visit.group.accounts.leaders()?;
    let name = leaders
        .iter()
        .find(|leader| leader.public_key.as_ref() == Some(key))
        .map_or("Someone outside this group".into(), |leader| {
            leader.full_name()
        });
    Ok(html! {
        div.person {
            span { (name) }
            (fingerprint(key))
        }
    })
}

fn device(phone: &Phone) -> Html {
    let device = &phone.device;
    island(
        "Phone",
        html! {
            dl.facts {
                (fact("Model", device.name()))
                @if !device.system.is_empty() { (fact("System", &device.system)) }
                @for (name, value) in &device.details { (fact(&capital(name), value)) }
                @if let Some(report) = &phone.report {
                    @let overview = &report.overview;
                    (fact("QuitLock", match overview.build.as_str() {
                        "release" => overview.app_version.clone(),
                        build => format!("{} ({build} build)", overview.app_version),
                    }))
                }
            }
        },
    )
}

fn protection(phone: &Phone) -> Html {
    let Some(report) = &phone.report else {
        return island("Protection", muted("Nothing reported yet."));
    };
    let status = &report.status;
    island(
        "Protection",
        html! {
            dl.facts {
                (fact("Approval", match status.partner_keys.len() {
                    0 => "Solo: the owner alone".into(),
                    n => format!("With {}", words::count(n, "partner", "partners")),
                }))
                @if let Some(rule) = &status.rule { (fact("Partners' rule", lines(words::rule(rule)))) }
                @if let Some(problems) = &status.self_check {
                    (fact("Self-check", match problems.is_empty() {
                        true => html! { "All protections in place" },
                        false => lines(problems),
                    }))
                }
                @if status.dns_fallback_in_use {
                    (fact("DNS now", "On the fallback filter: the first one did not answer"))
                }
                @match (&report.config, &status.delay_tier) {
                    (Some(config), _) => {
                        @for (name, values) in words::settings(config) { (fact(name, lines(values))) }
                    }
                    (None, Some(tier)) => (fact("Delay", words::delay(tier))),
                    (None, None) => {}
                }
                @if !status.suspended.is_empty() { (fact("Suspended apps", lines(suspended(status)))) }
            }
            (muted("As the phone last reported it."))
        },
    )
}

/// "Game (com.example.game): on the blocklist", for each app.
fn suspended(status: &PhoneStatus) -> impl Iterator<Item = String> {
    status.suspended.iter().map(|app| match app.name() {
        name if name == app.package => format!("{name}: {}", app.why()),
        name => format!("{name} ({}): {}", app.package, app.why()),
    })
}

fn activity(visit: &Visit, phone: &Phone) -> Result<Html> {
    let sent = visit.group.mailbox.recent(&phone.id)?;
    let items: Vec<Html> = sent
        .iter()
        .map(|sent| item(visit, phone, sent))
        .collect::<Result<_>>()?;
    let entries = visit.group.phones.history(&phone.id, i64::MAX, 10)?;
    Ok(island(
        "Activity",
        html! {
            @if !items.is_empty() {
                h3 { "Sent to this phone" }
                ul.rows { @for item in &items { li { (item) } } }
            }
            h3 { "History" }
            @if entries.is_empty() {
                (muted("Nothing yet."))
            } @else {
                (history_rows(&entries))
                div.actions { (link(&format!("/phones/{}/history", phone.id), "The whole history", Weight::Raised)) }
            }
        },
    ))
}

/// Something sent to the phone, and what became of it.
fn item(visit: &Visit, phone: &Phone, sent: &SentItem) -> Result<Html> {
    let me = visit.me()?;
    let from = match &sent.item.from {
        Some(id) => visit.group.accounts.find(id)?,
        None => None,
    };
    let sender = match &from {
        _ if sent.by_member => &phone.alias,
        Some(leader) => &leader.nickname,
        None => "Someone who has left",
    };
    let what = match sent.item.kind {
        ItemKind::AddLeader => "asks to be a partner",
        ItemKind::Suggestion => "suggests a change",
        ItemKind::LogRequest => "asks for the app log",
    };
    let is_open = sent.step.is_none() && sent.expires > visit.now();
    let outcome = match sent.step {
        Some(Step::Accepted) => tag("Accepted", Tone::Held),
        Some(Step::Declined) => tag("Declined", Tone::Idle),
        Some(Step::Failed) => tag(
            format!("Did not work: {}", explain(&sent.code)),
            Tone::Loosening,
        ),
        None if is_open => tag("Not answered yet", Tone::Waiting),
        None => tag("Expired", Tone::Idle),
    };
    let own = sent.item.from.as_ref() == Some(&me.id)
        || (sent.by_member && phone.account.as_ref() == Some(&me.id));
    Ok(html! {
        div {
            div {
                (sender) " " (what)
                @if !sent.item.note.is_empty() { ": “" (sent.item.note) "”" }
            }
            div.tags { (outcome) }
            div.muted { (ago(sent.answered.unwrap_or(sent.created), visit.now())) }
        }
        @if is_open && (own || visit.is_admin()) {
            (sends(&format!("/phones/{}/items/{}/take-back", phone.id, sent.item.id), button("Take back", Weight::Raised)))
        }
    })
}

/// Entries in words, oldest first, from the store's newest first. A new
/// config is compared with the one before it.
fn described(newest_first: &[Entry]) -> Vec<Described> {
    let oldest_first: Vec<Entry> = newest_first.iter().rev().cloned().collect();
    eventlog::describe_all(&oldest_first)
}

fn history_rows(newest_first: &[Entry]) -> Html {
    html! {
        ul.history {
            @for entry in described(newest_first).iter().rev() {
                li.(tone_of(entry).class()) {
                    (moment(entry.entry.time_ms as i64))
                    div {
                        (entry.text)
                        @for detail in &entry.details { div.muted { (detail) } }
                    }
                }
            }
        }
    }
}

fn tone_of(entry: &Described) -> Tone {
    match entry.tone {
        eventlog::Tone::Plain => Tone::Idle,
        eventlog::Tone::Good => Tone::Held,
        eventlog::Tone::Notice => Tone::Waiting,
        eventlog::Tone::Alert => Tone::Loosening,
    }
}

fn debug(visit: &Visit, phone: &Phone) -> Result<Html> {
    let overview = phone.report.as_ref().map(|report| &report.overview);
    let logs = visit.group.phones.logs(&phone.id)?;
    let off = phone.clock_ahead;
    let clock = match overview {
        None => "Not known yet".into(),
        Some(_) if off.abs() < MINUTE => "Right".into(),
        Some(_) if off > 0 => format!("{} ahead", length(off)),
        Some(_) => format!("{} behind", length(-off)),
    };
    let raw = match overview {
        Some(overview) => String::from_utf8_lossy(&overview.status.encode()?).into_owned(),
        None => String::new(),
    };
    Ok(island(
        "Debug",
        html! {
            dl.facts {
                (fact("Last sync", ago(phone.last_heard, visit.now())))
                (fact("Last error", overview.and_then(|it| it.last_error.as_deref()).unwrap_or("None")))
                (fact("Clock", clock))
                (fact("History", match phone.chain_broken {
                    Some(entry) => format!("Entry {entry} does not follow on from the one before"),
                    None => "Every entry follows on from the one before".into(),
                }))
                (fact("Group protocol", format!("Version {PROTOCOL}")))
                (fact("Device ID", html! { code { (hex::encode(phone.device_id)) } }))
                (fact("Phone's ID in the server log", html! { code { (phone.id) } }))
                (fact("App logs", html! {
                    @if logs.is_empty() { span.muted { "None sent" } }
                    @for log in &logs {
                        div {
                            a href={ "/phones/" (phone.id) "/logs/" (log.id) } { (moment(log.received)) }
                            " · " (words::size(log.size as u64))
                        }
                    }
                }))
            }
            @if overview.is_some() {
                details {
                    summary { "Status as the phone sent it" }
                    code.well { (raw) }
                }
            }
        },
    ))
}

const PER_PAGE: i64 = 100;

pub fn history(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let before = visit.asked.query.get("before");
    let before = before.and_then(|it| it.parse().ok()).unwrap_or(i64::MAX);
    let entries = visit.group.phones.history(&phone.id, before, PER_PAGE)?;
    let at = format!("/phones/{}", phone.id);
    let last = entries.last().map_or(0, |entry| entry.index);
    let page = Page {
        heading: false,
        ..Page::new("History", Tab::Phones)
    };
    page.show(
        visit,
        html! {
            (title(format!("History of {}", phone.alias), html! {
                div.actions {
                    (link(&at, format!("Back to {}", phone.alias), Weight::Raised))
                    (link(&format!("{at}/history.jsonl"), "Download", Weight::Raised))
                }
            }))
            @if let Some(entry) = phone.chain_broken {
                (notice(Tone::Loosening, format!("Entry {entry} does not follow on from the one before. Entries may be missing, or the phone's storage was damaged.")))
            }
            section.island {
                @if entries.is_empty() { (muted("Nothing more.")) } @else { (history_rows(&entries)) }
                @if entries.len() as i64 == PER_PAGE && last > 0 {
                    div.actions { (link(&format!("{at}/history?before={last}"), "Older", Weight::Raised)) }
                }
                p.muted {
                    "The server keeps the newest 5000 entries, as the phone does. "
                    code { "quitlock log verify" }
                    " can check a download."
                }
            }
        },
    )
}

pub fn history_file(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    Ok(Answer::Download {
        name: format!("history-{}.jsonl", phone.id),
        text: visit.group.phones.history_file(&phone.id)?,
    })
}

pub fn app_log(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let log = visit.path("log")?;
    let text = visit.group.phones.log(&phone.id, log)?;
    Ok(Answer::Download {
        name: format!("app-log-{}-{log}.txt", phone.id),
        text: text.ok_or(Problem::NotFound)?,
    })
}
