//! For leaders: phones asking to join, and the leaders themselves.

use maud::{Html, html};
use quitlock_core::circle::Role;
use quitlock_core::circle::names::{self, MAX_NICKNAME, MAX_TITLE};
use quitlock_core::inspect;

use super::account_pages::key_reminder;
use super::parts::{
    Field, Tone, Weight, ago, banded, button, choice, fact, fingerprint, island, link, muted,
    needs_script, notice, password_again, sends, signs,
};
use super::shell::{Page, Tab, title};
use super::visit::{Answer, Visit};
use crate::problem::{Problem, Result};
use crate::store::access::INVITE;
use crate::store::{Account, Phone};

// Phones asking to join.

pub fn requests_page(visit: &mut Visit) -> Result<Answer> {
    let asking = visit.group.phones.asking()?;
    let is_open = visit.group.about.is_open()?;
    let requests: Vec<Html> = asking
        .iter()
        .map(|phone| request(visit, phone))
        .collect::<Result<_>>()?;
    let page = Page {
        heading: false,
        ..Page::new("Requests to join", Tab::Requests)
    };
    page.show(
        visit,
        html! {
            (title("Requests to join", html! {
                @if asking.is_empty() {
                    p { "Nobody is asking right now." }
                    p { "To join, a member opens QuitLock on their phone, goes to Settings, taps Join a group and types " strong { (visit.group.settings.address.name) } "." }
                } @else {
                    p { "Ask each person to read you the code on their phone. Accept only if it is the same as here. That way you know it is their phone, and not someone using their name." }
                }
            }))
            (key_reminder(visit.me()?))
            @if !is_open {
                (notice(Tone::Idle, "New phones cannot ask to join right now. An admin can change that on the Server page."))
            }
            @if !asking.is_empty() { (needs_script()) }
            div.islands { @for request in &requests { (request) } }
        },
    )
}

fn request(visit: &Visit, phone: &Phone) -> Result<Html> {
    let me = visit.me()?;
    let before = visit.group.phones.member(&phone.device_id)?;
    let device: Vec<String> = [phone.device.name(), phone.device.system.clone()]
        .into_iter()
        .filter(|words| !words.is_empty())
        .collect();
    let action = |what: &str| format!("/requests/{}/{what}", phone.id);
    let accept = match me.public_key {
        None => html! {},
        Some(_) => {
            let payload = visit.desk().partner_payload(phone, me)?;
            signs(
                visit,
                &action("accept"),
                &payload,
                html! {
                    p { "Accepting lets the phone in and asks " (phone.alias) " to make you a partner on it." }
                    div.actions { (button(format!("Accept {}", phone.alias), Weight::Held)) }
                },
            )
        }
    };
    Ok(banded(
        "Asks to join",
        html! {
            h2 { (phone.alias) }
            p.join-code { (inspect::fingerprint(&phone.link_key)) }
            dl.facts {
                (fact("Phone", device.join(", ")))
                (fact("Asked", ago(phone.asked, visit.now())))
                @if let Some(before) = before {
                    (fact("Seen before", format!("This phone is in the group as {}. Accepting replaces its old link and keeps the account.", before.alias)))
                }
            }
            (accept)
            (sends(&action("decline"), button("Decline", Weight::Raised)))
        },
    ))
}

pub fn accept(visit: &mut Visit) -> Result<Answer> {
    visit.confirm()?;
    let id = visit.path("phone")?;
    visit.desk().accept(visit.me()?, id, &visit.signed()?)?;
    let phone = visit.group.phones.find(id)?.ok_or(Problem::NotFound)?;
    visit.say(format!(
        "{} is in. Their phone now asks them to make you a partner.",
        phone.alias
    ));
    Ok(Answer::Go(format!("/phones/{id}")))
}

pub fn decline(visit: &mut Visit) -> Result<Answer> {
    visit.desk().decline(visit.path("phone")?)?;
    visit.say("Declined. Nothing about that phone is kept.");
    Ok(Answer::Go("/requests".into()))
}

// Leaders.

pub fn list(visit: &mut Visit) -> Result<Answer> {
    let leaders = visit.group.accounts.leaders()?;
    let page = Page {
        heading: false,
        ..Page::new("Leaders", Tab::Leaders)
    };
    page.show(
        visit,
        html! {
            (title("Leaders", html! {
                p { "The name and title are for people to read. The role in brackets is what someone can really do here, and the fingerprint is what a phone checks." }
            }))
            section.island {
                ul.rows {
                    @for leader in &leaders {
                        li {
                            div {
                                strong { (leader.nickname) }
                                div { (leader.title_and_role()) }
                                @match &leader.public_key {
                                    Some(key) => (fingerprint(key)),
                                    None => span.muted { "No key yet" },
                                }
                            }
                            @if visit.is_admin() {
                                (link(&format!("/leaders/{}", leader.id), "Change", Weight::Raised))
                            }
                        }
                    }
                }
            }
            @if visit.is_admin() {
                (island("Invite a leader", html! {
                    p { "You get a link to send them. It works once, for a week." }
                    (sends("/leaders/invite", html! {
                        (role_choice(Role::Leader))
                        (password_again(visit))
                        (button("Make a link", Weight::Held))
                    }))
                }))
            }
        },
    )
}

fn role_choice(now: Role) -> Html {
    let options = [
        (
            Role::Leader,
            "Leader: sees every phone, suggests and approves",
        ),
        (
            Role::Admin,
            "Admin: a leader who also manages people and this server",
        ),
    ];
    let options = options.map(|(role, words)| (role.as_str(), words.to_string()));
    choice("role", "Role", now.as_str(), options)
}

fn typed_role(visit: &Visit) -> Result<Role> {
    Role::parse(visit.form("role"))
        .filter(|role| role.leads())
        .ok_or_else(|| Problem::plain("Pick a role."))
}

pub fn invite(visit: &mut Visit) -> Result<Answer> {
    visit.confirm()?;
    let token = visit
        .group
        .access
        .invite(typed_role(visit)?, None, INVITE)?;
    link_page(
        visit,
        "A link for a new leader",
        &token,
        "Send it to them, and only to them. Whoever opens it first gets the account. It works once, for a week.",
        "/leaders",
    )
}

fn link_page(visit: &Visit, title: &str, token: &str, words: &str, back: &str) -> Result<Answer> {
    let page = Page {
        small: true,
        ..Page::new(title, Tab::Leaders)
    };
    let address = &visit.group.settings.address.url;
    page.show(
        visit,
        html! {
            section.island {
                p { (words) }
                code.well { (address) "/invite/" (token) }
                (muted("It is shown only now. The server does not keep it."))
                div.actions { (link(back, "Done", Weight::Raised)) }
            }
        },
    )
}

/// The leader in the path.
fn leader(visit: &Visit) -> Result<Account> {
    visit
        .group
        .accounts
        .find(visit.path("leader")?)?
        .filter(|account| account.role.leads())
        .ok_or(Problem::NotFound)
}

pub fn one(visit: &mut Visit) -> Result<Answer> {
    let leader = leader(visit)?;
    let action = |what: &str| format!("/leaders/{}{what}", leader.id);
    let page = Page {
        heading: false,
        ..Page::new(&leader.nickname, Tab::Leaders)
    };
    page.show(
        visit,
        html! {
            (title(&leader.nickname, html! { p { (leader.title_and_role()) } }))
            div.islands {
                (island("Name and title", html! {
                    (sends(&action(""), html! {
                        (Field {
                            value: &leader.nickname,
                            max: Some(MAX_NICKNAME),
                            hint: "Members see it on their phones, with the old one beside it for a while.",
                            ..Field::new("nickname", "Nickname")
                        })
                        (Field {
                            value: &leader.title,
                            max: Some(MAX_TITLE),
                            hint: "Anything that suits your group, such as Youth pastor. The role always shows beside it.",
                            ..Field::new("title", "Title")
                        })
                        (role_choice(leader.role))
                        (password_again(visit))
                        (button("Save", Weight::Held))
                    }))
                }))
                (island("Locked out?", html! {
                    p { "A link that lets " (leader.nickname) " set a new password. It works once, for a week. Their key does not change." }
                    (sends(&action("/link"), html! {
                        (password_again(visit))
                        (button("Make a link", Weight::Raised))
                    }))
                }))
                (island("Remove", html! {
                    p { (leader.nickname) " can no longer sign in, and what they suggested is not delivered. They stay a partner on each phone until its owner removes them there." }
                    (sends(&action("/remove"), html! {
                        (password_again(visit))
                        (button(format!("Remove {}", leader.nickname), Weight::Plain))
                    }))
                }))
            }
        },
    )
}

pub fn save(visit: &mut Visit) -> Result<Answer> {
    visit.confirm()?;
    let accounts = &visit.group.accounts;
    let leader = leader(visit)?;
    visit.group.db.tx(|_| {
        accounts.rename(&leader.id, visit.form("nickname"))?;
        accounts.set_role(&leader.id, typed_role(visit)?)?;
        // Set last, and only if it was changed: a new role renames a title
        // that only said the old one.
        let title = visit.form("title");
        if names::title(title).as_ref() != Some(&leader.title) {
            accounts.set_title(&leader.id, title)?;
        }
        Ok(())
    })?;
    visit.say("Saved. Phones show it after their next sync.");
    Ok(Answer::Go("/leaders".into()))
}

pub fn new_link(visit: &mut Visit) -> Result<Answer> {
    visit.confirm()?;
    let leader = leader(visit)?;
    let access = &visit.group.access;
    let token = access.invite(leader.role, Some(&leader.id), INVITE)?;
    link_page(
        visit,
        &format!("A new password for {}", leader.nickname),
        &token,
        &format!(
            "Send it to {}, and only to them. It works once, for a week.",
            leader.nickname
        ),
        &format!("/leaders/{}", leader.id),
    )
}

pub fn remove(visit: &mut Visit) -> Result<Answer> {
    visit.confirm()?;
    let leader = leader(visit)?;
    visit.group.accounts.remove_leader(&leader.id)?;
    visit.say(format!("{} is removed.", leader.nickname));
    Ok(Answer::Go("/leaders".into()))
}
