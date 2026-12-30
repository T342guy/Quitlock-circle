//! The server's log (docs/debugging.md). Lines say what the server did: codes,
//! counts, durations and IDs. They never hold a nickname, a password, a
//! cookie, an invite or join code, a signature, or anything a phone reported.

mod crash;
mod stream;

use std::collections::VecDeque;
use std::fmt::{Debug, Write as _};
use std::io::Write as _;
use std::sync::OnceLock;
use std::time::Duration;

use parking_lot::Mutex;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::filter::{LevelFilter, filter_fn};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

use crate::group::now;
use crate::meters;
use crate::problem::{Problem, Result};
use crate::settings::{Env, Settings, VERSION};
use crate::times;

/// Fields whose value is never written. Nothing logs these; this is for the
/// line that one day does by mistake. It checks names only.
const REDACTED: [&str; 15] = [
    "password",
    "pin",
    "secret",
    "phrase",
    "token",
    "cookie",
    "session",
    "invite",
    "code_given",
    "join_code",
    "signature",
    "payload",
    "seed",
    "nickname",
    "alias",
];

/// How many lines are kept to download.
const KEPT: usize = 2000;

/// This program's own modules. Nothing else is logged: a library may write
/// what this server never would.
const OURS: &str = "quitlock_circle";

static LINES: Mutex<VecDeque<Record>> = Mutex::new(VecDeque::new());
static STREAM: OnceLock<stream::Stream> = OnceLock::new();

/// One line of the log.
#[derive(Clone)]
pub struct Record {
    pub time: i64,
    pub level: Level,
    /// The part of the program it comes from, such as `phone_desk`.
    pub from: String,
    pub message: String,
    pub fields: Vec<(&'static str, String)>,
}

impl Record {
    /// "WARN phone_desk: message refused code=stale phone=ab12".
    pub fn words(&self) -> String {
        let mut words = format!("{:5} {}: {}", self.level, self.from, self.message);
        for (name, value) in &self.fields {
            let _ = write!(words, " {name}={value}");
        }
        words
    }

    fn line(&self) -> String {
        format!("{} {}", times::exact(self.time), self.words())
    }
}

/// Reads the values of an event, as text on one line.
#[derive(Default)]
struct Reader {
    message: String,
    fields: Vec<(&'static str, String)>,
}

impl Reader {
    fn keep(&mut self, field: &Field, value: String) {
        let value = match REDACTED.contains(&field.name()) {
            true => "(left out)".into(),
            false => value.replace(char::is_control, " "),
        };
        match field.name() {
            "message" => self.message = value,
            name => self.fields.push((name, value)),
        }
    }
}

impl Visit for Reader {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.keep(field, value.into());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.keep(field, format!("{value:?}"));
    }
}

/// Writes each event to the console, keeps it, and streams it if that is on.
struct Keeper;

impl<S: Subscriber> Layer<S> for Keeper {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut read = Reader::default();
        event.record(&mut read);
        let target = event.metadata().target();
        let record = Record {
            time: now(),
            level: *event.metadata().level(),
            from: name_of(target).unwrap_or(target).into(),
            message: read.message,
            fields: read.fields,
        };
        // A console nobody reads any more is no reason to stop.
        let _ = writeln!(std::io::stdout().lock(), "{}", record.line());
        if let Some(stream) = STREAM.get() {
            stream.send(record.clone());
        }
        let mut lines = LINES.lock();
        if lines.len() == KEPT {
            lines.pop_front();
        }
        lines.push_back(record);
    }
}

/// The part of the program an event comes from, as it is written in the log.
/// None for a library's.
fn name_of(target: &str) -> Option<&str> {
    let within = target.strip_prefix(OURS)?;
    match within.is_empty() {
        true => Some("main"),
        false => within.strip_prefix("::")?.rsplit("::").next(),
    }
}

/// How much to log, in general and of parts with a level of their own.
struct Wanted {
    level: LevelFilter,
    of: Vec<(String, LevelFilter)>,
}

impl Wanted {
    fn takes(&self, target: &str, level: &Level) -> bool {
        let Some(name) = name_of(target) else {
            return false;
        };
        let own = self.of.iter().find(|(part, _)| part == name);
        *level <= own.map_or(self.level, |(_, level)| *level)
    }
}

/// What to log, from `CIRCLE_LOG`: a level, or one for each part, such as
/// `info,phone_desk=debug`.
fn wanted(typed: Option<String>) -> Result<Wanted> {
    let typed = typed.unwrap_or_else(|| "info".into());
    let refuse = || {
        Problem::Plain(format!(
            "CIRCLE_LOG is not a level, or a list such as info,phone_desk=debug: {typed}."
        ))
    };
    // Read as a level, nothing at all would mean only errors.
    let read = |level: &str| match level.is_empty() {
        true => Err(refuse()),
        false => level.parse().map_err(|_| refuse()),
    };
    let mut wanted = Wanted {
        level: LevelFilter::INFO,
        of: Vec::new(),
    };
    for part in typed.split(',').map(str::trim) {
        match part.split_once('=') {
            None => wanted.level = read(part)?,
            Some((name, level)) => wanted.of.push((name.trim().into(), read(level.trim())?)),
        }
    }
    Ok(wanted)
}

/// Starts logging for a running server.
pub fn install(settings: &Settings, env: Env) -> Result<()> {
    let wanted = wanted(env("LOG"))?;
    if let Some(to) = &settings.log_stream {
        let _ = STREAM.set(stream::Stream::to(to)?);
    }
    start(wanted);
    crash::write_dumps_in(settings.data.join("crashes"));
    Ok(())
}

/// Logs everything there is, for tests that read it.
#[doc(hidden)]
pub fn install_for_tests() {
    start(Wanted {
        level: LevelFilter::TRACE,
        of: Vec::new(),
    });
}

fn start(wanted: Wanted) {
    let filter = filter_fn(move |event| wanted.takes(event.target(), event.level()));
    let all = tracing_subscriber::registry().with(Keeper.with_filter(filter));
    // Only tests start it twice, and then the first one goes on.
    let _ = tracing::subscriber::set_global_default(all);
}

/// Sends what is still waiting to go, before the program ends.
pub fn finish() {
    if let Some(stream) = STREAM.get() {
        stream.finish(Duration::from_secs(5));
    }
}

/// The newest warnings and errors, newest first.
pub fn recent_warnings(most: usize) -> Vec<Record> {
    let lines = LINES.lock();
    let warnings = lines.iter().rev().filter(|it| it.level <= Level::WARN);
    warnings.take(most).cloned().collect()
}

/// What **Download server log** gives an admin, and what a crash leaves.
pub fn report(reason: &str) -> String {
    let mut text = format!(
        "QuitLock Circle {VERSION}, {reason}\n{} UTC, on {} {}\n",
        times::seconds(now()),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    if let Some(stream) = STREAM.get() {
        let _ = writeln!(text, "Log stream: {}", stream.state());
    }
    text += "\nCounted since it started:\n";
    for line in meters::snapshot() {
        text += &format!("  {line}\n");
    }
    // A crash may have happened while a line was being written.
    match LINES.try_lock_for(Duration::from_secs(1)) {
        Some(lines) => {
            let _ = writeln!(text, "\nThe last {} lines:", lines.len());
            for record in lines.iter() {
                text += &record.line();
                text.push('\n');
            }
        }
        None => text += "\nThe lines of the log could not be read.\n",
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing::{debug, error, info, warn};

    #[test]
    fn a_line_says_what_and_hides_what_it_must() {
        install_for_tests();
        warn!(phone = "ab12", count = 3, alias = "Sam", "a\nline");
        let lines: Vec<String> = LINES.lock().iter().map(Record::words).collect();
        let line = lines.iter().find(|it| it.contains("ab12")).unwrap();
        assert_eq!(
            line,
            "WARN  tests: a line phone=ab12 count=3 alias=(left out)"
        );
    }

    #[test]
    fn how_much_is_logged_can_be_set() {
        let wants = |typed: Option<&str>, module: &str, level: Level| {
            let target = format!("{OURS}::{module}");
            wanted(typed.map(String::from))
                .ok()
                .unwrap()
                .takes(&target, &level)
        };
        assert!(wants(None, "phone_desk", Level::INFO));
        assert!(!wants(None, "phone_desk", Level::DEBUG));
        assert!(wants(Some("debug"), "web::site", Level::DEBUG));
        let one = Some("warn, phone_desk=debug");
        assert!(wants(one, "phone_desk", Level::DEBUG));
        assert!(!wants(one, "web::site", Level::INFO));
        // By the name the log itself uses.
        assert!(wants(
            Some("warn,phones=trace"),
            "store::phones",
            Level::TRACE
        ));
        for bad in ["loud", "phone_desk=loud", ""] {
            assert!(wanted(Some(bad.into())).is_err(), "{bad}");
        }
    }

    #[test]
    fn other_programs_parts_are_not_logged() {
        let everything = wanted(Some("trace".into())).ok().unwrap();
        assert!(!everything.takes("hyper::proto", &Level::ERROR));
        assert!(!everything.takes("quitlock_core::session", &Level::ERROR));
        assert!(everything.takes(OURS, &Level::TRACE));
    }

    #[test]
    fn every_level_reads() {
        // Only that these compile and run with each kind of value.
        debug!(yes = true, "a");
        info!(half = 0.5, "b");
        error!(why = %"text", "c");
    }
}
