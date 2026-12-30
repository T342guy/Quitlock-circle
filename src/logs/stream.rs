//! Streams the log to a tracemark-server, or any other that takes OTLP over
//! HTTP as JSON. It works on a thread of its own, never holds the server up,
//! and drops lines rather than wait.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tracing::Level;
use ureq::Agent;
use ureq::tls::TlsConfig;

use super::Record;
use crate::problem::{Problem, Result};
use crate::settings::{LogStream, VERSION};
use crate::store::tokens;

/// Lines that may wait while the other side is slow.
const WAITING: usize = 5000;
const MOST_AT_ONCE: usize = 500;
/// Lines are sent together this often.
const PAUSE: Duration = Duration::from_secs(1);
/// With nothing to send, a sign of life this often, so that the other side
/// can tell a quiet server from one that is gone.
const HEARTBEAT: Duration = Duration::from_secs(5);

enum Message {
    Line(Record),
    /// Send everything, say goodbye, and answer when done.
    Finish(SyncSender<()>),
}

#[derive(Default)]
struct Counts {
    sent: AtomicU64,
    failed: AtomicU64,
    dropped: AtomicU64,
}

pub struct Stream {
    queue: SyncSender<Message>,
    counts: Arc<Counts>,
}

impl Stream {
    pub fn to(to: &LogStream) -> Result<Stream> {
        let (queue, waiting) = sync_channel(WAITING);
        let counts = Arc::new(Counts::default());
        let sender = Sender {
            agent: agent(),
            address: format!("{}/v1/logs", to.address.trim_end_matches('/')),
            token: to.token.clone(),
            instance: hex::encode(tokens::random::<8>()),
            counts: counts.clone(),
        };
        thread::Builder::new()
            .name("log-stream".into())
            .spawn(move || sender.run(&waiting))
            .map_err(|_| {
                Problem::plain("The thread for CIRCLE_LOG_STREAM could not be started.")
            })?;
        Ok(Stream { queue, counts })
    }

    pub fn send(&self, record: Record) {
        if let Err(TrySendError::Full(_)) = self.queue.try_send(Message::Line(record)) {
            self.counts.dropped.fetch_add(1, Relaxed);
        }
    }

    pub fn finish(&self, patience: Duration) {
        let (done, wait) = sync_channel(1);
        if self.queue.try_send(Message::Finish(done)).is_ok() {
            let _ = wait.recv_timeout(patience);
        }
    }

    /// Without the address: a report gets shared, and that may hold a name.
    pub fn state(&self) -> String {
        let of = |count: &AtomicU64| count.load(Relaxed);
        format!(
            "{} requests sent, {} failed, {} lines dropped",
            of(&self.counts.sent),
            of(&self.counts.failed),
            of(&self.counts.dropped)
        )
    }
}

// Deprecated because ring has no post-quantum key exchange. The one with it
// needs CMake to build, and the log holds no secret to keep for decades.
#[allow(deprecated)]
fn agent() -> Agent {
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = TlsConfig::builder()
        .unversioned_rustls_crypto_provider(crypto)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(10)))
        // The token must not follow a redirect somewhere else.
        .max_redirects(0)
        .build()
        .new_agent()
}

/// The thread that does the sending.
struct Sender {
    agent: Agent,
    address: String,
    token: Option<String>,
    /// Tells two running copies of this server apart.
    instance: String,
    counts: Arc<Counts>,
}

impl Sender {
    fn run(&self, waiting: &Receiver<Message>) {
        let mut last_sent = Instant::now();
        loop {
            let (lines, finish) = gather(waiting);
            if !lines.is_empty() {
                last_sent = Instant::now();
                let counted = match self.post(&self.lines(&lines)) {
                    true => &self.counts.sent,
                    false => &self.counts.failed,
                };
                counted.fetch_add(1, Relaxed);
            }
            if finish.is_some() || last_sent.elapsed() >= HEARTBEAT {
                last_sent = Instant::now();
                self.post(&self.heartbeat(finish.is_some()));
            }
            if let Some(done) = finish {
                let _ = done.send(());
                return;
            }
        }
    }

    fn post(&self, body: &Value) -> bool {
        let mut request = self
            .agent
            .post(&self.address)
            .header("Content-Type", "application/json");
        if let Some(token) = &self.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        request
            .send(body.to_string())
            .is_ok_and(|answer| answer.status().is_success())
    }

    fn resource(&self, more: Vec<Value>) -> Value {
        let mut about = vec![
            attribute("service.name", json!({ "stringValue": "QuitLock Circle" })),
            attribute("service.version", json!({ "stringValue": VERSION })),
            attribute(
                "service.instance.id",
                json!({ "stringValue": self.instance }),
            ),
            attribute("os.name", json!({ "stringValue": std::env::consts::OS })),
        ];
        about.extend(more);
        json!({ "attributes": about })
    }

    fn lines(&self, lines: &[Record]) -> Value {
        // One scope for each module, in the order they first appear.
        let mut scopes: Vec<(&str, Vec<Value>)> = Vec::new();
        for line in lines {
            let place = scopes.iter().position(|(name, _)| *name == line.from);
            let place = place.unwrap_or_else(|| {
                scopes.push((&line.from, Vec::new()));
                scopes.len() - 1
            });
            scopes[place].1.push(log_record(line));
        }
        let scopes: Vec<Value> = scopes
            .into_iter()
            .map(|(name, records)| json!({ "scope": { "name": name }, "logRecords": records }))
            .collect();
        json!({ "resourceLogs": [{ "resource": self.resource(vec![]), "scopeLogs": scopes }] })
    }

    /// A request without lines, which every OTLP server takes. The names are
    /// the ones tracemark-server knows.
    fn heartbeat(&self, goodbye: bool) -> Value {
        let number = |n: u64| json!({ "intValue": n.to_string() });
        let count = |it: &AtomicU64| number(it.load(Relaxed));
        let about = vec![
            attribute("tracemark.heartbeat", json!({ "boolValue": true })),
            attribute(
                "tracemark.heartbeat.interval_ms",
                number(HEARTBEAT.as_millis() as u64),
            ),
            attribute("tracemark.dropped", count(&self.counts.dropped)),
            attribute("tracemark.failed_sends", count(&self.counts.failed)),
            attribute("tracemark.goodbye", json!({ "boolValue": goodbye })),
        ];
        json!({ "resourceLogs": [{ "resource": self.resource(about), "scopeLogs": [] }] })
    }
}

/// What came in within a pause, or as many lines as fit in one request.
fn gather(waiting: &Receiver<Message>) -> (Vec<Record>, Option<SyncSender<()>>) {
    let until = Instant::now() + PAUSE;
    let mut lines = Vec::new();
    while lines.len() < MOST_AT_ONCE {
        let left = until.saturating_duration_since(Instant::now());
        match waiting.recv_timeout(left) {
            Ok(Message::Line(line)) => lines.push(line),
            Ok(Message::Finish(done)) => return (lines, Some(done)),
            // The queue lives as long as the program, so it is never cut off.
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
        }
    }
    (lines, None)
}

fn attribute(key: &str, value: Value) -> Value {
    json!({ "key": key, "value": value })
}

fn log_record(line: &Record) -> Value {
    let time = (line.time * 1_000_000).to_string();
    let (number, name) = match line.level {
        Level::ERROR => (17, "ERROR"),
        Level::WARN => (13, "WARN"),
        Level::INFO => (9, "INFO"),
        Level::DEBUG => (5, "DEBUG"),
        _ => (1, "TRACE"),
    };
    let fields: Vec<Value> = line
        .fields
        .iter()
        .map(|(name, value)| attribute(name, json!({ "stringValue": value })))
        .collect();
    json!({
        "timeUnixNano": time,
        "observedTimeUnixNano": time,
        "severityNumber": number,
        "severityText": name,
        "body": { "stringValue": line.message },
        "attributes": fields,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// Takes one request and answers it. Returns its head and body.
    fn take(listener: &TcpListener) -> (String, Value) {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let mut head = String::new();
        while !head.ends_with("\r\n\r\n") {
            reader.read_line(&mut head).unwrap();
        }
        let length = head
            .lines()
            .find_map(|line| {
                line.to_lowercase()
                    .strip_prefix("content-length: ")?
                    .parse()
                    .ok()
            })
            .unwrap();
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
        reader.get_mut().write_all(answer).unwrap();
        (head, serde_json::from_slice(&body).unwrap())
    }

    #[test]
    fn lines_and_a_goodbye_arrive() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = LogStream {
            address: format!("http://{}/", listener.local_addr().unwrap()),
            token: Some("abc".into()),
        };
        let stream = Stream::to(&to).ok().unwrap();
        stream.send(Record {
            time: 1_800_000_000_123,
            level: Level::WARN,
            from: "phone_desk".into(),
            message: "message refused".into(),
            fields: vec![("code", "stale".into())],
        });
        let end = thread::spawn(move || {
            stream.finish(Duration::from_secs(5));
            stream
        });
        let (head, lines) = take(&listener);
        assert!(head.starts_with("POST /v1/logs HTTP/1.1"), "{head}");
        assert!(
            head.to_lowercase().contains("authorization: bearer abc"),
            "{head}"
        );
        let scope = &lines["resourceLogs"][0]["scopeLogs"][0];
        assert_eq!(scope["scope"]["name"], "phone_desk");
        let record = &scope["logRecords"][0];
        assert_eq!(record["timeUnixNano"], "1800000000123000000");
        assert_eq!(record["severityText"], "WARN");
        assert_eq!(record["body"]["stringValue"], "message refused");
        assert_eq!(record["attributes"][0]["key"], "code");
        let (_, goodbye) = take(&listener);
        let about = goodbye["resourceLogs"][0]["resource"]["attributes"].to_string();
        assert!(about.contains("tracemark.goodbye"), "{about}");
        let stream = end.join().unwrap();
        assert_eq!(stream.state(), "1 requests sent, 0 failed, 0 lines dropped");
    }
}
