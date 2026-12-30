//! What leaders and members do about one phone: send a suggestion, approve a
//! change, become a partner, ask for a log, remove the phone.

use maud::{Html, html};
use quitlock_core::bundle::{self, Body, Role as KeyRole};
use quitlock_core::config::{self, Change, Config};
use quitlock_core::status;

use super::parts::{
    Field, Tone, Weight, banded, button, capital, hidden, island, link, moment, muted,
    needs_script, notice, password_again, sends, signs, tag,
};
use super::phone_pages::{approvals, person};
use super::shell::{Page, Tab, title};
use super::visit::{Answer, Visit};
use super::words;
use crate::leader_desk::waiting_payload;
use crate::problem::{Problem, Result};
use crate::store::mailbox::MAX_NOTE;
use crate::store::{Phone, tokens};

// Suggestions.

pub fn send_suggestion(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let signature = match visit.has("signature") {
        true => {
            visit.confirm()?;
            Some(visit.signature()?)
        }
        false => None,
    };
    let note = visit.form("note");
    visit
        .desk()
        .suggest(visit.me()?, &phone, visit.payload()?, signature, note)?;
    visit.say(match visit.leads() {
        true => format!(
            "Sent. {} will see it at the phone's next sync.",
            phone.alias
        ),
        false => "Sent to your phone. Accept it there.".into(),
    });
    Ok(to(&phone))
}

pub fn take_back(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let me = visit.me()?;
    let item = visit.path("item")?;
    let open = visit.group.mailbox.open(&phone.id)?;
    let sent = open
        .iter()
        .find(|sent| sent.item.id == item)
        .ok_or_else(|| Problem::plain("That was already answered."))?;
    let own = sent.item.from.as_ref() == Some(&me.id)
        || (sent.by_member && phone.account.as_ref() == Some(&me.id));
    if !own && !visit.is_admin() {
        return Err(Problem::NotFound);
    }
    visit.group.mailbox.take_back(&phone.id, item)?;
    visit.say("Taken back. If the phone has it already, it goes away at the next sync.");
    Ok(to(&phone))
}

fn to(phone: &Phone) -> Answer {
    Answer::Go(format!("/phones/{}", phone.id))
}

/// What changes, each with whether it tightens or loosens.
pub fn changes(changes: &[Change]) -> Html {
    html! {
        ul.changes {
            @for change in changes {
                li {
                    @if change.tightening { (tag("Tightens", Tone::Held)) } @else { (tag("Loosens", Tone::Loosening)) }
                    span { (capital(&change.text)) }
                }
            }
        }
    }
}

pub fn when_it_applies(phone: &Phone, tightening: bool) -> String {
    if !phone.is_armed() {
        return "This phone is not armed, so it applies without a delay once everyone it needs has approved.".into();
    }
    if tightening {
        return "It only adds protection, so it applies as soon as it is accepted on the phone."
            .into();
    }
    let delay = phone.config().map_or("the delay", Config::tier_duration);
    format!(
        "It loosens protection. Once accepted, it needs the partners the phone's rule asks for, then waits {delay}. The owner can cancel it at any time."
    )
}

// Approving.

pub fn waiting_page(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let back = link(
        &format!("/phones/{}", phone.id),
        format!("Back to {}", phone.alias),
        Weight::Raised,
    );
    let waiting = phone.status().and_then(|status| status.waiting.as_ref());
    let (Some(payload), Some(waiting)) = (waiting_payload(&phone), waiting) else {
        let page = Page {
            small: true,
            ..Page::new("Nothing is waiting", Tab::Phones)
        };
        return page.show(
            visit,
            html! {
                section.island {
                    p { "No change is waiting for approval on " (phone.alias) "." }
                    div.actions { (back) }
                }
            },
        );
    };
    let what = match bundle::parse_payload(&payload) {
        Err(_) => {
            html! { p { "This server cannot read this change. Look at it in the QuitLock desktop app." } }
        }
        Ok(parsed) => html! {
            (what_it_does(visit, &phone, &parsed.body)?)
            details {
                summary { "What is signed" }
                (muted(format!("Type {}, in QuitLock's own bundle format.", parsed.body.bundle_type().as_str())))
                code.well { (String::from_utf8_lossy(&payload)) }
            }
            (muted(html! { "Expires " (moment(parsed.expires as i64)) }))
        },
    };
    let approve = match visit.leads() {
        false => html! {},
        true => approve_form(visit, &phone, &payload)?,
    };
    let heading = format!("A change waits on {}", phone.alias);
    let page = Page {
        heading: false,
        ..Page::new(&heading, Tab::Phones)
    };
    page.show(
        visit,
        html! {
            (title(&heading, html! { div.actions { (back) } }))
            div.islands {
                (banded("Waiting for approval", html! {
                    h2 { (capital(status::waiting_kind_text(&waiting.kind))) }
                    (what)
                }))
                (island("Approvals", html! {
                    (approvals(visit, &phone, waiting)?)
                    (approve)
                }))
            }
        },
    )
}

fn approve_form(visit: &Visit, phone: &Phone, payload: &[u8]) -> Result<Html> {
    if let Some(why) = visit.desk().problem_with_approving(visit.me()?, phone)? {
        return Ok(muted(why));
    }
    let action = format!("/phones/{}/approve", phone.id);
    let shown = hex::encode(tokens::sha256(payload));
    Ok(html! {
        (needs_script())
        (signs(visit, &action, payload, html! {
            (hidden("shown", &shown))
            div.actions { (button("Approve", Weight::Held)) }
        }))
        (muted(format!(
            "Your browser signs exactly this change with your key. The phone collects it at its next sync. If you disagree, talk to {}: without your approval it goes nowhere.",
            phone.alias
        )))
    })
}

fn what_it_does(visit: &Visit, phone: &Phone, body: &Body) -> Result<Html> {
    Ok(match body {
        Body::Config { config, replaces } => {
            let current = match replaces {
                Some(replaces) => Config::from_value(replaces).ok(),
                None => phone.config().cloned(),
            };
            match (current, Config::from_value(config)) {
                (Some(current), Ok(proposed)) => html! {
                    (changes(&config::diff(&current, &proposed)))
                    p { (when_it_applies(phone, config::is_tightening(&current, &proposed))) }
                },
                _ => html! {
                    p { "This server cannot read these settings. Look at them in the QuitLock desktop app." }
                },
            }
        }
        Body::KeyAdd { public_key, role } => html! {
            p { @if *role == KeyRole::Partner { "Makes this person a partner:" } @else { "Lets this key speak for the owner:" } }
            (person(visit, public_key)?)
        },
        Body::KeyRemove { public_key, role } => html! {
            p { @if *role == KeyRole::Partner { "This person is a partner no more:" } @else { "This key speaks for the owner no more:" } }
            (person(visit, public_key)?)
        },
        Body::PartnerRemove { public_key: None } => {
            html! { p { "Removes the partner. The owner alone then decides." } }
        }
        Body::PartnerRemove {
            public_key: Some(key),
        } => html! {
            p { "This person is a partner no more:" }
            (person(visit, key)?)
        },
        Body::SetRule { rule } => html! {
            p { "Changes what the partners' approval is needed for:" }
            ul { @for line in words::rule(rule) { li { (line) } } }
        },
        Body::Exit => html! {
            p { strong { "Removes QuitLock from this phone." } " All protection ends when the delay is over." }
        },
        Body::Update { .. } | Body::PhoneSecret { .. } | Body::Enrol { .. } => {
            html! { p { "The owner decides this alone." } }
        }
    })
}

pub fn approve(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    visit.confirm()?;
    let shown = visit
        .bytes("shown")
        .ok_or_else(|| Problem::plain("This page is not complete. Reload it."))?;
    visit
        .desk()
        .approve(visit.me()?, &phone, &shown, visit.signature()?)?;
    visit.say(format!(
        "Approved. {}'s phone collects it at its next sync.",
        phone.alias
    ));
    Ok(to(&phone))
}

// Becoming a partner.

pub fn partner_page(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let me = visit.me()?;
    if me.public_key.is_none() {
        return Ok(Answer::Go("/account/key".into()));
    }
    let content = if phone.has_partner(visit.my_key()) {
        muted("You are a partner on this phone.")
    } else if visit.desk().has_asked(me, &phone)? {
        muted("You have asked. It is waiting on the phone.")
    } else {
        let action = format!("/phones/{}/partner", phone.id);
        let payload = visit.desk().partner_payload(&phone, me)?;
        html! {
            (needs_script())
            (signs(visit, &action, &payload, html! {
                div.actions {
                    (button(format!("Ask {}", phone.alias), Weight::Held))
                    (link(&format!("/phones/{}", phone.id), "Cancel", Weight::Raised))
                }
            }))
        }
    };
    let heading = format!("Become a partner on {}", phone.alias);
    let page = Page {
        small: true,
        ..Page::new(&heading, Tab::Phones)
    };
    page.show(
        visit,
        html! {
            @if !phone.partner_keys().is_empty() && phone.is_armed() {
                (notice(Tone::Waiting, "This phone is armed and has a partner already. Another one counts as loosening: it needs the present partners' approval and the full delay, and only one change can wait at a time."))
            }
            section.island {
                p { "Partners approve what loosens protection. " (phone.alias) " sees who you are, with your key's fingerprint, and decides on the phone." }
                (content)
            }
        },
    )
}

pub fn ask_to_be_partner(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    visit.confirm()?;
    visit
        .desk()
        .become_partner(visit.me()?, &phone, &visit.signed()?)?;
    visit.say(format!(
        "Asked. {} will see it at the phone's next sync.",
        phone.alias
    ));
    Ok(to(&phone))
}

// Asking for an app log, and removing a phone.

pub fn ask_log_page(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let at = format!("/phones/{}", phone.id);
    let heading = format!("Ask for {}'s app log", phone.alias);
    let page = Page {
        small: true,
        ..Page::new(&heading, Tab::Phones)
    };
    page.show(
        visit,
        html! {
            section.island {
                p { "QuitLock's log helps to find out why something does not work. " (phone.alias) " gets a request on the phone and decides whether to send it." }
                (sends(&format!("{at}/ask-log"), html! {
                    (Field { required: false, max: Some(MAX_NOTE), ..Field::new("note", "Say why") })
                    div.actions {
                        (button("Ask", Weight::Held))
                        (link(&at, "Cancel", Weight::Raised))
                    }
                }))
            }
        },
    )
}

pub fn ask_log(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    visit
        .desk()
        .ask_for_log(visit.me()?, &phone, visit.form("note"))?;
    visit.say(format!(
        "Asked. {} will see it at the phone's next sync.",
        phone.alias
    ));
    Ok(to(&phone))
}

pub fn remove_page(visit: &mut Visit) -> Result<Answer> {
    let phone = visit.phone()?;
    let at = format!("/phones/{}", phone.id);
    let heading = format!("Remove {}?", phone.alias);
    let page = Page {
        small: true,
        ..Page::new(&heading, Tab::Phones)
    };
    page.show(
        visit,
        html! {
            section.island {
                p { "This deletes the history, settings and app logs " (phone.alias) "'s phone has sent, and their account here. It cannot be undone." }
                p { "The phone keeps its protection and its partners. To join again, " (phone.alias) " asks again from the phone." }
                (sends(&format!("{at}/remove"), html! {
                    (password_again(visit))
                    div.actions {
                        (button(format!("Remove {}", phone.alias), Weight::Plain))
                        (link(&at, "Cancel", Weight::Raised))
                    }
                }))
            }
        },
    )
}

pub fn remove(visit: &mut Visit) -> Result<Answer> {
    visit.confirm()?;
    let phone = visit.phone()?;
    visit.group.phones.remove(&phone.id)?;
    visit.say(format!(
        "{} is removed, with everything the phone had sent.",
        phone.alias
    ));
    Ok(Answer::Go("/phones".into()))
}
