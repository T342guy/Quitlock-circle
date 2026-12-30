//! Getting in: with a password, with a code from the phone, or with a link
//! from an admin.

use maud::{Html, html};
use quitlock_core::circle::Role;
use quitlock_core::circle::names::{self, MAX_NICKNAME};

use super::parts::{Field, Tone, Weight, button, island, notice, sends};
use super::shell::Page;
use super::visit::{Answer, Visit};
use crate::meters;
use crate::problem::{Problem, Result};
use crate::store::passwords;
use crate::store::{Account, Invite};

/// Where someone starts: a leader at the phones, a member at their own.
pub fn home(visit: &mut Visit) -> Result<Answer> {
    let Some(me) = &visit.account else {
        return Ok(Answer::Go("/sign-in".into()));
    };
    if me.role.leads() {
        return Ok(Answer::Go("/phones".into()));
    }
    let phone = visit.group.phones.of_account(&me.id)?;
    let phone = phone.ok_or(Problem::NotFound)?;
    Ok(Answer::Go(format!("/phones/{}", phone.id)))
}

pub fn sign_in_page(visit: &mut Visit) -> Result<Answer> {
    match visit.account {
        Some(_) => home(visit),
        None => show_sign_in(visit, None),
    }
}

fn show_sign_in(visit: &Visit, problem: Option<&str>) -> Result<Answer> {
    let has_admin = visit.group.accounts.has_admin()?;
    let page = Page {
        problem,
        ..Page::small("Sign in")
    };
    page.show(
        visit,
        html! {
            @if !has_admin {
                (notice(Tone::Waiting, html! {
                    "This server has no admin yet. On the computer it runs on, use "
                    code { "quitlock-circle admin-link" }
                    " and open the link it prints."
                }))
            }
            section.island {
                (sends("/sign-in", html! {
                    (Field {
                        value: visit.form("nickname"),
                        complete: "username",
                        max: Some(MAX_NICKNAME),
                        ..Field::new("nickname", "Alias or nickname")
                    })
                    (Field::password("password", "Password", "current-password"))
                    (button("Sign in", Weight::Held))
                }))
                p { a href="/code" { "First time here, or forgot your password?" } }
            }
        },
    )
}

pub fn sign_in(visit: &mut Visit) -> Result<Answer> {
    match try_sign_in(visit) {
        Err(Problem::Plain(why)) => show_sign_in(visit, Some(&why)),
        done => done,
    }
}

fn try_sign_in(visit: &mut Visit) -> Result<Answer> {
    visit.site.attempt(&visit.asked.caller)?;
    let nickname = visit.form("nickname");
    // By the name typed, so that an unknown name waits just as a known one does.
    let key = format!("{} {}", visit.asked.caller, typed_name(nickname));
    visit.site.guard(&key)?;
    let found = visit.group.accounts.named(nickname)?;
    let stored = match &found {
        Some(account) => visit.group.accounts.password(&account.id)?,
        None => None,
    };
    let right = visit
        .group
        .passwords
        .matches(stored.as_ref(), visit.form("password"))?;
    let Some(account) = found.filter(|_| right) else {
        visit.site.guesses.failed(&key);
        meters::SIGN_INS_FAILED.add();
        return Err(Problem::plain("That name and password do not match."));
    };
    visit.site.guesses.worked(&key);
    meters::SIGN_INS.add();
    visit.sign_in(&account.id)?;
    Ok(Answer::Go("/".into()))
}

/// A name as typed, short enough to remember.
fn typed_name(nickname: &str) -> String {
    names::key(nickname).chars().take(MAX_NICKNAME).collect()
}

pub fn sign_out(visit: &mut Visit) -> Result<Answer> {
    visit.sign_out()?;
    Ok(Answer::Go("/sign-in".into()))
}

pub fn code_page(visit: &mut Visit) -> Result<Answer> {
    show_code(visit, None)
}

fn show_code(visit: &Visit, problem: Option<&str>) -> Result<Answer> {
    let page = Page {
        problem,
        ..Page::small("Set your password")
    };
    page.show(
        visit,
        html! {
            (island("Members", html! {
                p { "Your phone can give you a code that lets you choose a password here." }
                ol {
                    li { "On your phone, open QuitLock and go to your group." }
                    li { "Tap Get a sign-in code. It works once, for an hour." }
                    li { "Type it here." }
                }
                (sends("/code", html! {
                    (Field {
                        value: visit.form("nickname"),
                        hint: "The name you gave when you joined.",
                        complete: "username",
                        max: Some(MAX_NICKNAME),
                        ..Field::new("nickname", "Alias")
                    })
                    (Field {
                        value: visit.form("code"),
                        max: Some(20),
                        ..Field::new("code", "Code from your phone")
                    })
                    (new_password())
                    (button("Set password and sign in", Weight::Held))
                }))
            }))
            (island("Leaders", html! {
                p { "Ask an admin of your group for a new password link." }
            }))
        },
    )
}

pub fn use_code(visit: &mut Visit) -> Result<Answer> {
    match try_code(visit) {
        Err(Problem::Plain(why)) => show_code(visit, Some(&why)),
        done => done,
    }
}

fn try_code(visit: &mut Visit) -> Result<Answer> {
    visit.site.attempt(&visit.asked.caller)?;
    let nickname = visit.form("nickname");
    let key = format!("{} code {}", visit.asked.caller, typed_name(nickname));
    visit.site.guard(&key)?;
    let password = chosen_password(visit, nickname)?;
    let account = visit.group.accounts.named(nickname)?;
    let works = match &account {
        Some(account) => visit
            .group
            .phones
            .use_code(&account.id, visit.form("code"))?,
        None => false,
    };
    let Some(account) = account.filter(|_| works) else {
        visit.site.guesses.failed(&key);
        return Err(Problem::plain(
            "That code does not work for that name. Check both, or get a new code from the phone.",
        ));
    };
    visit.site.guesses.worked(&key);
    let password = visit.group.passwords.create(password)?;
    visit.group.accounts.set_password(&account.id, &password)?;
    visit.sign_in(&account.id)?;
    visit.say("Your password is set.");
    Ok(Answer::Go("/".into()))
}

/// The link in the path, and for someone locked out, whose it is.
fn invited(visit: &Visit) -> Result<(Invite, Option<Account>)> {
    let invite = visit.group.access.invited(visit.path("token")?)?;
    let invite = invite.ok_or_else(|| {
        Problem::plain("This link has been used, or it is too old. Ask an admin for a new one.")
    })?;
    let existing = match &invite.account {
        Some(id) => Some(visit.group.accounts.find(id)?.ok_or(Problem::NotFound)?),
        None => None,
    };
    Ok((invite, existing))
}

pub fn invite_page(visit: &mut Visit) -> Result<Answer> {
    show_invite(visit, None)
}

fn show_invite(visit: &Visit, problem: Option<&str>) -> Result<Answer> {
    let (invite, existing) = invited(visit)?;
    let title = match existing {
        Some(_) => "Set a new password".to_string(),
        None => format!("Welcome to {}", visit.group.about.name()?),
    };
    let role = match invite.role {
        Role::Admin => "an admin",
        _ => "a leader",
    };
    let page = Page {
        problem,
        ..Page::small(&title)
    };
    page.show(
        visit,
        html! {
            section.island {
                @match &existing {
                    Some(account) => p { "This sets a new password for " (account.full_name()) "." }
                    None => p { "You are invited to join as " (role) ". Pick the name your members will see, here and on their phones." }
                }
                (sends(&format!("/invite/{}", visit.path("token")?), html! {
                    @if existing.is_none() {
                        (Field {
                            value: visit.form("nickname"),
                            hint: "You can change it later.",
                            complete: "username",
                            max: Some(MAX_NICKNAME),
                            ..Field::new("nickname", "Your nickname")
                        })
                    }
                    (new_password())
                    (button(if existing.is_none() { "Create my account" } else { "Set password and sign in" }, Weight::Held))
                }))
            }
        },
    )
}

pub fn accept_invite(visit: &mut Visit) -> Result<Answer> {
    match try_invite(visit) {
        // While the link still works, the form is worth filling in again.
        Err(Problem::Plain(why)) if invited(visit).is_ok() => show_invite(visit, Some(&why)),
        done => done,
    }
}

fn try_invite(visit: &mut Visit) -> Result<Answer> {
    visit.site.attempt(&visit.asked.caller)?;
    let group = visit.group;
    let (invite, existing) = invited(visit)?;
    let is_new = existing.is_none();
    let nickname = visit.form("nickname");
    let name = existing
        .as_ref()
        .map_or(nickname, |account| &account.nickname);
    let password = group.passwords.create(chosen_password(visit, name)?)?;
    let account = group.db.tx(|_| {
        // The link is used up only if everything else works too.
        if !group.access.use_invite(visit.path("token")?)? {
            return Err(Problem::plain("This link has just been used."));
        }
        match existing {
            Some(account) => {
                group.accounts.set_password(&account.id, &password)?;
                Ok(account)
            }
            None => group
                .accounts
                .create(invite.role, nickname, Some(&password)),
        }
    })?;
    visit.sign_in(&account.id)?;
    visit.say(match is_new {
        true => "Welcome. Next, make your key.",
        false => "Your password is set.",
    });
    let next = match account.public_key {
        Some(_) => "/",
        None => "/account/key",
    };
    Ok(Answer::Go(next.into()))
}

pub fn new_password() -> Html {
    let hint = format!(
        "At least {} characters. A few words in a row work well.",
        passwords::MIN
    );
    html! {
        (Field {
            hint: &hint,
            max: Some(passwords::MAX),
            ..Field::password("new", "New password", "new-password")
        })
        (Field {
            max: Some(passwords::MAX),
            ..Field::password("again", "New password again", "new-password")
        })
    }
}

/// The new password in this form, if it will do for `nickname`.
pub fn chosen_password<'v>(visit: &'v Visit, nickname: &str) -> Result<&'v str> {
    let password = visit.form("new");
    if let Some(why) = passwords::problem(password, nickname) {
        return Err(Problem::Plain(why));
    }
    if password != visit.form("again") {
        return Err(Problem::plain("The two passwords are not the same."));
    }
    Ok(password)
}
