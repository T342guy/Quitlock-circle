//! The pieces every page is built from. The look is QuitLock's (its
//! docs/src/dev/look.md); the shapes and colours are in assets/parts.css.

use maud::{Html, Output, ToHtml, html};
use quitlock_core::eventlog::duration;
use quitlock_core::inspect;

use super::visit::Visit;
use crate::store::{DAY, HOUR, MINUTE};

/// QuitLock's line icons (its desktop/gui/src/theme/icons.rs), on a 24-unit
/// grid, and a few drawn for this site in the same way.
#[derive(Clone, Copy)]
pub enum Icon {
    Lock,
    Unlock,
    Hourglass,
    Check,
    Phone,
    Settings,
    People,
    // This site's own.
    Ask,
    Person,
    Warning,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Icon::Lock => {
                "M7 11h10a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2zM8 11V7.5a4 4 0 0 1 8 0V11"
            }
            Icon::Unlock => {
                "M7 11h10a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2zM8 11V7.5a4 4 0 0 1 7.6-1.7"
            }
            Icon::Hourglass => {
                "M6 3h12M6 21h12M8 3v2.5a4 4 0 0 0 1.4 3L12 11l2.6-2.5A4 4 0 0 0 16 5.5V3M8 21v-2.5a4 4 0 0 1 1.4-3L12 13l2.6 2.5a4 4 0 0 1 1.4 3V21"
            }
            Icon::Check => "M5 12.5l4.5 4.5L19 7",
            Icon::Phone => {
                "M8 2.5h8a2 2 0 0 1 2 2v15a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2v-15a2 2 0 0 1 2-2zM11 18h2"
            }
            Icon::Settings => "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
            Icon::People => {
                "M9 4.5a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7zM2.5 20a6.5 6.5 0 0 1 13 0M16 4.7a3.5 3.5 0 0 1 0 6.6M18.5 14.4A6.5 6.5 0 0 1 21.5 20"
            }
            Icon::Ask => {
                "M9 4.5a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7zM2.5 20a6.5 6.5 0 0 1 13 0M19 7v6M16 10h6"
            }
            Icon::Person => "M12 4a4 4 0 1 0 0 8a4 4 0 1 0 0-8zM4.5 20.5a7.5 7.5 0 0 1 15 0",
            Icon::Warning => "M12 3.5L21.5 20h-19zM12 9.5v5M12 17.2v.1",
        }
    }
}

impl ToHtml for Icon {
    fn append_html_to(&self, output: &mut Output) {
        output.push(html! {
            svg.icon viewBox="0 0 24 24" aria-hidden="true" { path d=(self.path()); }
        });
    }
}

/// What a colour says. The words beside it always say it too.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Nothing in particular.
    Idle,
    /// Armed, done, in order.
    Held,
    /// A countdown, something to approve or answer.
    Waiting,
    /// Lowers protection, or something is wrong.
    Loosening,
}

impl Tone {
    pub fn class(self) -> &'static str {
        match self {
            Tone::Idle => "idle",
            Tone::Held => "held",
            Tone::Waiting => "waiting",
            Tone::Loosening => "loosening",
        }
    }
}

pub fn tag(text: impl ToHtml, tone: Tone) -> Html {
    html! { span.tag.(tone.class()) { (text) } }
}

/// What to know before going on, on a soft ground.
pub fn notice(tone: Tone, words: impl ToHtml) -> Html {
    let icon = match tone {
        Tone::Idle => Icon::Unlock,
        Tone::Held => Icon::Check,
        Tone::Waiting => Icon::Hourglass,
        Tone::Loosening => Icon::Warning,
    };
    html! {
        div.notice.(tone.class()) role=[(tone == Tone::Loosening).then_some("alert")] {
            (icon)
            p { (words) }
        }
    }
}

/// An island with a title.
pub fn island(title: impl ToHtml, content: Html) -> Html {
    html! {
        section.island {
            h2 { (title) }
            (content)
        }
    }
}

/// An island for something that waits, with an orange band that says so.
pub fn banded(band: &str, content: Html) -> Html {
    html! {
        section.island.banded {
            p.band { (Icon::Hourglass) (band) }
            (content)
        }
    }
}

/// Names and what they are, for `dl.facts`.
pub fn fact(name: &str, value: impl ToHtml) -> Html {
    html! { dt { (name) } dd { (value) } }
}

/// Short things, one a line, or "None".
pub fn lines<T: ToHtml>(items: impl IntoIterator<Item = T>) -> Html {
    let mut items = items.into_iter().peekable();
    html! {
        @if items.peek().is_none() { span.muted { "None" } }
        @for item in items { div { (item) } }
    }
}

pub fn muted(text: impl ToHtml) -> Html {
    html! { p.muted { (text) } }
}

/// A key's short form, as every QuitLock program shows it.
pub fn fingerprint(key: &[u8; 32]) -> Html {
    html! { code.fingerprint { (inspect::fingerprint(key)) } }
}

// Times. A page is written in UTC, and assets/circle.js turns it into the
// reader's own time.

/// "2026-12-24 14:03 UTC".
fn utc(ms: i64) -> String {
    inspect::format_time(ms.max(0) as u64)
}

/// The same for a browser to read.
fn machine_time(ms: i64) -> String {
    utc(ms).replacen(' ', "T", 1).replace(" UTC", "Z")
}

pub fn moment(ms: i64) -> Html {
    html! { time datetime=(machine_time(ms)) data-show="time" { (utc(ms)) } }
}

/// "3 min ago". The full time shows on hover.
pub fn ago(ms: i64, now: i64) -> Html {
    html! {
        time datetime=(machine_time(ms)) data-show="ago" title=(utc(ms)) { (ago_text(now - ms)) }
    }
}

/// Whole hours and days: "2 d ago" tells as much as "2 d 3 h ago" and reads
/// faster.
fn ago_text(passed: i64) -> String {
    match passed {
        ..MINUTE => "just now".into(),
        MINUTE..HOUR => format!("{} min ago", passed / MINUTE),
        _ if passed < 2 * DAY => format!("{} h ago", passed / HOUR),
        _ => format!("{} d ago", passed / DAY),
    }
}

/// "1 d 3 h", "40 s".
pub fn length(ms: i64) -> String {
    duration(ms.max(0) as u64)
}

// Forms.

/// A form that sends itself to `action`.
pub fn sends(action: &str, content: Html) -> Html {
    html! { form method="post" action=(action) accept-charset="utf-8" { (content) } }
}

/// One line of text to type. `Field::new` fills in the ordinary case.
pub struct Field<'f> {
    pub name: &'f str,
    pub label: &'f str,
    pub kind: &'f str,
    pub value: &'f str,
    pub hint: &'f str,
    /// What a password manager may fill in here.
    pub complete: &'f str,
    pub required: bool,
    pub max: Option<usize>,
}

impl<'f> Field<'f> {
    pub fn new(name: &'f str, label: &'f str) -> Field<'f> {
        Field {
            name,
            label,
            kind: "text",
            value: "",
            hint: "",
            complete: "off",
            required: true,
            max: None,
        }
    }

    /// `complete` is `current-password` or `new-password`.
    pub fn password(name: &'f str, label: &'f str, complete: &'f str) -> Field<'f> {
        Field {
            kind: "password",
            complete,
            ..Field::new(name, label)
        }
    }
}

impl ToHtml for Field<'_> {
    fn append_html_to(&self, output: &mut Output) {
        output.push(html! {
            (labelled(self.name, self.label, self.hint, html! {
                input id=(self.name) name=(self.name) type=(self.kind)
                    // A password is never sent back to the page.
                    value=[(self.kind != "password").then_some(self.value)]
                    required[self.required]
                    maxlength=[self.max]
                    autocomplete=(self.complete)
                    spellcheck=[(self.complete == "off").then_some("false")]
                    aria-describedby=[described(self.name, self.hint)];
            }))
        });
    }
}

/// Something to fill in, with its label above and its hint below.
pub fn labelled(id: &str, label: &str, hint: &str, control: Html) -> Html {
    html! {
        div.field {
            label for=(id) { (label) }
            (control)
            @if !hint.is_empty() { p.hint id={ (id) "-hint" } { (hint) } }
        }
    }
}

/// The `aria-describedby` that goes with [`labelled`].
pub fn described(id: &str, hint: &str) -> Option<String> {
    (!hint.is_empty()).then(|| format!("{id}-hint"))
}

pub fn hidden(name: &str, value: &str) -> Html {
    html! { input type="hidden" name=(name) value=(value); }
}

pub fn tick(name: &str, label: &str, on: bool) -> Html {
    html! {
        label.tick {
            input type="checkbox" name=(name) checked[on];
            span { (label) }
        }
    }
}

pub fn choice<'c>(
    name: &str,
    label: &str,
    chosen: &str,
    options: impl IntoIterator<Item = (&'c str, String)>,
) -> Html {
    labelled(
        name,
        label,
        "",
        html! {
            select id=(name) name=(name) {
                @for (value, words) in options {
                    option value=(value) selected[value == chosen] { (words) }
                }
            }
        },
    )
}

/// How a button looks, and what it is for (QuitLock's docs/src/dev/look.md, "Shapes").
#[derive(Clone, Copy)]
pub enum Weight {
    /// The main step, at most one on a page.
    Held,
    /// Everything else.
    Raised,
    /// A way out that lowers no protection, such as removing a phone.
    Plain,
}

impl Weight {
    fn class(self) -> &'static str {
        match self {
            Weight::Held => "held",
            Weight::Raised => "raised",
            Weight::Plain => "plain",
        }
    }
}

/// A button that sends its form.
pub fn button(text: impl ToHtml, weight: Weight) -> Html {
    html! { button.(weight.class()) type="submit" { (text) } }
}

/// A link that looks like a button.
pub fn link(to: &str, text: impl ToHtml, weight: Weight) -> Html {
    html! { a.button.(weight.class()) href=(to) { (text) } }
}

/// Asks for the password again, when it was last typed too long ago.
pub fn password_again(visit: &Visit) -> Html {
    if !visit.must_confirm() {
        return html! {};
    }
    html! {
        (for_whom(visit))
        (Field {
            hint: "Asked again before anything important.",
            ..Field::password("password", "Your password", "current-password")
        })
    }
}

/// Tells a password manager whose password a form asks for.
pub fn for_whom(visit: &Visit) -> Html {
    let name = visit.account.as_ref().map_or("", |me| &me.nickname);
    html! { input type="text" name="username" value=(name) autocomplete="username" readonly hidden; }
}

/// A form whose payload is signed by the leader's key in their browser when
/// it is sent (assets/circle.js). Without a script or the key, it sends
/// nothing.
pub fn signs(visit: &Visit, action: &str, payload: &[u8], content: Html) -> Html {
    let key = visit.account.as_ref().and_then(|me| me.public_key);
    html! {
        form.signs method="post" action=(action) data-key=(key.map(hex::encode).unwrap_or_default()) {
            (hidden("payload", &hex::encode(payload)))
            (hidden("signature", ""))
            (password_again(visit))
            (problem_line(None))
            (content)
        }
    }
}

/// Where a script says what is wrong.
pub fn problem_line(id: Option<&str>) -> Html {
    html! { p.problem id=[id] role="alert" hidden {} }
}

/// Said where a page needs the leader's key.
pub fn needs_script() -> Html {
    html! {
        noscript {
            (notice(Tone::Loosening, "Signing needs JavaScript. Your key stays in this browser, and a script signs with it."))
        }
    }
}

// A countdown.

/// The ring of QuitLock's apps: a rounded square whose outline fills from
/// the middle of the top as time passes. The script moves it once a second;
/// without one it stays as it was when the page was made.
pub fn ring(left: i64, total: i64, what: &str) -> Html {
    const OUTLINE: &str = "M118 10H166A60 60 0 0 1 226 70V166A60 60 0 0 1 166 226H70A60 60 0 0 1 10 166V70A60 60 0 0 1 70 10Z";
    let done = 1.0 - (left as f64 / total.max(1) as f64).clamp(0.0, 1.0);
    let said = format!("Counting down: {} left, then: {what}.", length(left));
    html! {
        div.ring role="img" aria-label=(said) data-left=(left) data-total=(total) {
            svg viewBox="0 0 236 236" aria-hidden="true" {
                path.track d=(OUTLINE);
                path.passed d=(OUTLINE) pathLength="1" stroke-dasharray=(format!("{done:.4} 1"));
            }
            div.inside aria-hidden="true" {
                span.word { "Counting down" }
                span.clock { (clock(left)) }
                span.what { (what) }
            }
        }
    }
}

/// "14:40:12": hours, minutes and seconds left.
fn clock(ms: i64) -> String {
    let s = (ms.max(0) + 999) / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
}

/// `text` with a capital at its start, for words made to stand in a sentence.
pub fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_people_say_them() {
        assert_eq!(ago_text(-5), "just now");
        assert_eq!(ago_text(3 * MINUTE), "3 min ago");
        assert_eq!(ago_text(47 * HOUR), "47 h ago");
        assert_eq!(ago_text(3 * DAY), "3 d ago");
        assert_eq!(clock(52_812_000), "14:40:12");
        assert_eq!(clock(-1), "00:00:00");
    }

    #[test]
    fn a_time_is_written_for_the_browser_too() {
        let html = moment(1_800_000_000_000).into_string();
        assert!(html.contains("datetime=\"2027-01-15T08:00Z\""), "{html}");
        assert!(html.contains("2027-01-15 08:00 UTC"), "{html}");
    }

    #[test]
    fn the_ring_shows_how_much_has_passed() {
        let html = ring(HOUR, 4 * HOUR, "removing QuitLock").into_string();
        assert!(html.contains("0.7500 1"), "{html}");
        assert!(
            html.contains("1 h left, then: removing QuitLock."),
            "{html}"
        );
    }
}
