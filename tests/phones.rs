//! A leader, the server and a phone, without the web in between. What the
//! phone's own rules decide is in tests/real_phone.rs.

mod rig;

use quitlock_core::circle::{ItemKind, Refusal, Reply, Role, Step};
use quitlock_core::config::Config;
use quitlock_core::inspect::fingerprint;
use rig::{Rig, TestLeader, TestPhone, refusal, with_delay};

fn group() -> (Rig, TestLeader, TestPhone) {
    let rig = Rig::new();
    let dana = rig.leader("Dana", Role::Admin);
    let sam = rig.phone("Sam");
    (rig, dana, sam)
}

#[test]
fn joining_makes_the_leader_a_partner() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    assert_eq!(sam.partners, [dana.key.public()]);
    let seen = rig.seen(&sam);
    assert_eq!(seen.partner_keys(), [dana.key.public()]);
    let account = rig.group.accounts.find(&seen.account.unwrap()).unwrap();
    assert_eq!(account.unwrap().nickname, "Sam");
    let sent = rig.group.mailbox.recent(&seen.id).unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].step, Some(Step::Accepted));
}

#[test]
fn the_join_code_is_the_same_on_both_sides() {
    let (rig, _, mut sam) = group();
    sam.join();
    let asking = rig.group.phones.asking().unwrap();
    assert_eq!(
        fingerprint(&asking[0].link_key),
        fingerprint(&sam.link_key())
    );
}

#[test]
fn a_suggestion_waits_on_the_phone_until_it_is_answered() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    let longer = with_delay(&sam.config, "very_long");
    dana.suggest(&rig.seen(&sam), &longer, true).unwrap();
    for _ in 0..2 {
        sam.sync();
        assert_eq!(sam.inbox.len(), 1);
        assert_eq!(sam.inbox[0].kind, ItemKind::Suggestion);
        assert_eq!(sam.inbox[0].from.as_ref(), Some(&dana.id));
    }
    sam.decline_all();
    sam.sync();
    assert!(sam.inbox.is_empty());
    let sent = rig.group.mailbox.recent(&rig.seen(&sam).id).unwrap();
    let suggestion = sent
        .iter()
        .find(|it| it.item.kind == ItemKind::Suggestion)
        .unwrap();
    assert_eq!(suggestion.step, Some(Step::Declined));
}

#[test]
fn a_members_own_suggestion_needs_a_leaders_approval() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    sam.arm();
    let member = rig.group.accounts.named("Sam").unwrap().unwrap();
    let desk = rig.group.leader_desk();
    let phone = rig.seen(&sam);
    let payload = desk
        .suggestion_payload(&phone, &with_delay(&sam.config, "short"))
        .unwrap();
    desk.suggest(&member, &phone, payload, None, "for\nthe trip")
        .unwrap();
    sam.sync();
    assert_eq!(sam.inbox[0].from, None);
    assert_eq!(sam.inbox[0].note, "for the trip");
    sam.accept_all();
    sam.sync();
    dana.approve(&rig.seen(&sam)).unwrap();
    assert!(sam.countdown.is_none());
    sam.sync();
    assert_eq!(sam.countdown.as_ref().unwrap().0, "config");
}

#[test]
fn a_change_started_on_the_phone_is_approved_from_far_away() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    sam.arm();
    sam.ask_to_exit();
    sam.sync();
    let desk = rig.group.leader_desk();
    let dana_now = dana.account();
    assert!(desk.can_approve(&dana_now, &rig.seen(&sam)).unwrap());
    dana.approve(&rig.seen(&sam)).unwrap();
    assert!(desk.has_approved(&dana_now, &rig.seen(&sam)).unwrap());
    assert!(refusal(dana.approve(&rig.seen(&sam))).contains("have approved"));
    assert!(
        sam.countdown.is_none(),
        "nothing changes until the phone collects it"
    );
    // It verifies each signature with its partners' keys (TestPhone::collect).
    sam.sync();
    assert_eq!(sam.countdown.as_ref().unwrap().0, "exit");
}

#[test]
fn a_second_leader_asks_once() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    let lee = rig.leader("Lee", Role::Leader);
    lee.ask_to_be_partner(&rig.seen(&sam)).unwrap();
    assert!(refusal(lee.ask_to_be_partner(&rig.seen(&sam))).contains("already asked"));
    assert!(refusal(dana.ask_to_be_partner(&rig.seen(&sam))).contains("already a partner"));
    sam.sync();
    assert_eq!(sam.inbox[0].kind, ItemKind::AddLeader);
}

#[test]
fn a_new_name_reaches_the_phone_with_the_same_key() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    rig.group.accounts.rename(&dana.id, "Danielle").unwrap();
    rig.group
        .accounts
        .set_title(&dana.id, "Youth pastor")
        .unwrap();
    sam.sync();
    let known = sam.leaders.iter().find(|it| it.id == dana.id).unwrap();
    assert_eq!(known.full_name(), "Danielle · Youth pastor (Admin)");
    assert_eq!(known.public_key, Some(dana.key.public()));
}

#[test]
fn leaving_deletes_everything_about_the_phone() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    let id = rig.seen(&sam).id;
    assert_eq!(sam.send_log(), Reply::Done);
    assert_eq!(rig.group.phones.logs(&id).unwrap().len(), 1);
    assert_eq!(sam.leave(), Reply::Done);
    assert!(rig.group.phones.find(&id).unwrap().is_none());
    assert!(rig.group.accounts.named("Sam").unwrap().is_none());
    let left = rig.group.db.tx(|tx| {
        let count = "SELECT (SELECT COUNT(*) FROM history) + (SELECT COUNT(*) FROM item)
             + (SELECT COUNT(*) FROM approval) + (SELECT COUNT(*) FROM app_log)";
        tx.count(count, [])
    });
    assert_eq!(left.unwrap(), 0);
}

#[test]
fn a_declined_phone_learns_it_at_its_next_sync() {
    let (rig, _, mut sam) = group();
    sam.join();
    assert!(matches!(sam.sync(), Reply::Asked { .. }));
    let asking = rig.group.phones.asking().unwrap();
    rig.group.leader_desk().decline(&asking[0].id).unwrap();
    assert_eq!(sam.sync(), Reply::Refused(Refusal::UnknownPhone));
}

#[test]
fn a_phone_that_comes_back_keeps_its_account() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    let account = rig.seen(&sam).account;
    // The link is lost without the server hearing of it.
    sam.lose_link();
    assert!(matches!(sam.join(), Reply::Asked { .. }));
    dana.accept(&rig.group.phones.asking().unwrap()[0]).unwrap();
    sam.sync();
    assert_eq!(rig.seen(&sam).account, account);
    assert_eq!(rig.group.phones.members().unwrap().len(), 1);
    let history = rig.group.phones.history(&rig.seen(&sam).id, i64::MAX, 1000);
    assert_eq!(
        history.unwrap().len(),
        sam.history.len(),
        "the history is sent again"
    );
}

#[test]
fn a_log_is_sent_only_when_the_member_agrees() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    let id = rig.seen(&sam).id;
    let desk = rig.group.leader_desk();
    desk.ask_for_log(&dana.account(), &rig.seen(&sam), "It stopped syncing")
        .unwrap();
    sam.sync();
    assert!(rig.group.phones.logs(&id).unwrap().is_empty());
    assert_eq!(sam.inbox[0].kind, ItemKind::LogRequest);
    assert_eq!(sam.inbox[0].note, "It stopped syncing");
    sam.accept_all();
    assert_eq!(rig.group.phones.logs(&id).unwrap().len(), 1);
}

#[test]
fn a_removed_leaders_suggestions_are_not_delivered() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    let lee = rig.leader("Lee", Role::Leader);
    let longer = with_delay(&sam.config, "very_long");
    lee.suggest(&rig.seen(&sam), &longer, false).unwrap();
    rig.group.accounts.remove_leader(&lee.id).unwrap();
    sam.sync();
    assert!(sam.inbox.is_empty());
}

#[test]
fn a_code_sets_a_password_once() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    let code = sam.sign_in_code();
    let account = rig.seen(&sam).account.unwrap();
    let phones = &rig.group.phones;
    assert!(!phones.use_code(&account, "AAAA-AAAA").unwrap());
    let typed = code.to_lowercase().replace('-', " ");
    assert!(phones.use_code(&account, &typed).unwrap());
    assert!(!phones.use_code(&account, &code).unwrap());
}

#[test]
fn a_suggestion_made_for_old_settings_is_refused() {
    let (rig, dana, mut sam) = group();
    rig.join(&mut sam, &dana);
    let desk = rig.group.leader_desk();
    let shorter = with_delay(&sam.config, "short");
    let payload = desk.suggestion_payload(&rig.seen(&sam), &shorter).unwrap();
    sam.config = with_delay(&sam.config, "very_long");
    sam.sync();
    let signature = Some(dana.key.sign(&payload));
    let phone = rig.seen(&sam);
    let refused = desk.suggest(&dana.account(), &phone, payload, signature, "");
    assert!(refusal(refused).contains("settings have changed"));
}

#[test]
fn a_suggestion_keeps_what_this_server_does_not_show() {
    let (rig, dana, mut sam) = group();
    sam.config.wifi = true;
    rig.join(&mut sam, &dana);
    let proposed = with_delay(rig.seen(&sam).config().unwrap(), "very_long");
    dana.suggest(&rig.seen(&sam), &proposed, true).unwrap();
    sam.sync();
    let bundle = sam.inbox[0].bundle.as_ref().unwrap();
    let sent = rig::phone::envelope(bundle);
    let parsed = quitlock_core::bundle::parse_payload(&sent.payload).unwrap();
    let quitlock_core::bundle::Body::Config { config, .. } = parsed.body else {
        panic!("not a config");
    };
    assert!(Config::from_value(&config).unwrap().wifi);
}
