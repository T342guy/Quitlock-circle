//! Suggesting a change: the form with a phone's settings, and the page that
//! says what the change would do before it is sent.

use std::collections::BTreeSet;

use maud::{Html, html};
use quitlock_core::config::{self, Config, POLICIES, TIERS};

use super::change_pages::{changes, when_it_applies};
use super::parts::{
    Field, Weight, button, choice, described, hidden, island, labelled, link, needs_script, sends,
    signs, tick,
};
use super::shell::{Page, Tab, title};
use super::visit::{Answer, Visit};
use super::words;
use crate::problem::{Problem, Result};
use crate::store::Phone;
use crate::store::mailbox::MAX_NOTE;

/// A setting that is a list, one entry a line.
struct List {
    /// Its name in the form.
    name: &'static str,
    label: &'static str,
    hint: &'static str,
    of: fn(&mut Config) -> &mut BTreeSet<String>,
    /// What an entry the phone would refuse is not.
    should_be: &'static str,
}

const PACKAGE: &str = "a package name. It looks like com.example.app.";
const SITE: &str = "a site. It cannot have spaces in it.";

const LISTS: [List; 6] = [
    List {
        name: "app_blocklist",
        label: "Blocked apps",
        hint: "One package name a line, such as com.example.app.",
        of: |config| &mut config.app_blocklist,
        should_be: PACKAGE,
    },
    List {
        name: "app_allowlist",
        label: "Allowed apps",
        hint: "One package name a line. Adding one loosens protection.",
        of: |config| &mut config.app_allowlist,
        should_be: PACKAGE,
    },
    List {
        name: "browser_allowlist",
        label: "Allowed browsers",
        hint: "Browsers QuitLock cannot configure. Adding one loosens protection.",
        of: |config| &mut config.browser_allowlist,
        should_be: PACKAGE,
    },
    List {
        name: "trusted_installers",
        label: "Trusted app stores",
        hint: "Package names of app stores.",
        of: |config| &mut config.trusted_installers,
        should_be: PACKAGE,
    },
    List {
        name: "url_blocklist",
        label: "Blocked sites",
        hint: "One site a line, such as example.com.",
        of: |config| &mut config.url_blocklist,
        should_be: SITE,
    },
    List {
        name: "url_allowlist",
        label: "Allowed sites",
        hint: "Sites allowed even if a blocked entry covers them. Adding one loosens protection.",
        of: |config| &mut config.url_allowlist,
        should_be: SITE,
    },
];

fn config_of(phone: &Phone) -> Result<Config> {
    let config = phone
        .config()
        .ok_or_else(|| Problem::plain("This phone has not reported its settings yet."))?;
    // Saying it back without what this version cannot read would remove it.
    if !config.unknown_keys.is_empty() {
        return Err(Problem::plain(
            "This phone has settings this server does not know, so it cannot edit them. Update the server first.",
        ));
    }
    Ok(config.clone())
}

pub fn edit_page(visit: &mut Visit) -> Result<Answer> {
    show_editor(visit, None)
}

/// The form, filled in with the phone's settings, or with what was typed when
/// coming back from the review.
fn show_editor(visit: &Visit, problem: Option<&str>) -> Result<Answer> {
    let phone = visit.phone()?;
    let mut now = config_of(&phone)?;
    let again = visit.has("dns_host");
    let value = |name: &str, now: &str| match again {
        true => visit.form(name).to_string(),
        false => now.to_string(),
    };
    let on = |name: &str, now: bool| if again { visit.has(name) } else { now };
    let lists: Vec<(&List, String)> = LISTS
        .iter()
        .map(|list| {
            let entries: Vec<String> = (list.of)(&mut now).iter().cloned().collect();
            (list, value(list.name, &entries.join("\n")))
        })
        .collect();
    let leads = visit.leads();
    let at = format!("/phones/{}", phone.id);
    let heading = format!("Suggest a change for {}", phone.alias);
    let page = Page {
        problem,
        heading: false,
        ..Page::new(&heading, Tab::Phones)
    };
    page.show(
        visit,
        html! {
            (title(&heading, html! {
                p { (if leads { &phone.alias } else { "You" }) " will see it on the phone, and nothing changes until it is accepted there. You can look it over before it is sent." }
            }))
            form.stack method="post" action={ (at) "/suggest" } accept-charset="utf-8" {
                div.islands {
                    (island("DNS filter", html! {
                        (Field {
                            value: &value("dns_host", &now.dns_host),
                            hint: "The host name of a DNS-over-TLS filter.",
                            max: Some(253),
                            ..Field::new("dns_host", "DNS filter")
                        })
                        (Field {
                            value: &value("dns_fallback", now.dns_fallback.as_deref().unwrap_or_default()),
                            hint: "Used while the first one does not answer. From another provider, or empty for none.",
                            required: false,
                            max: Some(253),
                            ..Field::new("dns_fallback", "Fallback DNS filter")
                        })
                    }))
                    (island("Delay and installs", html! {
                        (choice("delay_tier", "Delay", &value("delay_tier", now.tier_name()), words::delays()))
                        (choice("install_policy", "Installs", &value("install_policy", now.policy_name()), words::policies()))
                    }))
                    (island("Chrome", html! {
                        (tick("safesearch", "SafeSearch", on("safesearch", now.force_safesearch)))
                        (tick("no_incognito", "No incognito", on("no_incognito", now.disable_incognito)))
                        (tick("safe_sites", "Block adult sites in Chrome", on("safe_sites", now.safe_sites)))
                    }))
                    (island("Apps", html! { @for (list, text) in &lists[..4] { (area(list, text)) } }))
                    (island("Sites", html! { @for (list, text) in &lists[4..] { (area(list, text)) } }))
                    (island("Say why", html! {
                        (Field {
                            value: &value("note", ""),
                            required: false,
                            max: Some(MAX_NOTE),
                            ..Field::new("note", &format!("A few words for {}", if leads { &phone.alias } else { "your leaders" }))
                        })
                        div.actions {
                            (button("Look it over", Weight::Held))
                            (link(&at, "Cancel", Weight::Raised))
                        }
                    }))
                }
            }
        },
    )
}

fn area(list: &List, text: &str) -> Html {
    let rows = (text.lines().count() + 1).clamp(2, 10);
    labelled(
        list.name,
        list.label,
        list.hint,
        html! {
            textarea id=(list.name) name=(list.name) rows=(rows) spellcheck="false" autocapitalize="none"
                aria-describedby=[described(list.name, list.hint)] { (text) }
        },
    )
}

/// The config typed into the editor, over the present one: a setting the form
/// does not have stays as it is. What is wrong is decided by core's own rules.
fn typed_config(visit: &Visit, now: &Config) -> Result<Config> {
    let mut typed = now.clone();
    typed.dns_host = visit.form("dns_host").trim().to_lowercase();
    typed.dns_fallback =
        Some(visit.form("dns_fallback").trim().to_lowercase()).filter(|it| !it.is_empty());
    typed.delay_tier = TIERS
        .iter()
        .position(|(name, _)| *name == visit.form("delay_tier"))
        .ok_or_else(|| Problem::plain("Pick a delay."))?;
    typed.install_policy = POLICIES
        .iter()
        .position(|name| *name == visit.form("install_policy"))
        .ok_or_else(|| Problem::plain("Pick who may install apps."))?;
    typed.force_safesearch = visit.has("safesearch");
    typed.disable_incognito = visit.has("no_incognito");
    typed.safe_sites = visit.has("safe_sites");
    for list in &LISTS {
        *(list.of)(&mut typed) = visit
            .form(list.name)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect();
    }
    match what_is_wrong(&typed) {
        Some(why) => Err(Problem::Plain(why)),
        None => Ok(typed),
    }
}

/// Why the phone would refuse `typed`, naming what was typed.
fn what_is_wrong(typed: &Config) -> Option<String> {
    let refused = |config: &Config| Config::from_value(&config.to_value()).is_err();
    if !refused(typed) {
        return None;
    }
    let hosts = [Some(&typed.dns_host), typed.dns_fallback.as_ref()];
    for host in hosts.into_iter().flatten() {
        if !config::host_is_valid(host) {
            return Some(format!("“{host}” is not a host name."));
        }
    }
    if typed.fallback_problem().is_some() {
        return Some(
            "The fallback DNS filter must be from another provider than the first one.".into(),
        );
    }
    // Each entry alone in a config that is known to be right, so that every
    // rule about one is core's.
    for list in &LISTS {
        for entry in (list.of)(&mut typed.clone()).iter() {
            let mut alone = Config::default_config();
            *(list.of)(&mut alone) = [entry.clone()].into();
            if refused(&alone) {
                return Some(format!("“{entry}” is not {}", list.should_be));
            }
        }
    }
    Some("One of the lists is too long for the phone. It takes up to 1000 entries.".into())
}

/// What the change does, in the phone's own judgement, and the button that
/// sends it.
pub fn review_page(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let now = config_of(&phone)?;
    if visit.form("step") == "edit" {
        return show_editor(visit, None);
    }
    let made = typed_config(visit, &now).and_then(|proposed| {
        let payload = visit.desk().suggestion_payload(&phone, &proposed)?;
        Ok((proposed, payload))
    });
    let (proposed, payload) = match made {
        Err(Problem::Plain(why)) => return show_editor(visit, Some(&why)),
        made => made?,
    };
    let signed = phone.has_partner(visit.my_key());
    let action = format!("/phones/{}/suggestions", phone.id);
    let send = html! {
        (hidden("note", visit.form("note")))
        div.actions { (button(if signed { "Sign and send" } else { "Send" }, Weight::Held)) }
    };
    let page = Page {
        small: true,
        ..Page::new("Look it over", Tab::Phones)
    };
    page.show(
        visit,
        html! {
            (island(format!("What changes on {}", phone.alias), html! {
                (changes(&config::diff(&now, &proposed)))
                p { (when_it_applies(&phone, config::is_tightening(&now, &proposed))) }
            }))
            section.island {
                @if signed {
                    (needs_script())
                    p { "Your browser signs it with your key, so it counts as your approval too." }
                    (signs(visit, &action, &payload, send))
                } @else {
                    p {
                        @if visit.leads() { "You are not a partner on this phone, so this goes as a draft without your signature." }
                        @else { "This goes to your phone as a draft. Accept it there, and your leaders can approve it if it needs them." }
                    }
                    (sends(&action, html! { (hidden("payload", &hex::encode(&payload))) (send) }))
                }
                (sends(&format!("/phones/{}/suggest", phone.id), html! {
                    @for (name, value) in visit.asked.form.iter().filter(|(name, _)| *name != "step") {
                        (hidden(name, value))
                    }
                    (hidden("step", "edit"))
                    (button("Change it", Weight::Raised))
                }))
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong(change: impl FnOnce(&mut Config)) -> String {
        let mut config = Config::default_config();
        change(&mut config);
        what_is_wrong(&config).unwrap_or_default()
    }

    #[test]
    fn what_is_wrong_is_named() {
        assert_eq!(wrong(|_| {}), "");
        assert!(wrong(|it| it.dns_host = "1.1.1.1".into()).contains("“1.1.1.1” is not a host"));
        assert!(wrong(|it| it.dns_fallback = Some("no".into())).contains("“no” is not a host"));
        let same = |it: &mut Config| it.dns_fallback = Some(it.dns_host.clone());
        assert!(wrong(same).contains("another provider"));
        let game = |it: &mut Config| it.app_blocklist = ["My game".to_string()].into();
        assert!(wrong(game).contains("“My game” is not a package name"));
        let site = |it: &mut Config| it.url_blocklist = ["a site".to_string()].into();
        assert!(wrong(site).contains("“a site” is not a site"));
        let many = |it: &mut Config| {
            it.url_blocklist = (0..2000).map(|i| format!("s{i}.example.com")).collect();
        };
        assert!(wrong(many).contains("too long"));
    }

    #[test]
    fn the_message_names_the_real_limit() {
        // The words say 1000; the rule is core's.
        let mut config = Config::default_config();
        config.url_blocklist = (0..1000).map(|i| format!("s{i}.example.com")).collect();
        assert_eq!(what_is_wrong(&config), None);
        config.url_blocklist.insert("one.more".into());
        assert!(what_is_wrong(&config).is_some());
    }
}
