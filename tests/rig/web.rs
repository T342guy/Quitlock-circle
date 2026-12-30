//! The real server on a port of its own, and browsers without a screen to
//! visit it.

use quitlock_circle::settings::Settings;
use quitlock_circle::store::Database;
use quitlock_circle::web;
use quitlock_core::circle::ServerAddress;
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use ureq::Agent;
use ureq::http::{HeaderMap, Request};

use super::{PASSWORD, Rig, TestClock, TestKey};

pub struct WebRig {
    pub rig: Rig,
    pub base: String,
    // Dropping it ends the server.
    _runtime: Runtime,
}

impl WebRig {
    pub fn new() -> WebRig {
        WebRig::by(TestClock::standing())
    }

    pub fn by(clock: TestClock) -> WebRig {
        let runtime = Runtime::new().unwrap();
        let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let port = listener.local_addr().unwrap().port();
        let base = format!("http://localhost:{port}");
        let settings = Settings {
            port,
            ..Settings::at(ServerAddress::parse(&base).unwrap())
        };
        let rig = Rig::with(Database::in_memory().unwrap(), settings, clock);
        let router = web::router(rig.group.clone());
        runtime.spawn(web::serve(listener, router, std::future::pending()));
        WebRig {
            rig,
            base,
            _runtime: runtime,
        }
    }

    pub fn browser(&self) -> Browser {
        Browser::at(&self.base)
    }

    /// A browser signed in as `name`, with the password every leader has here.
    pub fn signed_in(&self, name: &str) -> Browser {
        let mut browser = self.browser();
        let page = browser.sign_in(name, PASSWORD);
        assert_eq!(page.status, 200, "{name} could not sign in");
        browser
    }
}

pub struct TestPage {
    pub status: u16,
    pub path: String,
    pub html: String,
    pub headers: HeaderMap,
}

impl TestPage {
    pub fn has(&self, text: &str) -> bool {
        self.html.contains(text)
    }

    #[track_caller]
    pub fn must_have(&self, text: &str) {
        assert!(
            self.has(text),
            "no “{text}” on {}:\n{}",
            self.path,
            self.html
        );
    }

    /// The value of the first hidden field called `name`.
    #[track_caller]
    pub fn hidden(&self, name: &str) -> String {
        let field = format!("name=\"{name}\" value=\"");
        let from = self.html.find(&field).unwrap_or_else(|| {
            panic!("no field {name} on {}:\n{}", self.path, self.html);
        });
        let value = &self.html[from + field.len()..];
        value[..value.find('"').unwrap()].into()
    }

    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .map_or("", |value| value.to_str().unwrap())
    }
}

pub struct Browser {
    base: String,
    agent: Agent,
    cookie: Option<String>,
    /// What it sends as the page a form came from. None sends nothing.
    pub origin: Option<String>,
}

impl Browser {
    pub fn at(base: &str) -> Browser {
        let agent = Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .build();
        Browser {
            base: base.into(),
            agent: agent.new_agent(),
            cookie: None,
            origin: Some(base.into()),
        }
    }

    pub fn get(&mut self, path: &str) -> TestPage {
        let page = self.send("GET", path, Vec::new());
        self.follow(page)
    }

    pub fn post(&mut self, path: &str, fields: &[(&str, &str)]) -> TestPage {
        let page = self.post_only(path, fields);
        self.follow(page)
    }

    /// Without going where the answer says.
    pub fn post_only(&mut self, path: &str, fields: &[(&str, &str)]) -> TestPage {
        let mut form = form_urlencoded::Serializer::new(String::new());
        form.extend_pairs(fields);
        self.send("POST", path, form.finish().into_bytes())
    }

    /// Sends the form of a page that a leader signs, as assets/circle.js does.
    pub fn sign_and_post(
        &mut self,
        path: &str,
        page: &TestPage,
        key: &TestKey,
        more: &[(&str, &str)],
    ) -> TestPage {
        let payload = page.hidden("payload");
        let signature = hex::encode(key.sign(&hex::decode(&payload).unwrap()));
        let signed = [("payload", &*payload), ("signature", &*signature)];
        self.post(path, &[&signed, more].concat())
    }

    pub fn sign_in(&mut self, name: &str, password: &str) -> TestPage {
        self.post("/sign-in", &[("nickname", name), ("password", password)])
    }

    pub fn send(&mut self, method: &str, path: &str, body: Vec<u8>) -> TestPage {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.base));
        if let Some(cookie) = &self.cookie {
            request = request.header("Cookie", cookie);
        }
        if method == "POST" {
            request = request.header("Content-Type", "application/x-www-form-urlencoded");
            if let Some(origin) = &self.origin {
                request = request.header("Origin", origin);
            }
        }
        let mut answer = self.agent.run(request.body(body).unwrap()).unwrap();
        for set in answer.headers().get_all("Set-Cookie") {
            let set = set.to_str().unwrap();
            self.cookie = Some(set.split(';').next().unwrap().into());
        }
        TestPage {
            status: answer.status().as_u16(),
            path: path.into(),
            html: answer.body_mut().read_to_string().unwrap(),
            headers: answer.headers().clone(),
        }
    }

    fn follow(&mut self, page: TestPage) -> TestPage {
        match page.status {
            303 => self.get(page.header("Location")),
            _ => page,
        }
    }
}
