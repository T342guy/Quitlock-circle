//! The whole way: a leader, the server over HTTP, and the phone's side as
//! QuitLock's app has it, with its real rules. The phone is QuitLock's
//! simulated one (its android/simphone), which needs Java, so these run only
//! when asked for (docs/development.md, "Tests"):
//!
//!   CIRCLE_SIMPHONE=…/simphone/bin/simphone cargo test --test real_phone -- --ignored

mod rig;

use std::io::{BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use quitlock_circle::store::Phone;
use quitlock_core::circle::Role;
use quitlock_core::inspect::fingerprint;
use rig::web::WebRig;
use rig::{TestClock, TestLeader, with_delay};

struct RealPhone {
    program: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
}

impl RealPhone {
    fn start(address: &str, name: &str) -> RealPhone {
        let path = std::env::var("CIRCLE_SIMPHONE")
            .expect("set CIRCLE_SIMPHONE to QuitLock's simulated phone (docs/development.md)");
        let mut program = Command::new(path)
            .args([address, name])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut phone = RealPhone {
            to: program.stdin.take().unwrap(),
            from: BufReader::new(program.stdout.take().unwrap()),
            program,
        };
        phone.answer();
        phone
    }

    /// Everything up to the next prompt.
    fn answer(&mut self) -> String {
        let mut said = Vec::new();
        let mut byte = [0];
        while !said.ends_with(b"> ") {
            self.from.read_exact(&mut byte).expect("the phone stopped");
            said.push(byte[0]);
        }
        String::from_utf8_lossy(&said[..said.len() - 2])
            .trim()
            .into()
    }

    fn run(&mut self, command: &str) -> String {
        writeln!(self.to, "{command}").unwrap();
        self.answer()
    }

    /// Runs `command`, which must say `expected`.
    #[track_caller]
    fn must(&mut self, command: &str, expected: &str) {
        let said = self.run(command);
        assert!(
            said.contains(expected),
            "{command}: no “{expected}” in: {said}"
        );
    }
}

impl Drop for RealPhone {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

struct Whole {
    web: WebRig,
    dana: TestLeader,
    sam: RealPhone,
}

impl Whole {
    /// Sam's phone, joined, with Dana as its partner.
    fn joined() -> Whole {
        // The phone goes by the real time.
        let web = WebRig::by(TestClock::running());
        let dana = web.rig.leader("Dana", Role::Admin);
        let mut sam = RealPhone::start(&web.base, "Sam");
        let asked = sam.run("join");
        let asking = web.rig.group.phones.asking().unwrap();
        let code = fingerprint(&asking[0].link_key);
        assert!(asked.contains(&code), "the codes differ: {asked}");
        dana.accept(&asking[0]).unwrap();
        sam.must("sync", "1 in the inbox");
        sam.must("accept 1", "ok, immediate");
        sam.must("sync", "0 in the inbox");
        sam.must("status", &fingerprint(&dana.key.public()));
        Whole { web, dana, sam }
    }

    fn seen(&self) -> Phone {
        self.web.rig.group.phones.members().unwrap().remove(0)
    }

    fn suggest_delay(&self, tier: &str) {
        let phone = self.seen();
        let proposed = with_delay(phone.config().unwrap(), tier);
        self.dana.suggest(&phone, &proposed, true).unwrap();
    }

    fn skip_hours(&mut self, hours: i64) {
        self.web.rig.clock.skip(hours * 60 * 60 * 1000);
        self.sam.must(&format!("skip {hours}"), "later");
    }
}

#[test]
#[ignore = "needs QuitLock's simulated phone"]
fn a_tightening_suggestion_applies_once_accepted_and_not_before() {
    let mut it = Whole::joined();
    it.sam.run("arm");
    it.suggest_delay("very_long");
    it.sam.must("sync", "1 in the inbox");
    it.sam.must("status", "delay long");
    it.sam.must("accept 1", "ok, immediate");
    it.sam.must("status", "delay very_long");
    it.sam.run("sync");
    let phone = it.seen();
    assert_eq!(phone.config().unwrap().tier_name(), "very_long");
    let history = it.web.rig.group.phones.history_file(&phone.id).unwrap();
    let lines: Vec<String> = history.lines().map(String::from).collect();
    let chain = quitlock_core::eventlog::verify(&lines);
    let whole = quitlock_core::eventlog::Chain::Intact { from_start: true };
    assert_eq!(chain, whole);
}

#[test]
#[ignore = "needs QuitLock's simulated phone"]
fn a_loosening_suggestion_waits_out_the_delay() {
    let mut it = Whole::joined();
    it.sam.run("arm");
    it.suggest_delay("short");
    it.sam.run("sync");
    it.sam.must("accept 1", "ok, delayed");
    it.skip_hours(23);
    it.sam.must("status", "delay long");
    it.skip_hours(1);
    it.sam.must("status", "delay short");
}

#[test]
#[ignore = "needs QuitLock's simulated phone"]
fn a_change_started_on_the_phone_is_approved_from_far_away() {
    let mut it = Whole::joined();
    it.sam.run("arm");
    it.sam.must("exit", "waiting");
    it.sam.run("sync");
    it.dana.approve(&it.seen()).unwrap();
    // Nothing changes until the phone collects it.
    it.sam.must("status", "Counting down: nothing");
    it.sam.run("sync");
    it.sam.must("status", "Counting down: exit");
    // The member can still change their mind, with nobody's leave.
    it.sam.must("cancel", "Countdown cancelled: true");
    it.sam.run("sync");
    assert!(it.seen().status().unwrap().pending.is_none());
}

#[test]
#[ignore = "needs QuitLock's simulated phone"]
fn a_second_leader_on_an_armed_phone_waits_out_the_delay() {
    let mut it = Whole::joined();
    it.sam.run("arm");
    it.sam.run("sync");
    let lee = it.web.rig.leader("Lee", Role::Leader);
    lee.ask_to_be_partner(&it.seen()).unwrap();
    it.sam.run("sync");
    it.sam.must("accept 1", "waiting");
    it.sam.run("sync");
    it.dana.approve(&it.seen()).unwrap();
    it.sam.run("sync");
    it.sam.must("status", "Counting down: key_add");
    it.sam.run("sync");
    assert_eq!(it.seen().partner_keys().len(), 1);
    it.skip_hours(24);
    it.sam.run("sync");
    assert!(it.seen().has_partner(Some(&lee.key.public())));
}

#[test]
#[ignore = "needs QuitLock's simulated phone"]
fn before_arming_a_second_leader_needs_no_delay() {
    let mut it = Whole::joined();
    let lee = it.web.rig.leader("Lee", Role::Leader);
    lee.ask_to_be_partner(&it.seen()).unwrap();
    it.sam.run("sync");
    it.sam.must("accept 1", "waiting");
    it.sam.run("sync");
    it.dana.approve(&it.seen()).unwrap();
    // Collects the approval, and then says what came of it.
    it.sam.run("sync");
    it.sam.run("sync");
    assert!(it.seen().has_partner(Some(&lee.key.public())));
}

#[test]
#[ignore = "needs QuitLock's simulated phone"]
fn a_declined_change_and_a_phone_that_leaves() {
    let mut it = Whole::joined();
    it.suggest_delay("short");
    it.sam.run("sync");
    it.sam.must("decline 1", "Declined");
    it.sam.must("sync", "0 in the inbox");
    let desk = it.web.rig.group.leader_desk();
    let dana = it.dana.account();
    desk.ask_for_log(&dana, &it.seen(), "It stopped syncing")
        .unwrap();
    it.sam.run("sync");
    it.sam.must("inbox", "It stopped syncing");
    it.sam.run("accept 1");
    let phones = &it.web.rig.group.phones;
    assert_eq!(phones.logs(&it.seen().id).unwrap().len(), 1);
    it.sam.must("code", "Alias Sam, code ");
    it.sam.must("leave", "the server knows");
    assert!(phones.members().unwrap().is_empty());
    // Protection stays as it is.
    it.sam.must("status", &fingerprint(&it.dana.key.public()));
}
