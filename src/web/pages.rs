//! Every page and form, and who may open each.

use super::visit::{Answer, Visit};
use super::{
    account_pages as account, change_pages as change, editor, leader_pages as leaders,
    phone_pages as phones, server_pages as server, sign_in_pages as sign_in,
};
use crate::problem::Result;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Anyone,
    SignedIn,
    Leaders,
    Admins,
}

/// A page, or what is done with a form.
type Act = fn(&mut Visit) -> Result<Answer>;

/// Where a problem in plain words is shown: on this page as a notice, or with
/// None on a page of its own.
type Back = fn(&Visit) -> Option<String>;

pub struct Route {
    pub path: &'static str,
    pub who: Who,
    /// Whether it takes a form rather than showing a page.
    pub is_form: bool,
    pub answer: Act,
    pub back: Back,
}

impl Route {
    pub const fn page(path: &'static str, who: Who, answer: Act) -> Route {
        Route {
            path,
            who,
            is_form: false,
            answer,
            back: |_| None,
        }
    }

    const fn form(path: &'static str, who: Who, back: Back, answer: Act) -> Route {
        Route {
            path,
            who,
            is_form: true,
            answer,
            back,
        }
    }
}

fn to_home(_: &Visit) -> Option<String> {
    Some("/".into())
}

fn to_sign_in(_: &Visit) -> Option<String> {
    Some("/sign-in".into())
}

fn to_requests(_: &Visit) -> Option<String> {
    Some("/requests".into())
}

fn to_leaders(_: &Visit) -> Option<String> {
    Some("/leaders".into())
}

fn to_account(_: &Visit) -> Option<String> {
    Some("/account".into())
}

fn to_key(_: &Visit) -> Option<String> {
    Some("/account/key".into())
}

fn to_server(_: &Visit) -> Option<String> {
    Some("/server".into())
}

fn to_phone(visit: &Visit) -> Option<String> {
    Some(format!("/phones/{}", visit.path("phone").ok()?))
}

fn to_waiting(visit: &Visit) -> Option<String> {
    Some(to_phone(visit)? + "/waiting")
}

fn to_partner(visit: &Visit) -> Option<String> {
    Some(to_phone(visit)? + "/partner")
}

fn to_remove(visit: &Visit) -> Option<String> {
    Some(to_phone(visit)? + "/remove")
}

fn to_leader(visit: &Visit) -> Option<String> {
    Some(format!("/leaders/{}", visit.path("leader").ok()?))
}

use Who::{Admins, Anyone, Leaders, SignedIn};

pub static ROUTES: &[Route] = &[
    Route::page("/", Anyone, sign_in::home),
    Route::page("/sign-in", Anyone, sign_in::sign_in_page),
    Route::form("/sign-in", Anyone, to_home, sign_in::sign_in),
    Route::page("/code", Anyone, sign_in::code_page),
    Route::form("/code", Anyone, to_home, sign_in::use_code),
    Route::page("/invite/{token}", Anyone, sign_in::invite_page),
    Route::form(
        "/invite/{token}",
        Anyone,
        to_sign_in,
        sign_in::accept_invite,
    ),
    Route::form("/sign-out", Anyone, to_home, sign_in::sign_out),
    //
    Route::page("/phones", Leaders, phones::list),
    // These check that a member asks only about their own phone (Visit::phone).
    Route::page("/phones/{phone}", SignedIn, phones::one),
    Route::page("/phones/{phone}/history", SignedIn, phones::history),
    Route::page(
        "/phones/{phone}/history.jsonl",
        SignedIn,
        phones::history_file,
    ),
    Route::page("/phones/{phone}/logs/{log}", SignedIn, phones::app_log),
    Route::page("/phones/{phone}/suggest", SignedIn, editor::edit_page),
    Route::form(
        "/phones/{phone}/suggest",
        SignedIn,
        to_phone,
        editor::review_page,
    ),
    Route::form(
        "/phones/{phone}/suggestions",
        SignedIn,
        to_phone,
        change::send_suggestion,
    ),
    Route::form(
        "/phones/{phone}/items/{item}/take-back",
        SignedIn,
        to_phone,
        change::take_back,
    ),
    Route::page("/phones/{phone}/waiting", SignedIn, change::waiting_page),
    //
    Route::form(
        "/phones/{phone}/approve",
        Leaders,
        to_waiting,
        change::approve,
    ),
    Route::page("/phones/{phone}/partner", Leaders, change::partner_page),
    Route::form(
        "/phones/{phone}/partner",
        Leaders,
        to_partner,
        change::ask_to_be_partner,
    ),
    Route::page("/phones/{phone}/ask-log", Leaders, change::ask_log_page),
    Route::form(
        "/phones/{phone}/ask-log",
        Leaders,
        to_phone,
        change::ask_log,
    ),
    Route::page("/phones/{phone}/remove", Leaders, change::remove_page),
    Route::form("/phones/{phone}/remove", Leaders, to_remove, change::remove),
    //
    Route::page("/requests", Leaders, leaders::requests_page),
    Route::form(
        "/requests/{phone}/accept",
        Leaders,
        to_requests,
        leaders::accept,
    ),
    Route::form(
        "/requests/{phone}/decline",
        Leaders,
        to_requests,
        leaders::decline,
    ),
    //
    Route::page("/leaders", SignedIn, leaders::list),
    Route::form("/leaders/invite", Admins, to_leaders, leaders::invite),
    Route::page("/leaders/{leader}", Admins, leaders::one),
    Route::form("/leaders/{leader}", Admins, to_leader, leaders::save),
    Route::form(
        "/leaders/{leader}/link",
        Admins,
        to_leader,
        leaders::new_link,
    ),
    Route::form(
        "/leaders/{leader}/remove",
        Admins,
        to_leader,
        leaders::remove,
    ),
    //
    Route::page("/account", SignedIn, account::page),
    Route::form("/account/name", SignedIn, to_account, account::save_name),
    Route::form(
        "/account/password",
        SignedIn,
        to_account,
        account::change_password,
    ),
    Route::page("/account/key", Leaders, account::key_page),
    Route::form("/account/confirm", Leaders, to_key, account::confirm),
    Route::form("/account/key", Leaders, to_key, account::save_key),
    //
    Route::page("/server", Admins, server::page),
    Route::form("/server", Admins, to_server, server::save),
    Route::page("/server/log", Admins, server::log),
];
