//! The log names nobody and holds no secret. In a program of its own,
//! because everything it does is logged in one place.

mod rig;

use quitlock_circle::logs;
use quitlock_core::circle::Role;
use rig::PASSWORD;
use rig::web::WebRig;

#[test]
fn the_log_names_nobody_and_holds_no_secret() {
    logs::install_for_tests();
    let web = WebRig::new();
    let rig = &web.rig;
    let dana = rig.leader("Dana", Role::Admin);
    let mut sam = rig.phone("Sammie");
    sam.suspended = vec![("com.example.private", "blocklist")];
    rig.join(&mut sam, &dana);
    sam.arm();
    sam.ask_to_exit();
    sam.sync();
    dana.approve(&rig.seen(&sam)).unwrap();
    sam.sync();
    sam.send_log();
    let code = sam.sign_in_code();
    let link_key = hex::encode(sam.link_key());
    let device = hex::encode(sam.device_id);

    let mut browser = web.browser();
    browser.sign_in("Dana", "a wrong one");
    browser.sign_in("Dana", PASSWORD);
    let invited = browser.post("/leaders/invite", &[("role", "leader")]);
    let token = invited.html.split("/invite/").nth(1).unwrap();
    let token = token.split('<').next().unwrap();
    web.browser().get(&format!("/invite/{token}"));
    browser.post("/account/name", &[("nickname", "Danielle")]);
    browser.get(&format!("/phones/{}", rig.seen(&sam).id));

    let log = logs::report("read by a test");
    // It did log all that.
    for expected in ["phone accepted", "change approved", "/invite/{token}"] {
        assert!(log.contains(expected), "no “{expected}” in:\n{log}");
    }
    let secrets = [
        "Dana",
        "Sammie",
        "Danielle",
        PASSWORD,
        "a wrong one",
        "com.example.private",
        "a line of the app's log",
        token,
        &code,
        &link_key,
        &device,
        &hex::encode(dana.key.public()),
    ];
    for secret in secrets {
        assert!(!log.contains(secret), "the log holds {secret}:\n{log}");
    }
}
