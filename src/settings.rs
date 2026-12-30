//! The server's settings, from environment variables (docs/hosting.md, "Settings").

use std::path::PathBuf;

use quitlock_core::circle::ServerAddress;

use crate::problem::{Problem, Result};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where the project publishes its source. `CIRCLE_SOURCE` replaces it on a
/// changed server.
pub const SOURCE: &str = env!("CARGO_PKG_REPOSITORY");

#[derive(Clone)]
pub struct Settings {
    /// What people and phones type to reach this server.
    pub address: ServerAddress,
    pub data: PathBuf,
    /// The interface to listen on.
    pub bind: String,
    pub port: u16,
    /// Whether a reverse proxy in front says who is calling (`X-Forwarded-For`).
    pub behind_proxy: bool,
    /// A tracemark-server to stream logs to. Off when None.
    pub log_stream: Option<LogStream>,
    /// Where the source of this very server is. The licence asks whoever runs
    /// a changed one to offer its source to the people who use it.
    pub source: String,
}

#[derive(Clone)]
pub struct LogStream {
    pub address: String,
    pub token: Option<String>,
}

/// Reads an environment variable by the part of its name after `CIRCLE_`. An
/// empty one counts as not set.
pub type Env<'e> = &'e dyn Fn(&str) -> Option<String>;

/// The real environment.
pub fn from_process(name: &str) -> Option<String> {
    let value = std::env::var(format!("CIRCLE_{name}")).ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

impl Settings {
    /// Defaults for everything but the address.
    pub fn at(address: ServerAddress) -> Settings {
        Settings {
            address,
            data: "data".into(),
            bind: bind_in(&|_| None),
            port: 8080,
            behind_proxy: false,
            log_stream: None,
            source: SOURCE.into(),
        }
    }

    /// Settings from `env`, or in plain words what is missing or wrong.
    pub fn from(env: Env) -> Result<Settings> {
        let typed = env("ADDRESS").ok_or_else(|| {
            Problem::plain(
                "Set CIRCLE_ADDRESS to the address people will use, such as https://quitting.group.com.",
            )
        })?;
        let address = ServerAddress::parse(&typed).ok_or_else(|| {
            Problem::Plain(format!(
                "CIRCLE_ADDRESS is not an address this server can use: {typed}. It must be https, except for http://localhost."
            ))
        })?;
        let defaults = Settings::at(address);
        Ok(Settings {
            data: data_in(env),
            bind: bind_in(env),
            port: port_in(env)?,
            behind_proxy: env("BEHIND_PROXY").map_or(Ok(false), |it| yes_or_no(&it))?,
            log_stream: env("LOG_STREAM").map(|address| LogStream {
                address,
                token: env("LOG_STREAM_TOKEN"),
            }),
            source: env("SOURCE").map_or(Ok(defaults.source), web_address)?,
            ..Settings::at(defaults.address)
        })
    }

    /// Cookies are marked Secure except when trying the server out on this
    /// computer.
    pub fn is_secure(&self) -> bool {
        self.address.url.starts_with("https://")
    }
}

/// Where everything is kept. All that `backup` and `restore` need to know.
pub fn data_in(env: Env) -> PathBuf {
    env("DATA").unwrap_or_else(|| "data".into()).into()
}

/// The interface to listen on.
pub fn bind_in(env: Env) -> String {
    env("BIND").unwrap_or_else(|| "127.0.0.1".into())
}

/// The port to listen on.
pub fn port_in(env: Env) -> Result<u16> {
    let Some(typed) = env("PORT") else {
        return Ok(8080);
    };
    match typed.parse() {
        Ok(port) if port != 0 => Ok(port),
        _ => Err(Problem::Plain(format!(
            "CIRCLE_PORT is not a port: {typed}."
        ))),
    }
}

/// `text` if it is a link a page can show, and not something else a browser
/// would run.
fn web_address(text: String) -> Result<String> {
    let lower = text.to_lowercase();
    let host = ["https://", "http://"]
        .iter()
        .find_map(|scheme| lower.strip_prefix(scheme))
        .and_then(|rest| rest.split(['/', '?', '#']).next());
    let is_link = host.is_some_and(|host| !host.is_empty())
        && !text.contains(|c: char| c.is_whitespace() || c.is_control());
    if !is_link {
        return Err(Problem::Plain(format!(
            "CIRCLE_SOURCE is not a web address: {text}. It should lead to the source of this server, such as https://example.com/our-circle."
        )));
    }
    Ok(text)
}

fn yes_or_no(text: &str) -> Result<bool> {
    match text.to_lowercase().as_str() {
        "yes" | "true" | "1" | "on" => Ok(true),
        "no" | "false" | "0" | "off" => Ok(false),
        _ => Err(Problem::Plain(format!(
            "CIRCLE_BEHIND_PROXY must be yes or no, not {text}."
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(more: &[(&str, &str)]) -> Result<Settings> {
        Settings::from(&|name| {
            let given = more.iter().find(|(key, _)| *key == name);
            match (name, given) {
                (_, Some((_, value))) => Some(value.to_string()),
                ("ADDRESS", None) => Some("https://quitting.group.com".into()),
                _ => None,
            }
        })
    }

    fn refusal(more: &[(&str, &str)]) -> String {
        match settings(more) {
            Err(Problem::Plain(why)) => why,
            _ => panic!("{more:?} was not refused in plain words"),
        }
    }

    #[test]
    fn the_source_is_the_projects_unless_the_host_says_otherwise() {
        assert!(settings(&[]).unwrap().source.starts_with("https://"));
        let ours = "https://example.com/our-circle";
        assert_eq!(settings(&[("SOURCE", ours)]).unwrap().source, ours);
    }

    #[test]
    fn the_source_must_be_a_web_address() {
        for bad in [
            "javascript:alert(1)",
            "example.com/circle",
            "file:///etc/passwd",
            "https://",
            "not a link",
            "https://example.com/a b",
        ] {
            assert!(
                refusal(&[("SOURCE", bad)]).contains("CIRCLE_SOURCE"),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_wrong_setting_is_named() {
        assert!(refusal(&[("ADDRESS", "http://quitting.group.com")]).contains("CIRCLE_ADDRESS"));
        for bad in ["0", "65536", "http"] {
            assert!(refusal(&[("PORT", bad)]).contains("CIRCLE_PORT"), "{bad}");
        }
        assert!(refusal(&[("BEHIND_PROXY", "maybe")]).contains("CIRCLE_BEHIND_PROXY"));
    }

    #[test]
    fn only_https_or_this_computer_will_do() {
        assert!(settings(&[]).unwrap().is_secure());
        let here = settings(&[("ADDRESS", "http://localhost:8080")]).unwrap();
        assert!(!here.is_secure());
    }
}
