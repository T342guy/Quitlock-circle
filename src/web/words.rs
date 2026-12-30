//! Settings and small words, as QuitLock's app says them. How a change, an
//! event or a refusal is said comes from `quitlock_core`.

use quitlock_core::config::{Config, POLICIES, TIERS};
use quitlock_core::rule::Rule;

use super::parts::capital;

/// "1 phone", "3 phones".
pub fn count(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

pub fn size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        1_048_576..1_073_741_824 => format!("{:.1} MB", bytes as f64 / MB),
        _ => format!("{:.1} GB", bytes as f64 / MB / 1024.0),
    }
}

/// "Long, 24 hours", for each delay, with its name on the wire.
pub fn delays() -> impl Iterator<Item = (&'static str, String)> {
    TIERS.iter().map(|(name, lasts)| {
        (
            *name,
            format!("{}, {lasts}", capital(&name.replace('_', " "))),
        )
    })
}

pub fn delay(tier: &str) -> String {
    delays()
        .find(|(name, _)| *name == tier)
        .map_or_else(|| tier.to_string(), |(_, words)| words)
}

/// Who may install apps, for each policy, with its name on the wire.
pub fn policies() -> impl Iterator<Item = (&'static str, String)> {
    POLICIES
        .iter()
        .map(|name| (*name, policy(name).to_string()))
}

fn policy(name: &str) -> &str {
    match name {
        "open" => "Any app",
        "trusted_installers" => "Only apps from trusted app stores",
        "approval_required" => "Only apps on the allowlist",
        other => other,
    }
}

/// Every setting, as its name and its values, in the order of the config
/// file. A list with nothing in it has no values.
pub fn settings(config: &Config) -> Vec<(&'static str, Vec<String>)> {
    let one = |value: &str| vec![value.to_string()];
    let on = |on: bool| one(if on { "On" } else { "Off" });
    let list = |set: &std::collections::BTreeSet<String>| set.iter().cloned().collect();
    let mut settings = vec![
        ("DNS filter", one(&config.dns_host)),
        (
            "Fallback DNS filter",
            one(config.dns_fallback.as_deref().unwrap_or("None")),
        ),
        ("Delay", vec![delay(config.tier_name())]),
        ("Installs", one(policy(config.policy_name()))),
        ("Trusted app stores", list(&config.trusted_installers)),
        ("Blocked apps", list(&config.app_blocklist)),
        ("Allowed apps", list(&config.app_allowlist)),
        ("Allowed browsers", list(&config.browser_allowlist)),
        ("SafeSearch", on(config.force_safesearch)),
        ("No incognito", on(config.disable_incognito)),
        ("Block adult sites in Chrome", on(config.safe_sites)),
        ("Blocked sites", list(&config.url_blocklist)),
        ("Allowed sites", list(&config.url_allowlist)),
    ];
    if config.wifi {
        settings.push(("Computers over Wi-Fi", one("Allowed")));
    }
    settings
}

/// The partners' rule, said of the phone's owner rather than to them.
pub fn rule(rule: &Rule) -> Vec<String> {
    let partners = |n: u64| count(n as usize, "partner", "partners");
    vec![
        format!(
            "A change that loosens protection needs the owner and {}, then waits out the delay.",
            partners(rule.delayed)
        ),
        match rule.at_once {
            0 => "Nothing that loosens protection applies at once.".into(),
            n => format!("With the owner and {}, it applies at once.", partners(n)),
        },
        match rule.tighten {
            0 => "Partners cannot add protection without the owner.".into(),
            n => format!("{} can add protection without the owner.", partners(n)),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_delay_and_policy_has_words() {
        assert_eq!(delay("very_long"), "Very long, 72 hours");
        for (name, words) in policies() {
            assert_ne!(name, words, "a policy without words");
        }
    }

    #[test]
    fn sizes_read_easily() {
        assert_eq!(size(900), "900 B");
        assert_eq!(size(2048), "2 KB");
        assert_eq!(size(5 * 1024 * 1024 + 512 * 1024), "5.5 MB");
        assert_eq!(size(3 << 30), "3.0 GB");
    }

    #[test]
    fn every_setting_is_shown() {
        // Each setting the wire form has is a fact here, or it is one nobody sees.
        let mut config = Config::default_config();
        config.wifi = true;
        let quitlock_core::cjson::Value::Object(sections) = config.to_value() else {
            panic!("a config is an object");
        };
        let on_the_wire: usize = sections
            .values()
            .map(|section| match section {
                quitlock_core::cjson::Value::Object(settings) => settings.len(),
                _ => 0, // `schema`
            })
            .sum();
        assert_eq!(settings(&config).len(), on_the_wire);
    }
}
