//! The pages over real HTTP, with the browser's signing done by the test.

mod rig;

use quitlock_circle::key_proof;
use quitlock_circle::settings::SOURCE;
use quitlock_core::circle::Role;
use quitlock_core::inspect::fingerprint;
use rig::web::{Browser, WebRig};
use rig::{PASSWORD, TestKey, TestLeader, TestPhone, with_delay};

const MINUTE: i64 = 60_000;

struct Web {
    web: WebRig,
    dana: TestLeader,
}

impl std::ops::Deref for Web {
    type Target = WebRig;
    fn deref(&self) -> &WebRig {
        &self.web
    }
}

fn start() -> Web {
    let web = WebRig::new();
    let dana = web.rig.leader("Dana", Role::Admin);
    Web { web, dana }
}

impl Web {
    fn id_of(&self, alias: &str) -> String {
        let members = self.rig.group.phones.members().unwrap();
        let phone = members.into_iter().find(|it| it.alias == alias);
        phone.expect("no such phone").id
    }

    /// `alias` joins, and Dana accepts on the Requests page.
    fn join(&self, alias: &str, browser: &mut Browser) -> TestPhone {
        let mut phone = self.rig.phone(alias);
        phone.join();
        let page = browser.get("/requests");
        page.must_have(&fingerprint(&phone.link_key()));
        let asking = self.rig.group.phones.asking().unwrap();
        let accept = format!("/requests/{}/accept", asking[0].id);
        browser
            .sign_and_post(&accept, &page, &self.dana.key, &[])
            .must_have("is in. Their phone now asks");
        phone.sync();
        phone.accept_all();
        phone.sync();
        phone
    }
}

#[test]
fn joining_over_the_web() {
    let web = start();
    let mut browser = web.signed_in("Dana");
    let sam = web.join("Sam", &mut browser);
    assert_eq!(sam.partners, [web.dana.key.public()]);
    let page = browser.get(&format!("/phones/{}", web.id_of("Sam")));
    page.must_have(&fingerprint(&web.dana.key.public()));
    page.must_have("Dana · Admin");
    page.must_have(&sam.config.dns_host);
}

#[test]
fn every_page_opens() {
    let web = start();
    let group = &web.rig.group;
    web.rig.leader("Lee", Role::Leader);
    let password = group.passwords.create(PASSWORD).unwrap();
    // Has no key yet.
    let new = group.accounts.create(Role::Leader, "New", Some(&password));
    new.unwrap();
    let mut everyone = ["Dana", "Lee", "New"].map(|name| web.signed_in(name));
    #[track_caller]
    fn open(browser: &mut Browser, paths: &[String]) {
        for path in paths {
            let page = browser.get(path);
            assert_eq!(page.status, 200, "{path}");
            assert!(!page.has("Something went wrong"), "{path}");
        }
    }
    let paths = |all: &[&str]| all.iter().map(|it| it.to_string()).collect::<Vec<_>>();
    let general = [
        "/phones",
        "/requests",
        "/leaders",
        "/account",
        "/account/key",
    ];
    open(&mut web.browser(), &paths(&["/sign-in", "/code"]));

    // A phone in every state: asking, just accepted, silent, set up, armed,
    // waiting, counting down.
    let mut sam = web.rig.phone("Sam");
    sam.join();
    for browser in &mut everyone {
        open(browser, &paths(&general));
    }
    let asking = group.phones.asking().unwrap();
    web.dana.accept(&asking[0]).unwrap();
    let id = web.id_of("Sam");
    let about = [
        "", "/history", "/waiting", "/partner", "/ask-log", "/remove",
    ];
    let mut all = paths(&general);
    all.extend(about.iter().map(|it| format!("/phones/{id}{it}")));
    let mut open_all = || {
        for browser in &mut everyone {
            open(browser, &all);
        }
    };
    open_all();
    let suggest = format!("/phones/{id}/suggest");
    let mut admin = web.signed_in("Dana");
    let early = admin.get(&suggest);
    assert_eq!(early.status, 400, "there are no settings to change yet");
    sam.sync();
    open_all();
    open(&mut admin, &[suggest]);
    sam.accept_all();
    sam.suspended = vec![("com.example.game", "blocklist")];
    sam.arm();
    sam.send_log();
    sam.sync();
    let longer = with_delay(&sam.config, "very_long");
    let phone = group.phones.find(&id).unwrap().unwrap();
    web.dana.suggest(&phone, &longer, true).unwrap();
    sam.sync();
    open_all();
    let phone = format!("/phones/{id}");
    admin
        .get(&phone)
        .must_have("com.example.game: on the blocklist");
    sam.decline_all();
    sam.ask_to_exit();
    sam.sync();
    open_all();
    admin.get("/phones").must_have("Look and approve");
    web.dana
        .approve(&group.phones.find(&id).unwrap().unwrap())
        .unwrap();
    open_all();
    sam.sync();
    sam.sync();
    open_all();
    admin
        .get(&phone)
        .must_have("Counting down: 1 d left, then: removing QuitLock.");
    let log = &group.phones.logs(&id).unwrap()[0].id;
    let files = [
        "/server".to_string(),
        "/server/log".into(),
        format!("/leaders/{}", web.dana.id),
        format!("{phone}/history.jsonl"),
        format!("{phone}/logs/{log}"),
    ];
    open(&mut admin, &files);
    // Pages that ask for the password again.
    web.rig.clock.skip(20 * MINUTE);
    open_all();
    web.rig.clock.skip(60 * MINUTE);
    open_all();
}

#[test]
fn suggesting_and_approving_over_the_web() {
    let web = start();
    let mut browser = web.signed_in("Dana");
    let mut sam = web.join("Sam", &mut browser);
    sam.arm();
    sam.sync();
    let at = format!("/phones/{}", web.id_of("Sam"));
    let stores: Vec<_> = sam.config.trusted_installers.iter().cloned().collect();
    let review = browser.post(
        &format!("{at}/suggest"),
        &[
            ("dns_host", &sam.config.dns_host),
            ("dns_fallback", sam.config.dns_fallback.as_deref().unwrap()),
            ("delay_tier", "short"),
            ("install_policy", sam.config.policy_name()),
            ("trusted_installers", &stores.join("\r\n")),
            ("app_blocklist", "com.example.game\r\n"),
            ("safesearch", "on"),
            ("no_incognito", "on"),
            ("safe_sites", "on"),
            ("note", "For the trip"),
        ],
    );
    review.must_have("App blocklist: add com.example.game");
    review.must_have("Delay: long (24 hours) -&gt; short (3 hours)");
    review.must_have("It loosens protection");
    let note = [("note", "For the trip")];
    let send = format!("{at}/suggestions");
    let sent = browser.sign_and_post(&send, &review, &web.dana.key, &note);
    sent.must_have("Sent. Sam will see it");
    sam.sync();
    assert_eq!(sam.inbox.len(), 1);
    assert_eq!(sam.inbox[0].note, "For the trip");
    sam.decline_all();

    sam.ask_to_exit();
    sam.sync();
    let waiting = browser.get(&format!("{at}/waiting"));
    waiting.must_have("Removes QuitLock from this phone.");
    let shown = waiting.hidden("shown");
    let approve = format!("{at}/approve");
    let shown = [("shown", &*shown)];
    let done = browser.sign_and_post(&approve, &waiting, &web.dana.key, &shown);
    done.must_have("Approved.");
    sam.sync();
    assert_eq!(sam.countdown.unwrap().0, "exit");
}

#[test]
fn mistakes_in_the_editor_are_named_and_nothing_typed_is_lost() {
    let web = start();
    let mut browser = web.signed_in("Dana");
    web.join("Sam", &mut browser);
    let page = browser.post(
        &format!("/phones/{}/suggest", web.id_of("Sam")),
        &[
            ("dns_host", "dns.example.org"),
            ("dns_fallback", ""),
            ("delay_tier", "long"),
            ("install_policy", "open"),
            ("app_blocklist", "com.example.game\r\nnot a package"),
        ],
    );
    assert_eq!(page.status, 400);
    page.must_have("“not a package” is not a package name");
    page.must_have("com.example.game");
    page.must_have("dns.example.org");
}

#[test]
fn a_member_sees_their_own_phone_and_nothing_else() {
    let web = start();
    let group = &web.rig.group;
    let mut leader = web.signed_in("Dana");
    let sam = web.join("Sam", &mut leader);
    web.join("Pat", &mut leader);
    let (sams, pats) = (
        format!("/phones/{}", web.id_of("Sam")),
        format!("/phones/{}", web.id_of("Pat")),
    );
    let code = sam.sign_in_code();
    let mut browser = web.browser();
    let password = "a quiet place 42";
    let mine = browser.post(
        "/code",
        &[
            ("nickname", "sam"),
            ("code", &code),
            ("new", password),
            ("again", password),
        ],
    );
    assert_eq!(mine.path, sams);
    let dana = format!("/leaders/{}", web.dana.id);
    let others = [
        pats.clone(),
        format!("{pats}/history"),
        format!("{pats}/history.jsonl"),
        format!("{pats}/suggest"),
        format!("{pats}/waiting"),
        "/phones".into(),
        "/requests".into(),
        "/server".into(),
        "/server/log".into(),
        dana.clone(),
        "/account/key".into(),
        format!("{sams}/remove"),
        format!("{sams}/partner"),
        format!("{sams}/ask-log"),
    ];
    for path in others {
        assert_eq!(browser.get(&path).status, 404, "{path}");
    }
    // And the forms behind them.
    browser.post(&format!("{sams}/remove"), &[("password", password)]);
    browser.post(&format!("{pats}/suggestions"), &[("payload", "00")]);
    let renamed = [("nickname", "Danny"), ("title", "x"), ("role", "leader")];
    browser.post(&dana, &renamed);
    browser.post("/server", &[("name", "Mine")]);
    assert_eq!(group.phones.members().unwrap().len(), 2);
    assert_eq!(web.dana.account().nickname, "Dana");
    assert_eq!(group.about.name().unwrap(), "QuitLock Circle");
    assert!(group.mailbox.open(&web.id_of("Pat")).unwrap().is_empty());
}

#[test]
fn a_leader_cannot_make_themselves_admin() {
    let web = start();
    let lee = web.rig.leader("Lee", Role::Leader);
    let mut browser = web.signed_in("Lee");
    let admin = [("nickname", "Lee"), ("title", "Admin"), ("role", "admin")];
    browser.post(&format!("/leaders/{}", lee.id), &admin);
    browser.post("/leaders/invite", &[("role", "admin")]);
    assert_eq!(lee.account().role, Role::Leader);
    assert_eq!(lee.account().title, "Leader");
    let db = &web.rig.group.db;
    let links = db.tx(|tx| tx.count("SELECT COUNT(*) FROM invite", []));
    assert_eq!(links.unwrap(), 0);
}

#[test]
fn a_title_never_hides_the_role() {
    let web = start();
    let lee = web.rig.leader("Lee", Role::Leader);
    let mut browser = web.signed_in("Dana");
    let fields = [("nickname", "Lee"), ("title", "Admin"), ("role", "leader")];
    browser.post(&format!("/leaders/{}", lee.id), &fields);
    browser.get("/leaders").must_have("Admin (Leader)");
}

#[test]
fn a_phone_is_removed_only_by_its_form() {
    let web = start();
    let mut browser = web.signed_in("Dana");
    web.join("Sam", &mut browser);
    let remove = format!("/phones/{}/remove", web.id_of("Sam"));
    browser.get(&remove);
    assert_eq!(web.rig.group.phones.members().unwrap().len(), 1);
    let done = browser.post(&remove, &[]);
    assert_eq!(done.path, "/phones");
    done.must_have("Sam is removed");
    assert!(web.rig.group.phones.members().unwrap().is_empty());
}

#[test]
fn forms_from_other_sites_are_refused() {
    let web = start();
    let mut browser = web.signed_in("Dana");
    let evil = [
        None,
        Some("null".into()),
        Some("https://evil.example".into()),
        Some(format!("{}.evil.example", web.base)),
    ];
    for origin in evil {
        browser.origin = origin;
        let page = browser.post("/server", &[("name", "Taken")]);
        assert_eq!(page.status, 403, "from {:?}", browser.origin);
    }
    let name = web.rig.group.about.name().unwrap();
    assert_eq!(name, "QuitLock Circle");
}

#[test]
fn nothing_shows_without_signing_in() {
    let web = start();
    let mut browser = web.browser();
    let paths = [
        "/",
        "/phones",
        "/requests",
        "/leaders",
        "/account",
        "/account/key",
        "/server",
        "/server/log",
    ];
    for path in paths {
        assert_eq!(browser.get(path).path, "/sign-in", "{path}");
    }
    let page = browser.post("/server", &[("name", "Taken")]);
    assert_eq!(page.path, "/sign-in");
    let name = web.rig.group.about.name().unwrap();
    assert_eq!(name, "QuitLock Circle");
}

#[test]
fn wrong_passwords_are_slowed_down_and_tell_nobody_apart() {
    let web = start();
    let mut browser = web.browser();
    let known = browser.sign_in("Dana", "wrong");
    let unknown = browser.sign_in("Nobody", "wrong");
    assert_eq!(known.status, 400);
    let same = |html: &str, name: &str| html.replace(name, "X");
    assert_eq!(same(&known.html, "Dana"), same(&unknown.html, "Nobody"));
    for _ in 0..5 {
        browser.sign_in("Dana", "wrong");
    }
    let right = browser.sign_in("Dana", PASSWORD);
    right.must_have("Too many wrong tries");
    web.rig.clock.skip(31_000);
    assert_eq!(browser.sign_in("Dana", PASSWORD).path, "/phones");
}

#[test]
fn signing_asks_for_the_password_again_after_a_while() {
    let web = start();
    let group = &web.rig.group;
    let mut browser = web.signed_in("Dana");
    web.rig.phone("Sam").join();
    web.rig.clock.skip(16 * MINUTE);
    let page = browser.get("/requests");
    page.must_have("name=\"password\"");
    let path = format!("/requests/{}/accept", group.phones.asking().unwrap()[0].id);
    let refused = browser.sign_and_post(&path, &page, &web.dana.key, &[]);
    refused.must_have("That is not your password");
    assert_eq!(group.phones.asking().unwrap().len(), 1);
    let password = [("password", PASSWORD)];
    browser.sign_and_post(&path, &page, &web.dana.key, &password);
    assert_eq!(group.phones.members().unwrap().len(), 1);
}

#[test]
fn a_new_password_signs_other_browsers_out() {
    let web = start();
    let mut here = web.signed_in("Dana");
    let mut there = web.signed_in("Dana");
    let new = "something else 77";
    let fields = [("current", PASSWORD), ("new", new), ("again", new)];
    here.post("/account/password", &fields);
    assert_eq!(here.get("/account").path, "/account");
    assert_eq!(there.get("/account").path, "/sign-in");
    assert_eq!(web.browser().sign_in("Dana", PASSWORD).status, 400);
}

#[test]
fn an_invite_works_once() {
    let web = start();
    let mut browser = web.signed_in("Dana");
    let made = browser.post("/leaders/invite", &[("role", "leader")]);
    let from = made.html.find("/invite/").expect("no link");
    let link: String = made.html[from..].split('<').next().unwrap().into();
    let mut lee = web.browser();
    let mut take = |name: &str| {
        let fields = [("nickname", name), ("new", PASSWORD), ("again", PASSWORD)];
        lee.post(&link, &fields)
    };
    assert_eq!(take("dana").status, 400, "the name is taken");
    assert_eq!(take("Lee").path, "/account/key");
    let account = web.rig.group.accounts.named("Lee").unwrap().unwrap();
    assert_eq!(account.role, Role::Leader);
    assert_eq!(web.browser().get(&link).status, 400);
    assert_eq!(web.browser().get("/invite/made-up").status, 400);
}

#[test]
fn a_key_is_registered_only_with_proof() {
    let web = start();
    let group = &web.rig.group;
    let password = group.passwords.create(PASSWORD).unwrap();
    let account = group.accounts.create(Role::Leader, "Lee", Some(&password));
    let id = account.unwrap().id;
    let mut browser = web.signed_in("Lee");
    let words = key_proof::words(&group.settings.address, &id);
    let prefixed = |words: &str| [key_proof::PREFIX, words.as_bytes()].concat();
    let lee = TestKey::of("Lee");
    let mut send = |key: &TestKey, proof: [u8; 64]| {
        let (key, proof) = (hex::encode(key.public()), hex::encode(proof));
        browser.post("/account/key", &[("public_key", &key), ("proof", &proof)]);
        group.accounts.find(&id).unwrap().unwrap().public_key
    };
    let elsewhere = lee.sign_raw(&prefixed(&format!("elsewhere {id}")));
    assert_eq!(send(&lee, elsewhere), None);
    assert_eq!(send(&lee, lee.sign(words.as_bytes())), None);
    let right = lee.sign_raw(&prefixed(&words));
    assert_eq!(send(&web.dana.key, right), None);
    assert_eq!(send(&lee, right), Some(lee.public()));
}

#[test]
fn what_people_type_is_never_markup() {
    let web = start();
    let mut browser = web.signed_in("Dana");
    let group = &web.rig.group;
    group.about.set_name("A <script>x</script> group").unwrap();
    group.accounts.rename(&web.dana.id, "<b>Dana</b>").unwrap();
    let page = browser.get("/leaders");
    assert!(!page.has("<b>Dana") && !page.has("<script>x"));
    page.must_have("&lt;b&gt;Dana&lt;/b&gt;");
    let quoted = [("nickname", "\"><script>x</script>"), ("password", "x")];
    let page = web.browser().post("/sign-in", &quoted);
    assert!(!page.has("<script>x"));
}

#[test]
fn every_page_offers_its_source() {
    let web = start();
    let link = format!("<a href=\"{SOURCE}\">Source code</a>");
    // Also to someone not signed in, and when something went wrong.
    let mut stranger = web.browser();
    stranger.origin = Some("https://evil.example".into());
    let pages = [
        web.signed_in("Dana").get("/phones"),
        web.browser().get("/sign-in"),
        web.browser().get("/nothing"),
        stranger.post("/sign-in", &[]),
    ];
    for page in pages {
        page.must_have(&link);
    }
}

#[test]
fn every_answer_has_the_safety_headers() {
    let web = start();
    for path in [
        "/sign-in",
        "/assets/circle.js",
        "/nothing",
        "/assets/nothing",
    ] {
        let page = web.browser().get(path);
        let policy = page.header("Content-Security-Policy");
        assert!(policy.contains("script-src 'self'"), "{path}");
        assert_eq!(page.header("X-Content-Type-Options"), "nosniff", "{path}");
    }
    let fields = [("nickname", "Dana"), ("password", PASSWORD)];
    let page = web.browser().post_only("/sign-in", &fields);
    let cookie = page.header("Set-Cookie");
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
    assert_eq!(page.header("Cache-Control"), "no-store");
}

#[test]
fn no_page_has_styles_or_scripts_of_its_own() {
    // The content policy would block them, and nobody would see why.
    let web = start();
    let mut browser = web.signed_in("Dana");
    let mut sam = web.join("Sam", &mut browser);
    sam.arm();
    sam.ask_to_exit();
    sam.sync();
    let phone = format!("/phones/{}", web.id_of("Sam"));
    let waiting = format!("{phone}/waiting");
    for path in ["/phones", &phone, &waiting, "/account/key", "/server"] {
        let page = browser.get(path);
        for bad in [" style=", "<style", " onclick=", "<script>", "javascript:"] {
            assert!(!page.has(bad), "{path} has {bad}");
        }
        let held = page.html.matches("class=\"held\"").count();
        assert!(
            held <= 1 || path == "/account/key",
            "{path} has {held} main buttons"
        );
    }
}

#[test]
fn files_are_sent_once() {
    let web = start();
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let address = format!("{}/assets/base.css", web.base);
    let first = agent.get(&address).call().unwrap();
    assert_eq!(first.status(), 200);
    let tag = first.headers()["ETag"].to_str().unwrap().to_string();
    // As a proxy that compresses passes it on.
    let known = format!("W/\"{}-gzip\"", tag.trim_matches('"'));
    let again = agent.get(&address).header("If-None-Match", known).call();
    assert_eq!(again.unwrap().status(), 304);
}

#[test]
fn only_messages_from_phones_are_answered_as_such() {
    let web = start();
    let mut browser = web.browser();
    assert_eq!(browser.send("POST", "/phone", vec![]).status, 400);
    let sam = web.rig.phone("Sam");
    let forged = sam.message("leave", rig::phone::text("not a body"));
    assert_eq!(browser.send("POST", "/phone", forged).status, 400);
    assert_eq!(browser.get("/healthz").status, 200);
}
