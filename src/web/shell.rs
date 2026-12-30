//! What surrounds every page: its head, the header with the group's name, the
//! rail of pages (tabs along the bottom on a phone) and the line at the end.

use maud::{DOCTYPE, Html, ToHtml, html};

use super::parts::{Icon, Tone, Weight, button, link, notice, sends};
use super::visit::{Answer, Visit};
use crate::problem::Result;
use crate::settings::VERSION;

/// Where a page belongs in the rail.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Phones,
    Requests,
    Leaders,
    Server,
    Account,
    None,
}

/// A page about to be answered with.
pub struct Page<'p> {
    pub title: &'p str,
    pub tab: Tab,
    /// What went wrong with the form this page answers. The page then has
    /// status 400.
    pub problem: Option<&'p str>,
    /// Off for a page whose first island is its title.
    pub heading: bool,
    /// For a page with a form and little else: narrower, in the middle.
    pub small: bool,
}

impl<'p> Page<'p> {
    pub fn new(title: &'p str, tab: Tab) -> Page<'p> {
        Page {
            title,
            tab,
            problem: None,
            heading: true,
            small: false,
        }
    }

    pub fn small(title: &'p str) -> Page<'p> {
        Page {
            small: true,
            ..Page::new(title, Tab::None)
        }
    }

    pub fn show(self, visit: &Visit, content: Html) -> Result<Answer> {
        let left = visit.take_notice();
        let group = visit.group.about.name()?;
        let body = html! {
            @if let Some(left) = left {
                (notice(if left.good { Tone::Held } else { Tone::Loosening }, left.text))
            }
            @if let Some(problem) = self.problem { (notice(Tone::Loosening, problem)) }
            @if self.heading { header.title { h1 { (self.title) } } }
            (content)
        };
        let frame = Frame {
            title: self.title,
            group: &group,
            source: &visit.group.settings.source,
            around: around(visit, self.tab)?,
            small: self.small,
        };
        Ok(Answer::Page {
            html: frame.around(body),
            status: if self.problem.is_some() { 400 } else { 200 },
        })
    }
}

/// A page that says what went wrong. Works without a visit, for requests
/// refused before there is one.
pub fn problem_page(source: &str, visit: Option<&Visit>, title: &str, text: &str) -> String {
    // Without the rail if that cannot be made either.
    let around = visit
        .and_then(|visit| around(visit, Tab::None).ok())
        .unwrap_or_default();
    let frame = Frame {
        title,
        group: "QuitLock Circle",
        source,
        around,
        small: true,
    };
    frame.around(html! {
        header.title { h1 { (title) } }
        section.island {
            p { (text) }
            div.actions { (link("/", "Back to the start", Weight::Raised)) }
        }
    })
}

struct Frame<'f> {
    title: &'f str,
    group: &'f str,
    source: &'f str,
    around: Around,
    small: bool,
}

/// What a person signed in has around each page.
#[derive(Default)]
struct Around {
    rail: Option<Html>,
    sign_out: Option<Html>,
}

impl Frame<'_> {
    fn around(&self, content: Html) -> String {
        let page = html! {
            (DOCTYPE)
            html lang="en" {
                head {
                    meta charset="utf-8";
                    title { (self.title) " · " (self.group) }
                    meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover";
                    meta name="color-scheme" content="light dark";
                    meta name="theme-color" content="#E6E3F0" media="(prefers-color-scheme: light)";
                    meta name="theme-color" content="#0E0D12" media="(prefers-color-scheme: dark)";
                    meta name="robots" content="noindex";
                    link rel="icon" href="/assets/icon.svg";
                    link rel="stylesheet" href="/assets/base.css";
                    link rel="stylesheet" href="/assets/parts.css";
                    script type="module" src="/assets/circle.js" {}
                }
                body.railed[self.around.rail.is_some()] {
                    a.skip href="#main" { "Skip to the page" }
                    header.top {
                        a.brand href="/" {
                            img src="/assets/logo.svg" alt="" width="38" height="38";
                            span { (self.group) }
                        }
                        @if let Some(sign_out) = &self.around.sign_out { (sign_out) }
                    }
                    @if let Some(rail) = &self.around.rail { (rail) }
                    main #main .small[self.small] { (content) }
                    footer {
                        p { "The phone decides. Nothing here can change one unless its member accepts it there." }
                        p {
                            "QuitLock Circle " (VERSION) " · "
                            // The licence's offer of the source, to everyone who can open a page.
                            a href=(self.source) { "Source code" }
                            " (AGPL-3.0)"
                        }
                    }
                }
            }
        };
        page.into_string()
    }
}

fn around(visit: &Visit, tab: Tab) -> Result<Around> {
    let Some(me) = &visit.account else {
        return Ok(Around::default());
    };
    let asking = match me.role.leads() {
        true => visit.group.phones.asking()?.len(),
        false => 0,
    };
    let item = |to: &str, icon: Icon, name: &str, own: Tab, count: usize| {
        html! {
            a href=(to) aria-current=[(own == tab).then_some("page")] {
                (icon)
                span { (name) }
                @if count > 0 { span.count { (count) span.unseen { " asking" } } }
            }
        }
    };
    let rail = html! {
        nav.rail aria-label="Pages" {
            @if me.role.leads() {
                (item("/phones", Icon::Phone, "Phones", Tab::Phones, 0))
                (item("/requests", Icon::Ask, "Requests", Tab::Requests, asking))
            } @else {
                (item("/", Icon::Phone, "My phone", Tab::Phones, 0))
            }
            (item("/leaders", Icon::People, "Leaders", Tab::Leaders, 0))
            @if visit.is_admin() { (item("/server", Icon::Settings, "Server", Tab::Server, 0)) }
            (item("/account", Icon::Person, "Account", Tab::Account, 0))
        }
    };
    let sign_out = html! {
        div.me {
            span { (me.nickname) }
            (sends("/sign-out", button("Sign out", Weight::Raised)))
        }
    };
    Ok(Around {
        rail: Some(rail),
        sign_out: Some(sign_out),
    })
}

/// A page's title with a few words under it, in an island of its own.
pub fn title(title: impl ToHtml, more: Html) -> Html {
    html! {
        header.title {
            h1 { (title) }
            (more)
        }
    }
}
