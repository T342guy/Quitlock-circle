//! The files a page loads, built into the program. Nothing else can be asked
//! for.

use std::sync::LazyLock;

use crate::store::tokens::sha256;

pub struct Asset {
    pub path: &'static str,
    pub kind: &'static str,
    pub bytes: &'static [u8],
    /// Fonts never change under the same name; the rest may with a new version.
    pub lasting: bool,
    /// Says which version of the file this is.
    pub tag: String,
}

macro_rules! asset {
    ($path:literal, $kind:expr) => {
        Asset {
            path: concat!("/assets/", $path),
            kind: $kind,
            bytes: include_bytes!(concat!("../../assets/", $path)),
            lasting: matches!($kind.as_bytes(), b"font/woff2"),
            tag: String::new(),
        }
    };
}

const STYLE: &str = "text/css; charset=utf-8";
const SCRIPT: &str = "text/javascript; charset=utf-8";
const FONT: &str = "font/woff2";
const PICTURE: &str = "image/svg+xml";

pub static ALL: LazyLock<Vec<Asset>> = LazyLock::new(|| {
    let mut all = vec![
        asset!("icon.svg", PICTURE),
        asset!("logo.svg", PICTURE),
        asset!("base.css", STYLE),
        asset!("parts.css", STYLE),
        asset!("circle.js", SCRIPT),
        asset!("keys.js", SCRIPT),
        asset!("phrase.js", SCRIPT),
        asset!("words.js", SCRIPT),
        asset!("fonts/inter-400.woff2", FONT),
        asset!("fonts/inter-400-ext.woff2", FONT),
        asset!("fonts/inter-600.woff2", FONT),
        asset!("fonts/inter-600-ext.woff2", FONT),
        asset!("fonts/mono-500.woff2", FONT),
        asset!("fonts/mono-500-ext.woff2", FONT),
        asset!("fonts/mono-800.woff2", FONT),
        asset!("fonts/mono-800-ext.woff2", FONT),
    ];
    for asset in &mut all {
        asset.tag = hex::encode(&sha256(asset.bytes)[..16]);
    }
    all
});

/// The asset at `path`. Browsers ask for the icon under an old name too.
pub fn find(path: &str) -> Option<&'static Asset> {
    let path = match path {
        "/favicon.ico" => "/assets/icon.svg",
        other => other,
    };
    ALL.iter().find(|asset| asset.path == path)
}
