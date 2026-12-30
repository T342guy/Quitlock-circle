//! A person's own account: their name, their password, and a leader's key.

use maud::{Html, html};
use quitlock_core::circle::names::MAX_NICKNAME;

use super::parts::{
    Field, Tone, Weight, button, fact, fingerprint, for_whom, hidden, island, labelled, link,
    muted, needs_script, notice, problem_line, sends,
};
use super::shell::{Page, Tab, title};
use super::sign_in_pages::{chosen_password, new_password};
use super::visit::{Answer, Visit};
use crate::key_proof;
use crate::problem::{Problem, Result};
use crate::store::Account;

/// A leader without a key can look, but cannot accept, suggest or approve.
pub fn key_reminder(me: &Account) -> Html {
    html! {
        @if me.role.leads() && me.public_key.is_none() {
            (notice(Tone::Waiting, html! {
                "You have no key yet, so you cannot accept phones or approve changes. "
                a href="/account/key" { "Make your key" }
            }))
        }
    }
}

pub fn page(visit: &mut Visit) -> Result<Answer> {
    let me = visit.me()?;
    let page = Page {
        heading: false,
        ..Page::new("Your account", Tab::Account)
    };
    page.show(
        visit,
        html! {
            (title("Your account", html! { p { (me.full_name()) } }))
            (key_reminder(me))
            div.islands {
                (island(if me.role.leads() { "Nickname" } else { "Alias" }, html! {
                    (sends("/account/name", html! {
                        (Field {
                            value: &me.nickname,
                            max: Some(MAX_NICKNAME),
                            ..Field::new("nickname", "What people see")
                        })
                        (button("Save", Weight::Raised))
                    }))
                    @if me.role.leads() { (muted("Your title is set by an admin.")) }
                }))
                @if let Some(key) = &me.public_key {
                    (island("Your key", html! {
                        dl.facts { (fact("Fingerprint", fingerprint(key))) }
                        div.actions { (link("/account/key", "Look after your key", Weight::Raised)) }
                    }))
                }
                (island("Password", html! {
                    (sends("/account/password", html! {
                        (for_whom(visit))
                        (Field::password("current", "Password now", "current-password"))
                        (new_password())
                        (button("Change it", Weight::Raised))
                    }))
                    (muted("Every other browser is signed out."))
                }))
            }
        },
    )
}

pub fn save_name(visit: &mut Visit) -> Result<Answer> {
    let me = visit.me()?;
    visit
        .group
        .accounts
        .rename(&me.id, visit.form("nickname"))?;
    visit.say("Saved.");
    Ok(Answer::Go("/account".into()))
}

pub fn change_password(visit: &mut Visit) -> Result<Answer> {
    let me = visit.me()?.clone();
    visit.check_password(&me, visit.form("current"))?;
    let password = chosen_password(visit, &me.nickname)?;
    let password = visit.group.passwords.create(password)?;
    visit.group.accounts.set_password(&me.id, &password)?;
    visit.sign_in(&me.id)?;
    visit.say("Your password is changed.");
    Ok(Answer::Go("/account".into()))
}

/// Making a key, or bringing it back. All of it happens in the browser
/// (assets/circle.js): the server is given only the public half, and a proof
/// that the browser can sign with it.
pub fn key_page(visit: &mut Visit) -> Result<Answer> {
    if visit.must_confirm_for_key() {
        return ask_password(visit);
    }
    let me = visit.me()?;
    let proof = key_proof::words(&visit.group.settings.address, &me.id);
    let content = match &me.public_key {
        Some(key) => look_after(key),
        None => html! {
            section.island {
                p { "Your key signs what you approve. It is made in this browser and never sent to the server, which gets only the half that checks signatures." }
                (make_button())
            }
            (make_key())
        },
    };
    let page = Page {
        small: true,
        ..Page::new("Your key", Tab::Account)
    };
    page.show(
        visit,
        html! {
            (needs_script())
            div.stack #key data-key=(me.public_key.map(hex::encode).unwrap_or_default()) data-proof=(proof) {
                div #unsupported hidden {
                    (notice(Tone::Loosening, "This browser cannot keep a key. Use a current version of Firefox, Chrome, Edge or Safari, over https."))
                }
                (content)
            }
        },
    )
}

fn ask_password(visit: &Visit) -> Result<Answer> {
    let page = Page {
        small: true,
        ..Page::new("Your key", Tab::Account)
    };
    page.show(
        visit,
        html! {
            section.island {
                p { "Type your password to go on." }
                (sends("/account/confirm", html! {
                    (for_whom(visit))
                    (Field::password("password", "Your password", "current-password"))
                    (button("Go on", Weight::Held))
                }))
            }
        },
    )
}

/// The page of someone who has a key. The script shows the part that fits:
/// whether this browser has it or not.
fn look_after(key: &[u8; 32]) -> Html {
    html! {
        section.island #key-here hidden {
            h2 { "Here" }
            p { "This browser has your key and can sign with it." }
            dl.facts { (fact("Fingerprint", fingerprint(key))) }
            div.actions { button.raised #key-forget type="button" { "Remove it from this browser" } }
            (muted("Do this on a computer you share. Your recovery phrase brings the key back."))
        }
        section.island #key-restore hidden {
            h2 { "Bring your key to this browser" }
            p { "Type the 24 words of your recovery phrase. They stay in this browser." }
            (labelled("phrase", "Recovery phrase", "", html! {
                textarea #phrase rows="4" autocomplete="off" autocapitalize="none" spellcheck="false" {}
            }))
            (problem_line(Some("restore-problem")))
            div.actions { button.held #key-bring type="button" { "Bring it back" } }
        }
        section.island {
            details {
                summary { "Lost your phrase? Make a new key" }
                (notice(Tone::Waiting, "Phones know you by your present key. With a new one you must become a partner again on each of them, and on armed phones that waits out the delay."))
                (make_button())
            }
        }
        (make_key())
    }
}

fn make_button() -> Html {
    html! { div.actions { button.held #key-new type="button" { "Make my key" } } }
}

/// The steps of making a key, which the script shows one after the other.
fn make_key() -> Html {
    html! {
        section.island #key-words hidden {
            h2 { "Write these 24 words down" }
            p {
                strong { "On paper, in this order." }
                " They are your key. Whoever has them can approve as you, and nobody can bring them back if you lose them. QuitLock's desktop app reads them too."
            }
            ol.words #words {}
            div.actions { button.held #key-written type="button" { "I have written them down" } }
        }
        section.island #key-check hidden {
            h2 { "Check your paper" }
            form #key-form method="post" action="/account/key" {
                (hidden("public_key", ""))
                (hidden("proof", ""))
                @for i in 0..3 {
                    div.field {
                        // The script fills in which word each one asks for.
                        label for={ "check-" (i) } {}
                        // Without a name, a field is not sent: the words stay here.
                        input id={ "check-" (i) } type="text" autocomplete="off" autocapitalize="none" spellcheck="false";
                    }
                }
                (problem_line(Some("check-problem")))
                div.actions {
                    (button("Keep this key", Weight::Held))
                    button.raised #key-again type="button" { "Show the words again" }
                }
            }
        }
    }
}

pub fn confirm(visit: &mut Visit) -> Result<Answer> {
    visit.confirm_now()?;
    Ok(Answer::Go("/account/key".into()))
}

pub fn save_key(visit: &mut Visit) -> Result<Answer> {
    // Writing 24 words down takes a while: longer than for signing one change.
    if visit.took_too_long_for_key() {
        return Err(Problem::plain(
            "That took too long. Type your password and start again.",
        ));
    }
    let missing = || Problem::plain("The key did not arrive. Try again.");
    let key = visit.bytes("public_key").ok_or_else(missing)?;
    let proof = visit.bytes("proof").ok_or_else(missing)?;
    let me = visit.me()?;
    if !key_proof::holds(&visit.group.settings.address, &me.id, &key, &proof) {
        return Err(Problem::plain(
            "This browser could not sign with the new key. Try again, or use another browser.",
        ));
    }
    visit.group.accounts.set_key(&me.id, &key)?;
    visit.say("Your key is ready.");
    Ok(Answer::Go("/".into()))
}
