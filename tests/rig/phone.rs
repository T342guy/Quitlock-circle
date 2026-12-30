//! A phone that speaks the protocol and nothing more. What a real one allows
//! is for QuitLock's rules to say: tests/real_phone.rs has those. This one
//! does what it is told, so that a test can put it in any state.

use std::sync::Arc;

use ed25519_dalek::SigningKey;
use quitlock_circle::group::Group;
use quitlock_circle::store::tokens::{random, sha256};
use quitlock_core::bundle::{self, Body, Envelope, KEY_ID_LEN, ParsedPayload};
use quitlock_core::circle::{Device, Item, ItemKind, Leader, Reply, VERSION, sign};
use quitlock_core::cjson::Value;
use quitlock_core::config::Config;

use super::TestClock;

pub struct TestPhone {
    pub name: String,
    pub device_id: [u8; 16],
    link: SigningKey,
    group: Arc<Group>,
    clock: TestClock,
    pub armed: bool,
    pub config: Config,
    pub partners: Vec<[u8; 32]>,
    /// The change waiting for approval, with the signatures it has.
    pub waiting: Option<Envelope>,
    /// What is counting down, and when it ends.
    pub countdown: Option<(String, i64)>,
    /// Package and reason.
    pub suspended: Vec<(&'static str, &'static str)>,
    pub history: Vec<String>,
    /// How much of the history the server has.
    server_has: usize,
    pub inbox: Vec<Item>,
    pub leaders: Vec<Leader>,
    answers: Vec<Value>,
}

const DAY: i64 = 24 * 60 * 60 * 1000;

impl TestPhone {
    pub fn new(name: &str, group: Arc<Group>, clock: TestClock) -> TestPhone {
        let mut phone = TestPhone {
            name: name.into(),
            device_id: random(),
            link: SigningKey::from_bytes(&random()),
            group,
            clock,
            armed: false,
            config: Config::default_config(),
            partners: Vec::new(),
            waiting: None,
            countdown: None,
            suspended: Vec::new(),
            history: Vec::new(),
            server_has: 0,
            inbox: Vec::new(),
            leaders: Vec::new(),
            answers: Vec::new(),
        };
        phone.write("group", [("step", text("joined"))]);
        phone
    }

    pub fn link_key(&self) -> [u8; 32] {
        self.link.verifying_key().to_bytes()
    }

    /// A phone whose link was lost makes a new one to join again.
    pub fn lose_link(&mut self) {
        self.link = SigningKey::from_bytes(&random());
        self.inbox.clear();
        self.server_has = 0;
    }

    /// Adds an entry to the history, chained to the one before it.
    pub fn write<const N: usize>(&mut self, kind: &str, data: [(&str, Value); N]) {
        let before = self.history.last();
        let prev = before.map_or([0; 32], |line| sha256(line.as_bytes()));
        let entry = Value::object([
            ("i", Value::Int(self.history.len() as u64)),
            ("t", Value::Int(self.clock.now() as u64)),
            ("kind", text(kind)),
            ("data", Value::object(data)),
            ("prev", text(&hex::encode(prev))),
        ]);
        self.history
            .push(String::from_utf8(entry.encode().unwrap()).unwrap());
    }

    pub fn arm(&mut self) {
        self.armed = true;
        self.write(
            "arm",
            [
                ("dns_host", text(&self.config.dns_host.clone())),
                ("delay_tier", text(self.config.tier_name())),
            ],
        );
    }

    /// Starts a change that needs a partner, as from the phone's own screen.
    pub fn start(&mut self, kind: &str, body: Value) {
        self.clock.skip(1);
        let payload = self.payload(kind, body, self.clock.now());
        self.waiting = Some(Envelope::new(payload));
        self.write(
            "approval",
            [("step", text("started")), ("type", text(kind))],
        );
    }

    pub fn ask_to_exit(&mut self) {
        self.start("exit", Value::object::<String>([]));
    }

    pub fn payload(&self, kind: &str, body: Value, seq: i64) -> Vec<u8> {
        let payload = Value::object([
            ("v", Value::Int(1)),
            ("type", text(kind)),
            ("device_id", text(&hex::encode(self.device_id))),
            ("seq", Value::Int(seq as u64)),
            ("expires", Value::Int((seq + 7 * DAY) as u64)),
            ("body", body),
        ]);
        payload.encode().unwrap()
    }

    // Talking to the server.

    /// A signed message, ready to send.
    pub fn message(&self, op: &str, body: Value) -> Vec<u8> {
        let server = &self.group.settings.address.name;
        self.message_to(server, op, body, self.clock.now())
    }

    pub fn message_to(&self, server: &str, op: &str, body: Value, seq: i64) -> Vec<u8> {
        let request = Value::object([
            ("v", Value::Int(VERSION)),
            ("server", text(server)),
            ("device_id", text(&hex::encode(self.device_id))),
            ("seq", Value::Int(seq as u64)),
            ("op", text(op)),
            ("body", body),
        ]);
        sign(&self.link, &request.encode().unwrap())
    }

    fn send(&self, op: &str, body: Value) -> Reply {
        self.clock.skip(1);
        let message = self.message(op, body);
        let reply = self.group.answer_phone(&message, "10.0.0.1").unwrap();
        reply.expect("the server could not read the message")
    }

    pub fn join(&mut self) -> Reply {
        self.join_as(&self.name.clone())
    }

    pub fn join_as(&self, alias: &str) -> Reply {
        let body = [("alias", text(alias)), ("device", self.device().to_value())];
        self.send("join", Value::object(body))
    }

    pub fn send_log(&self) -> Reply {
        let lines = Value::strings(["a line of the app's log"]);
        self.send("send_log", Value::object([("lines", lines)]))
    }

    pub fn sign_in_code(&self) -> String {
        match self.send("sign_in_code", Value::object::<String>([])) {
            Reply::SignInCode { code, .. } => code,
            other => panic!("no code: {other:?}"),
        }
    }

    pub fn leave(&self) -> Reply {
        self.send("leave", Value::object::<String>([]))
    }

    /// Reports how the phone is, and takes in what the group sent.
    pub fn sync(&mut self) -> Reply {
        let mut body = self.sync_body();
        if let Value::Object(fields) = &mut body {
            let news = self.history[self.server_has.min(self.history.len())..].iter();
            fields.insert("history".into(), Value::strings(news.cloned()));
        }
        let reply = self.send("sync", body);
        let Reply::Synced {
            leaders,
            items,
            signatures,
            history_from,
            ..
        } = &reply
        else {
            return reply;
        };
        self.answers.clear();
        self.server_has = *history_from as usize;
        self.leaders = leaders.clone();
        self.inbox = items.clone();
        if let Some(signatures) = signatures {
            self.collect(&envelope(signatures));
        }
        reply
    }

    /// The body of a sync that brings no history.
    pub fn sync_body(&self) -> Value {
        let mut body = vec![
            ("overview", self.overview()),
            ("history", Value::Array(Vec::new())),
            ("answers", Value::Array(self.answers.clone())),
            ("now", Value::Int(self.clock.now() as u64)),
        ];
        if let Some(waiting) = &self.waiting {
            body.push(("waiting", text(&hex::encode(waiting.encode()))));
        }
        Value::object(body)
    }

    /// The leaders' signatures arrived. They count here only over the change
    /// that waits, and only from a partner.
    fn collect(&mut self, sent: &Envelope) {
        let Some(waiting) = &mut self.waiting else {
            panic!("signatures came for nothing");
        };
        assert_eq!(
            sent.payload, waiting.payload,
            "signatures over something else"
        );
        for signature in &sent.signatures {
            let partner = self
                .partners
                .iter()
                .any(|key| bundle::signature_is_valid(&waiting.payload, key, signature));
            assert!(partner, "a signature by nobody the phone knows");
            waiting.signatures.push(signature.clone());
        }
        let kind = kind_of(&waiting.payload);
        self.waiting = None;
        self.start_countdown(&kind);
    }

    fn start_countdown(&mut self, kind: &str) {
        self.countdown = Some((kind.into(), self.clock.now() + DAY));
        self.write(
            "pending_start",
            [("kind", text(kind)), ("delay_ms", Value::Int(DAY as u64))],
        );
    }

    /// The member accepts everything in the inbox.
    pub fn accept_all(&mut self) {
        for item in std::mem::take(&mut self.inbox) {
            self.clock.skip(1);
            let effect = self.accept(&item);
            self.answer(&item, "accepted", effect);
        }
    }

    fn accept(&mut self, item: &Item) -> &'static str {
        let Some(sent) = &item.bundle else {
            assert_eq!(item.kind, ItemKind::LogRequest);
            self.send_log();
            return "";
        };
        let sent = envelope(sent);
        match parsed(&sent.payload).body {
            Body::KeyAdd { public_key, .. } if self.partners.is_empty() => {
                self.partners.push(public_key);
                "immediate"
            }
            _ if sent.signatures.is_empty() => {
                self.waiting = Some(sent);
                "waiting"
            }
            _ => {
                self.start_countdown(&kind_of(&sent.payload));
                "delayed"
            }
        }
    }

    pub fn decline_all(&mut self) {
        for item in std::mem::take(&mut self.inbox) {
            self.answer(&item, "declined", "");
        }
    }

    fn answer(&mut self, item: &Item, step: &str, code: &str) {
        self.answers.push(Value::object([
            ("item", text(&item.id)),
            ("step", text(step)),
            ("code", text(code)),
        ]));
        self.write(
            "group",
            [("step", text(step)), ("item", text(item.kind.as_str()))],
        );
    }

    // What it reports.

    fn device(&self) -> Device {
        Device {
            maker: "Test".into(),
            model: "Phone".into(),
            system: "No Android".into(),
            details: vec![("battery".into(), "80 %".into())],
        }
    }

    fn overview(&self) -> Value {
        Value::object([
            ("app_version", text("1.0.0-test")),
            ("build", text("release")),
            ("device", self.device().to_value()),
            ("config", self.config.to_value()),
            ("status", self.status()),
        ])
    }

    fn status(&self) -> Value {
        let keys = |keys: &[[u8; 32]]| Value::strings(keys.iter().map(hex::encode));
        let mut status = vec![
            ("state", text(if self.armed { "armed" } else { "unarmed" })),
            (
                "mode",
                text(if self.partners.is_empty() {
                    "solo"
                } else {
                    "partner"
                }),
            ),
            ("partner_keys", keys(&self.partners)),
            ("self_check", Value::Array(Vec::new())),
            ("delay_tier", text(self.config.tier_name())),
        ];
        if let Some((kind, ends)) = &self.countdown {
            let left = (ends - self.clock.now()).max(0) as u64;
            let pending = [
                ("kind", text(kind)),
                ("remaining_ms", Value::Int(left)),
                ("deadline", Value::Int(*ends as u64)),
            ];
            status.push(("pending", Value::object(pending)));
        }
        if let Some(waiting) = &self.waiting {
            let by_owner = Value::strings(["owner"]);
            let approved: Vec<[u8; KEY_ID_LEN]> =
                waiting.signatures.iter().map(|it| it.key_id).collect();
            assert!(approved.is_empty(), "with an approval it would not wait");
            let body = [
                ("type", text(&kind_of(&waiting.payload))),
                ("approved", by_owner),
                ("needs", Value::strings(["partner"])),
                ("partners_needed", Value::Int(1)),
                ("expires", Value::Int(parsed(&waiting.payload).expires)),
            ];
            status.push(("waiting", Value::object(body)));
        }
        if !self.suspended.is_empty() {
            let apps = self.suspended.iter().map(|(package, reason)| {
                Value::object([("package", text(package)), ("reason", text(reason))])
            });
            status.push(("suspended", Value::Array(apps.collect())));
        }
        Value::object(status)
    }
}

pub fn text(text: &str) -> Value {
    Value::string(text)
}

/// The one envelope in `bytes`, with nothing after it.
pub fn envelope(bytes: &[u8]) -> Envelope {
    let (envelope, rest) = Envelope::decode(bytes).unwrap();
    assert!(rest.is_empty());
    envelope
}

fn parsed(payload: &[u8]) -> ParsedPayload {
    bundle::parse_payload(payload).unwrap()
}

fn kind_of(payload: &[u8]) -> String {
    parsed(payload).body.bundle_type().as_str().into()
}
