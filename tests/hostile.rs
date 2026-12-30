//! What must fail, and fail safely.

mod rig;

use ed25519_dalek::SigningKey;
use quitlock_circle::group::Group;
use quitlock_circle::leader_desk::waiting_payload;
use quitlock_circle::store::phones::MAX_HISTORY;
use quitlock_circle::store::tokens::{random, sha256};
use quitlock_core::circle::{MAX_MESSAGE, Refusal, Reply, Role, add_partner, sign};
use quitlock_core::cjson::Value;
use rig::phone::text;
use rig::{Rig, TestKey, TestLeader, TestPhone, refusal, with_delay};

fn group() -> (Rig, TestLeader, TestPhone) {
    let rig = Rig::new();
    let dana = rig.leader("Dana", Role::Admin);
    let sam = rig.phone("Sam");
    (rig, dana, sam)
}

fn joined() -> (Rig, TestLeader, TestPhone) {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    (rig, dana, sam)
}

fn answer(group: &Group, message: &[u8]) -> Option<Reply> {
    group.answer_phone(message, "10.0.0.2").unwrap()
}

fn nothing() -> Value {
    Value::object::<String>([])
}

fn stranger() -> SigningKey {
    SigningKey::from_bytes(&random())
}

#[test]
fn a_forged_message_is_no_message() {
    let (rig, _, sam) = joined();
    rig.clock.skip(1);
    let mut leave = sam.message("leave", nothing());
    let last = leave.len() - 1;
    leave[last] ^= 1;
    assert_eq!(answer(&rig.group, &leave), None);
    // Someone else's key, naming Sam's phone.
    let whole = sam.message("leave", nothing());
    let payload = &whole[4 + 32 + 64..];
    let refused = Some(Reply::Refused(Refusal::UnknownPhone));
    assert_eq!(answer(&rig.group, &sign(&stranger(), payload)), refused);
    assert!(rig.group.accounts.named("Sam").unwrap().is_some());
}

#[test]
fn a_message_cannot_be_used_twice_or_on_another_server() {
    let (rig, _, sam) = joined();
    rig.clock.skip(1);
    let log = sam.message(
        "send_log",
        Value::object([("lines", Value::strings(["a"]))]),
    );
    assert_eq!(answer(&rig.group, &log), Some(Reply::Done));
    let stale = Some(Reply::Refused(Refusal::Stale));
    assert_eq!(answer(&rig.group, &log), stale);
    assert_eq!(rig.group.phones.logs(&rig.seen(&sam).id).unwrap().len(), 1);
    let seq = rig.clock.now() + 5;
    let elsewhere = sam.message_to("other.group.com", "leave", nothing(), seq);
    let wrong = Some(Reply::Refused(Refusal::WrongServer));
    assert_eq!(answer(&rig.group, &elsewhere), wrong);
}

#[test]
fn garbage_is_no_message() {
    let rig = Rig::new();
    let noise: Vec<u8> = (0..5000).map(|i| i as u8).collect();
    let signed = sign(&stranger(), b"not json");
    for bytes in [vec![], noise, vec![0; MAX_MESSAGE + 1], signed] {
        assert_eq!(answer(&rig.group, &bytes), None);
    }
}

#[test]
fn a_signature_by_another_key_is_not_a_leaders_approval() {
    let (rig, dana, mut sam) = group();
    sam.join();
    let phone = rig.group.phones.asking().unwrap().remove(0);
    let desk = rig.group.leader_desk();
    let payload = desk.partner_payload(&phone, &dana.account()).unwrap();
    let forged = TestKey::of("not Dana").signed(payload);
    assert!(refusal(desk.accept(&dana.account(), &phone.id, &forged)).contains("not the one"));
    let after = rig.group.phones.find(&phone.id).unwrap().unwrap();
    assert!(after.joined.is_none());
    let account = rig.group.accounts.named("Sam").unwrap();
    assert!(account.is_none(), "nothing is kept of a try that failed");
}

#[test]
fn only_what_the_page_offered_can_be_signed() {
    let (rig, dana, sam) = joined();
    let mut pat = rig.phone("Pat");
    pat.join();
    let phone = rig.group.phones.asking().unwrap().remove(0);
    let now = rig.clock.now() as u64;
    let key = dana.key.public();
    let other = TestKey::of("another").public();
    let others = [
        pat.payload("exit", nothing(), now as i64),
        add_partner(sam.device_id, &key, now).unwrap(),
        add_partner(pat.device_id, &other, now).unwrap(),
        add_partner(pat.device_id, &key, now - 2 * 60 * 60 * 1000).unwrap(),
        add_partner(pat.device_id, &key, now + 60_000).unwrap(),
        vec![1, 2, 3],
    ];
    for payload in others {
        let signed = dana.key.signed(payload);
        let desk = rig.group.leader_desk();
        refusal(desk.accept(&dana.account(), &phone.id, &signed));
    }
    let after = rig.group.phones.find(&phone.id).unwrap().unwrap();
    assert!(after.joined.is_none());
}

#[test]
fn only_a_partner_approves_and_only_what_was_shown() {
    let (rig, dana, mut sam) = joined();
    sam.arm();
    sam.ask_to_exit();
    sam.sync();
    let lee = rig.leader("Lee", Role::Leader);
    assert!(refusal(lee.approve(&rig.seen(&sam))).contains("not a partner"));
    // A partner, but for a change that is no longer the one shown.
    let shown = waiting_payload(&rig.seen(&sam)).unwrap();
    let config = with_delay(&sam.config, "short").to_value();
    sam.start("config", Value::object([("config", config)]));
    sam.sync();
    let desk = rig.group.leader_desk();
    let signature = dana.key.sign(&shown);
    let refused = desk.approve(&dana.account(), &rig.seen(&sam), &sha256(&shown), signature);
    assert!(refusal(refused).contains("not the one this page showed"));
    sam.sync();
    assert!(sam.countdown.is_none());
}

#[test]
fn history_that_does_not_follow_on_is_marked() {
    let (rig, _, sam) = joined();
    assert_eq!(rig.seen(&sam).chain_broken, None);
    let from = sam.history.len();
    let zeros = "0".repeat(64);
    let invented = format!(r#"{{"data":{{}},"i":{from},"kind":"disarm","prev":"{zeros}","t":5}}"#);
    let mut body = sam.sync_body();
    if let Value::Object(fields) = &mut body {
        fields.insert("history".into(), Value::strings([invented]));
    }
    rig.clock.skip(1);
    let reply = answer(&rig.group, &sam.message("sync", body));
    assert!(matches!(reply, Some(Reply::Synced { .. })));
    assert_eq!(rig.seen(&sam).chain_broken, Some(from as i64));
}

#[test]
fn a_phone_cannot_fill_the_disk() {
    let (rig, _, sam) = joined();
    let id = rig.seen(&sam).id;
    let zeros = "0".repeat(64);
    let long = "y".repeat(900_000);
    let mut i = sam.history.len();
    for _ in 0..12 {
        let mut body = sam.sync_body();
        let lines = [i, i + 1].map(|i| {
            format!(r#"{{"data":{{"x":"{long}"}},"i":{i},"kind":"app","prev":"{zeros}","t":5}}"#)
        });
        i += 2;
        if let Value::Object(fields) = &mut body {
            fields.insert("history".into(), Value::strings(lines));
        }
        rig.clock.skip(1);
        let reply = answer(&rig.group, &sam.message("sync", body));
        assert!(matches!(reply, Some(Reply::Synced { .. })));
    }
    let kept = rig.group.db.tx(|tx| {
        let sum = "SELECT SUM(length(line)) FROM history WHERE phone = ?";
        tx.count(sum, [&id])
    });
    let kept = kept.unwrap();
    assert!((1..=MAX_HISTORY).contains(&kept), "{kept} characters kept");
    let newest = rig.group.phones.history(&id, i64::MAX, 1).unwrap();
    assert_eq!(newest[0].index, i as u64 - 1, "the newest stay");
}

#[test]
fn a_huge_request_to_join_is_no_message() {
    let (rig, _, sam) = group();
    let device = Value::object([
        ("maker", text(&"x".repeat(20_000))),
        ("model", text("")),
        ("system", text("")),
    ]);
    let body = Value::object([("alias", text("Big")), ("device", device)]);
    assert_eq!(answer(&rig.group, &sam.message("join", body)), None);
    assert!(rig.group.phones.asking().unwrap().is_empty());
}

#[test]
fn aliases_that_would_mislead_are_refused() {
    let (rig, _, sam) = group();
    assert_eq!(sam.join_as("dana"), Reply::Refused(Refusal::AliasTaken));
    let turned = Reply::Refused(Refusal::AliasInvalid);
    assert_eq!(sam.join_as("Sam\u{202E}"), turned);
    assert!(matches!(sam.join_as("Sam"), Reply::Asked { .. }));
    let pat = rig.phone("Pat");
    let taken = Reply::Refused(Refusal::AliasTaken);
    assert_eq!(pat.join_as("SAM"), taken, "held by a phone still asking");
}

#[test]
fn a_closed_group_takes_no_phones() {
    let (rig, _, mut sam) = group();
    rig.group.about.set_open(false).unwrap();
    assert_eq!(sam.join(), Reply::Refused(Refusal::Closed));
}

#[test]
fn joining_too_often_is_slowed_down() {
    let rig = Rig::new();
    let replies: Vec<Reply> = (1..=12)
        .map(|i| rig.phone(&format!("Phone {i}")).join())
        .collect();
    let asked = |reply: &&Reply| matches!(reply, Reply::Asked { .. });
    assert_eq!(replies.iter().filter(asked).count(), 10);
    assert_eq!(replies[11], Reply::Refused(Refusal::TooMany));
}

#[test]
fn the_group_never_loses_its_last_admin() {
    let (rig, dana, _) = group();
    let accounts = &rig.group.accounts;
    refusal(accounts.set_role(&dana.id, Role::Leader));
    refusal(accounts.remove_leader(&dana.id));
    let lee = rig.leader("Lee", Role::Leader);
    accounts.set_role(&lee.id, Role::Admin).unwrap();
    accounts.set_role(&dana.id, Role::Leader).unwrap();
    assert_eq!(dana.account().role, Role::Leader);
    assert_eq!(dana.account().title, "Leader");
}

#[test]
fn a_name_taken_is_refused_whoever_holds_it() {
    let (rig, _, _) = group();
    let lee = rig.leader("Lee", Role::Leader);
    refusal(rig.group.accounts.rename(&lee.id, " DANA "));
    assert_eq!(lee.account().nickname, "Lee");
}
