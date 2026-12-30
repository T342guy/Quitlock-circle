//! The website and the phones' endpoint over HTTP. Pages are plain functions
//! from a visit to an answer (pages.rs lists them); everything about HTTP
//! itself is here.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{ConnectInfo, RawPathParams, Request, State};
use axum::http::header::{self, HeaderMap, HeaderName, HeaderValue};
use axum::http::{Method, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use parking_lot::Mutex;
use quitlock_core::circle::MAX_MESSAGE;
use tokio::task::spawn_blocking;
use tracing::{debug, error, warn};

use super::assets::{self, Asset};
use super::pages::{self, Route, Who};
use super::parts::length;
use super::shell::problem_page;
use super::visit::{Answer, Asked, Fields, Notice, Visit};
use crate::group::Group;
use crate::limits::{Guesses, Rate};
use crate::meters;
use crate::problem::{Problem, Result};
use crate::store::MINUTE;
use crate::store::access::LONGEST;

/// A config with full lists, as hex, inside a form.
const MAX_FORM: usize = 4 * 1024 * 1024;
const MAX_FORM_SIGNED_OUT: usize = 16 * 1024;
const MAX_FIELDS: usize = 200;

/// How long a caller may take to send what it has to say.
const PATIENCE: Duration = Duration::from_secs(60);

/// What the browser may do with a page. Only this site's own files run, and
/// nothing may frame it.
const HEADERS: [(HeaderName, HeaderValue); 6] = [
    (
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; \
             form-action 'self'; base-uri 'none'; frame-ancestors 'none'; require-trusted-types-for 'script'",
        ),
    ),
    (
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    ),
    // Not no-referrer: a browser would then leave the origin out of forms too.
    (
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    ),
    (
        HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin"),
    ),
    (
        HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    ),
    (
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), geolocation=(), microphone=(), payment=(), usb=()"),
    ),
];

pub struct Site {
    pub group: Arc<Group>,
    pub guesses: Guesses,
    pub notices: Notices,
    /// Sign-ins and new passwords from one address. Many people may share one.
    attempts: Rate,
}

impl Site {
    /// Refuses if `key` has guessed wrong too often.
    pub fn guard(&self, key: &str) -> Result<()> {
        match self.guesses.wait(key) {
            0 => Ok(()),
            wait => Err(Problem::Plain(format!(
                "Too many wrong tries. Wait {} and try again.",
                length(wait)
            ))),
        }
    }

    pub fn attempt(&self, caller: &str) -> Result<()> {
        match self.attempts.allows(caller) {
            true => Ok(()),
            false => Err(Problem::plain(
                "Too many tries from this network. Wait ten minutes and try again.",
            )),
        }
    }

    fn cookie_name(&self) -> &'static str {
        match self.group.settings.is_secure() {
            true => "__Host-circle",
            false => "circle",
        }
    }
}

type Shared = Arc<Site>;

/// Everything this server answers.
pub fn router(group: Arc<Group>) -> Router {
    let site = Arc::new(Site {
        guesses: Guesses::new(group.now.clone()),
        notices: Notices::default(),
        attempts: Rate::new(60, 10 * MINUTE, group.now.clone()),
        group,
    });
    let mut router = Router::new()
        .route("/healthz", get(health))
        .route("/phone", post(phone))
        .route("/assets/{*path}", get(asset))
        .route("/favicon.ico", get(asset));
    for route in pages::ROUTES {
        let answer = move |site: State<Shared>, from, path: RawPathParams, request: Request| {
            visit(site.0, from, path, request, route)
        };
        router = router.route(
            route.path,
            match route.is_form {
                true => post(answer),
                false => get(answer),
            },
        );
    }
    router
        .fallback(nothing_here)
        .method_not_allowed_fallback(nothing_here)
        .with_state(site)
}

async fn health(State(site): State<Shared>) -> Response {
    let asked = spawn_blocking(move || site.group.db.tx(|tx| tx.count("SELECT 1", []))).await;
    match asked {
        Ok(Ok(1)) => plain(StatusCode::OK, "ok"),
        _ => plain(StatusCode::SERVICE_UNAVAILABLE, "not ok"),
    }
}

async fn phone(
    State(site): State<Shared>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    request: Request,
) -> Response {
    let start = Instant::now();
    let caller = caller(&site, request.headers(), from);
    let reply = match body(request.into_body(), MAX_MESSAGE).await {
        None => Ok(Ok(None)),
        Some(bytes) => {
            let work = move || -> Result<Option<Vec<u8>>> {
                match site.group.answer_phone(&bytes, &caller)? {
                    Some(reply) => Ok(Some(reply.encode()?)),
                    None => Ok(None),
                }
            };
            spawn_blocking(work).await
        }
    };
    let answer = match reply {
        Ok(Ok(Some(bytes))) => {
            let mut answer = Response::new(Body::from(bytes));
            let kind = HeaderValue::from_static("application/octet-stream");
            answer.headers_mut().insert(header::CONTENT_TYPE, kind);
            answer
        }
        Ok(Ok(None)) => plain(
            StatusCode::BAD_REQUEST,
            "This address is for the QuitLock app.\n",
        ),
        // A panic said where it was when it happened.
        failed => {
            meters::FAILURES.add();
            if let Ok(Err(why)) = failed {
                error!(%why, "a phone could not be answered");
            }
            plain(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong here.\n",
            )
        }
    };
    debug!(
        status = answer.status().as_u16(),
        ms = start.elapsed().as_millis() as u64,
        "phone"
    );
    answer
}

/// Answers a page, or a form sent from one.
async fn visit(
    site: Shared,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    path: RawPathParams,
    request: Request,
    route: &'static Route,
) -> Response {
    let start = Instant::now();
    let headers = request.headers();
    let mut asked = Asked {
        path: first_of_each(path.iter()),
        query: fields(request.uri().query().unwrap_or_default().as_bytes()),
        form: Fields::new(),
        caller: caller(&site, headers, from),
        token: cookie(headers, site.cookie_name()),
    };
    if route.is_form {
        let address = &site.group.settings.address.url;
        let origin = headers.get(header::ORIGIN);
        if origin.is_none_or(|origin| origin.as_bytes() != address.as_bytes()) {
            warn!(
                route = route.path,
                "form refused: it came from another site"
            );
            return refuse(
                &site,
                403,
                "That form came from another address",
                &format!("Open this site at {address} and try again."),
            );
        }
        let max = match asked.token {
            Some(_) => MAX_FORM,
            None => MAX_FORM_SIGNED_OUT,
        };
        match body(request.into_body(), max).await {
            Some(bytes) => asked.form = fields(&bytes),
            None => {
                return refuse(
                    &site,
                    413,
                    "That is too much for one form",
                    "Send less at once.",
                );
            }
        }
    }
    // Pages read the database and hash passwords, which block a thread.
    let at = site.clone();
    let answered = spawn_blocking(move || answer(&at, asked, route)).await;
    let (answer, cookie) = answered.unwrap_or_else(|_| {
        meters::FAILURES.add();
        (broken(&site, None), None)
    });
    let response = finish(&site, answer, cookie);
    debug!(
        route = route.path,
        status = response.status().as_u16(),
        ms = start.elapsed().as_millis() as u64,
        "page"
    );
    response
}

/// Runs a page for who asked, and turns what went wrong into a page as well.
/// With it, the cookie to set.
fn answer(site: &Site, asked: Asked, route: &Route) -> (Answer, Option<String>) {
    let source = &site.group.settings.source;
    let mut visit = match Visit::new(site, asked) {
        Ok(visit) => visit,
        Err(why) => {
            fail(route, &why);
            return (broken(site, None), None);
        }
    };
    let allowed = match route.who {
        Who::Anyone => true,
        _ if visit.account.is_none() => return (Answer::Go("/sign-in".into()), None),
        Who::SignedIn => true,
        Who::Leaders => visit.leads(),
        Who::Admins => visit.is_admin(),
    };
    let result = match allowed {
        true => (route.answer)(&mut visit),
        false => Err(Problem::NotFound),
    };
    let answer = match result {
        Ok(answer) => answer,
        Err(Problem::NotFound) => nothing(source, Some(&visit)),
        Err(Problem::Plain(why)) => match (route.back)(&visit) {
            Some(back) => {
                visit.complain(why);
                Answer::Go(back)
            }
            None => Answer::Page {
                html: problem_page(source, Some(&visit), "That did not work", &why),
                status: 400,
            },
        },
        Err(why) => {
            fail(route, &why);
            broken(site, Some(&visit))
        }
    };
    (answer, visit.cookie)
}

fn fail(route: &Route, why: &Problem) {
    meters::FAILURES.add();
    error!(route = route.path, %why, "page failed");
}

fn broken(site: &Site, visit: Option<&Visit>) -> Answer {
    Answer::Page {
        html: problem_page(
            &site.group.settings.source,
            visit,
            "Something went wrong here",
            "Nothing was changed. Try again. If it happens again, an admin can look at the server log.",
        ),
        status: 500,
    }
}

fn nothing(source: &str, visit: Option<&Visit>) -> Answer {
    Answer::Page {
        html: problem_page(
            source,
            visit,
            "Nothing here",
            "The page does not exist, or it is not yours to see.",
        ),
        status: 404,
    }
}

async fn nothing_here(
    State(site): State<Shared>,
    from: ConnectInfo<SocketAddr>,
    path: RawPathParams,
    request: Request,
) -> Response {
    /// Answers as a page nobody may see does, so that the two look the same.
    static NOWHERE: Route = Route::page("none", Who::Anyone, |_| Err(Problem::NotFound));
    if *request.method() != Method::GET {
        let answer = nothing(&site.group.settings.source, None);
        return finish(&site, answer, None);
    }
    visit(site, from, path, request, &NOWHERE).await
}

fn refuse(site: &Site, status: u16, title: &str, text: &str) -> Response {
    let html = problem_page(&site.group.settings.source, None, title, text);
    finish(site, Answer::Page { html, status }, None)
}

fn finish(site: &Site, answer: Answer, cookie: Option<String>) -> Response {
    let mut response = match answer {
        Answer::Page { html, status } => {
            let mut page = Response::new(Body::from(html));
            *page.status_mut() =
                StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            set(&mut page, header::CONTENT_TYPE, "text/html; charset=utf-8");
            page
        }
        Answer::Go(path) => {
            let mut page = Response::new(Body::empty());
            *page.status_mut() = StatusCode::SEE_OTHER;
            set(&mut page, header::LOCATION, &path);
            page
        }
        Answer::Download { name, text } => {
            let mut page = plain(StatusCode::OK, text);
            let how = format!("attachment; filename=\"{name}\"");
            set(&mut page, header::CONTENT_DISPOSITION, &how);
            page
        }
    };
    protect(site, &mut response);
    set(&mut response, header::CACHE_CONTROL, "no-store");
    if let Some(value) = cookie {
        let secure = site.group.settings.is_secure();
        let age = if value.is_empty() { 0 } else { LONGEST / 1000 };
        let cookie = format!(
            "{}={value}; Path=/; Max-Age={age}; HttpOnly; SameSite=Strict{}",
            site.cookie_name(),
            if secure { "; Secure" } else { "" }
        );
        set(&mut response, header::SET_COOKIE, &cookie);
    }
    response
}

/// Every value here is made by this server, of characters a header takes. If
/// one ever is not, the header is left out.
fn set(response: &mut Response, name: HeaderName, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        response.headers_mut().insert(name, value);
    }
}

fn protect(site: &Site, response: &mut Response) {
    response.headers_mut().extend(HEADERS);
    if site.group.settings.is_secure() {
        let year = "max-age=31536000";
        set(response, header::STRICT_TRANSPORT_SECURITY, year);
    }
}

fn plain(status: StatusCode, text: impl Into<Body>) -> Response {
    let mut response = Response::new(text.into());
    *response.status_mut() = status;
    set(
        &mut response,
        header::CONTENT_TYPE,
        "text/plain; charset=utf-8",
    );
    response
}

async fn asset(State(site): State<Shared>, request: Request) -> Response {
    let Some(asset) = assets::find(request.uri().path()) else {
        let answer = nothing(&site.group.settings.source, None);
        return finish(&site, answer, None);
    };
    let Asset {
        kind, bytes, tag, ..
    } = asset;
    // A proxy that compresses adds to the tag, so it need only be in there.
    let known = request
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|had| had.to_str().ok())
        .is_some_and(|had| had.contains(tag));
    let mut response = match known {
        true => {
            let mut same = Response::new(Body::empty());
            *same.status_mut() = StatusCode::NOT_MODIFIED;
            same
        }
        false => Response::new(Body::from(*bytes)),
    };
    protect(&site, &mut response);
    set(&mut response, header::CONTENT_TYPE, kind);
    set(&mut response, header::ETAG, &format!("\"{tag}\""));
    // Always asked for again, and answered with "still the same": scripts must fit the page.
    let keep = match asset.lasting {
        true => "public, max-age=2592000",
        false => "no-cache",
    };
    set(&mut response, header::CACHE_CONTROL, keep);
    response
}

/// The body, or None if it is longer than `max` or does not come.
async fn body(body: Body, max: usize) -> Option<Vec<u8>> {
    let read = tokio::time::timeout(PATIENCE, to_bytes(body, max)).await;
    Some(read.ok()?.ok()?.into())
}

/// Who is calling. A proxy adds the address it saw at the end; anything
/// before that is the caller's own claim.
fn caller(site: &Site, headers: &HeaderMap, from: SocketAddr) -> String {
    let said = headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
        .filter(|_| site.group.settings.behind_proxy)
        .and_then(|value| value.to_str().ok())
        .and_then(|list| list.rsplit(',').next())
        .map(str::trim)
        .filter(|address| !address.is_empty());
    said.map_or_else(|| from.ip().to_string(), String::from)
}

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, value)| *key == name && !value.is_empty())
        .map(|(_, value)| value.to_string())
}

/// The fields of a form or a query, the first of each name.
fn fields(text: &[u8]) -> Fields {
    first_of_each(form_urlencoded::parse(text).take(MAX_FIELDS))
}

fn first_of_each<K: Into<String>, V: Into<String>>(pairs: impl Iterator<Item = (K, V)>) -> Fields {
    let mut fields = Fields::new();
    for (name, value) in pairs {
        fields.entry(name.into()).or_insert_with(|| value.into());
    }
    fields
}

/// Notices waiting for the next page, by session.
#[derive(Default)]
pub struct Notices(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
    notices: HashMap<String, Notice>,
    /// The oldest first, to forget when there are too many.
    order: VecDeque<String>,
}

impl Notices {
    const MOST: usize = 1000;

    pub fn put(&self, token: &str, notice: Notice) {
        let mut waiting = self.0.lock();
        if waiting.notices.insert(token.into(), notice).is_none() {
            waiting.order.push_back(token.into());
        }
        while waiting.order.len() > Self::MOST {
            if let Some(oldest) = waiting.order.pop_front() {
                waiting.notices.remove(&oldest);
            }
        }
    }

    pub fn take(&self, token: &str) -> Option<Notice> {
        let mut waiting = self.0.lock();
        let notice = waiting.notices.remove(token)?;
        waiting.order.retain(|other| other != token);
        Some(notice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_are_read_as_browsers_send_them() {
        let read = fields("a=one+two&b=1%2B1%3D2+%26+m%C3%A1s&c=&a=again".as_bytes());
        let expected = [("a", "one two"), ("b", "1+1=2 & más"), ("c", "")];
        assert_eq!(read, first_of_each(expected.into_iter()));
    }

    #[test]
    fn a_cookie_is_found_by_its_whole_name() {
        let mut headers = HeaderMap::new();
        let sent = "other=1; notcircle=2; circle=abc; circle=def";
        headers.insert(header::COOKIE, HeaderValue::from_static(sent));
        assert_eq!(cookie(&headers, "circle").as_deref(), Some("abc"));
        assert_eq!(cookie(&headers, "__Host-circle"), None);
    }

    #[test]
    fn a_notice_is_said_once_and_old_ones_are_forgotten() {
        let notices = Notices::default();
        let notice = |text: &str| Notice {
            text: text.into(),
            good: true,
        };
        notices.put("first", notice("a"));
        notices.put("first", notice("b"));
        assert_eq!(notices.take("first").unwrap().text, "b");
        assert!(notices.take("first").is_none());
        notices.put("old", notice("a"));
        for i in 0..Notices::MOST {
            notices.put(&i.to_string(), notice("a"));
        }
        assert!(notices.take("old").is_none());
        assert!(notices.take("0").is_some());
    }
}
