//! The app's files, in the binary, as `make server-app` built them: its page, its script and its style; the same three
//! for the pages before the board, which are a sign-in, a link and what is said when either came to nothing; and the
//! marks and the letters of the providers' buttons.
//!
//! The script and the style are served under a name with their hash, so a browser keeps them for good, and a newer
//! build has another name. Each file is compressed once, at the start.

use std::collections::HashMap;
use std::io::Write as _;

use brigade_core::hash::hex;
use flate2::Compression;
use flate2::write::GzEncoder;
use hyper::body::Bytes;
use ring::digest::{Context, SHA256};

const PAGE: &str = include_str!("../../../../app/built/index.html");
const SCRIPT: &[u8] = include_bytes!("../../../../app/built/app.js");
const STYLE: &[u8] = include_bytes!("../../../../app/built/app.css");
const DOOR: &str = include_str!("../../../../app/built/door.html");
const DOOR_SCRIPT: &[u8] = include_bytes!("../../../../app/built/door.js");
const DOOR_STYLE: &[u8] = include_bytes!("../../../../app/built/door.css");
/// The licences of what is of others.
const LICENCES: &str = include_str!("../../../../app/built/licences.txt");

const HTML: &str = "text/html; charset=utf-8";
const JAVASCRIPT: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";

/// One file as it is served.
pub struct File {
    pub kind: &'static str,
    pub bytes: Bytes,
    pub packed: Bytes,
    /// Whether a browser may keep it for good.
    pub for_good: bool,
}

pub struct Files {
    /// Which build of the app this is: its page says so, and so does every answer with a board.
    pub build: String,
    /// The page before the board, whose words are still to be said: [`Files::door`].
    door: String,
    by_name: HashMap<String, File>,
}

/// What a text is compressed. Writing to memory does not fail.
pub fn packed(text: &[u8], level: Compression) -> Option<Bytes> {
    let mut encoder = GzEncoder::new(Vec::with_capacity(text.len() / 4), level);
    encoder.write_all(text).ok()?;
    encoder.finish().ok().map(Bytes::from)
}

/// Text as it is written in a page.
fn escaped(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => written.push_str("&amp;"),
            '<' => written.push_str("&lt;"),
            '>' => written.push_str("&gt;"),
            '"' => written.push_str("&quot;"),
            _ => written.push(character),
        }
    }
    written
}

/// The page before the board with its words in it. They are put in at once, so that no word is read as another's place.
fn said(page: &str, of: &str, why: &str) -> String {
    let mut parts = page.splitn(2, "{{said}}");
    let (before, after) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let mut rest = after.splitn(2, "{{why}}");
    let (between, end) = (rest.next().unwrap_or_default(), rest.next().unwrap_or_default());
    [before, &escaped(of), between, &escaped(why), end].concat()
}

impl Files {
    pub fn new() -> Self {
        // As `server/app/build.ts` names a build.
        let named = |prefix: &str, parts: &[&[u8]]| {
            let mut hash = Context::new(&SHA256);
            parts.iter().for_each(|part| hash.update(part));
            format!("{prefix}-{}", &hex(hash.finish().as_ref())[..8])
        };
        let build = named("app", &[SCRIPT, STYLE, PAGE.as_bytes()]);
        let page = PAGE.replace("{{app}}", &build);
        let of_door = named("door", &[DOOR_SCRIPT, DOOR_STYLE]);
        let door = DOOR.replace("{{door}}", &of_door);
        let opened = said(&door, "{}", "").into_bytes();
        let (script, style) = (format!("{build}.js"), format!("{build}.css"));
        let (door_script, door_style) = (format!("{of_door}.js"), format!("{of_door}.css"));
        let files: [(&str, &'static str, Vec<u8>, bool); 12] = [
            ("", HTML, page.into_bytes(), false),
            (&script, JAVASCRIPT, SCRIPT.to_vec(), true),
            (&style, CSS, STYLE.to_vec(), true),
            (
                "licences.txt",
                "text/plain; charset=utf-8",
                LICENCES.into(),
                false,
            ),
            ("sign-in", HTML, opened.clone(), false),
            ("join", HTML, opened, false),
            (&door_script, JAVASCRIPT, DOOR_SCRIPT.to_vec(), true),
            (&door_style, CSS, DOOR_STYLE.to_vec(), true),
            (
                "google-light.png",
                "image/png",
                include_bytes!("../../../../app/built/google-light.png").to_vec(),
                false,
            ),
            (
                "google-dark.png",
                "image/png",
                include_bytes!("../../../../app/built/google-dark.png").to_vec(),
                false,
            ),
            (
                "microsoft.svg",
                "image/svg+xml",
                include_bytes!("../../../../app/built/microsoft.svg").to_vec(),
                false,
            ),
            (
                "google-sans.woff2",
                "font/woff2",
                include_bytes!("../../../../app/built/google-sans.woff2").to_vec(),
                false,
            ),
        ];
        let by_name = files
            .into_iter()
            .map(|(name, kind, bytes, for_good)| {
                let packed = packed(&bytes, Compression::best()).unwrap_or_default();
                let bytes = Bytes::from(bytes);
                (
                    name.to_owned(),
                    File {
                        kind,
                        bytes,
                        packed,
                        for_good,
                    },
                )
            })
            .collect();
        Self { build, door, by_name }
    }

    /// The page before the board that says what became of a sign-in: `of` is what its script reads, and `why` a
    /// sentence for a browser that runs none.
    pub fn door(&self, of: &serde_json::Value, why: &str) -> String {
        said(&self.door, &of.to_string(), why)
    }

    /// The file of a path below `/app/`. The app has its own addresses, so its page answers every path that has no
    /// file's name.
    pub fn get(&self, name: &str) -> Option<&File> {
        let has_a_files_name = name.rsplit('/').next().is_some_and(|last| last.contains('.'));
        self.by_name
            .get(name)
            .or_else(|| (!has_a_files_name).then(|| self.by_name.get(""))?)
    }
}

#[cfg(test)]
mod tests {
    use super::{Files, escaped, said};

    #[test]
    fn what_a_page_says_is_text() {
        assert_eq!(escaped("<a href=\"x\">&"), "&lt;a href=&quot;x&quot;&gt;&amp;");
        let page = "<meta content=\"{{said}}\"><p>{{why}}</p>";
        assert_eq!(
            said(page, "{\"who\":\"{{why}}\"}", "a < b"),
            "<meta content=\"{&quot;who&quot;:&quot;{{why}}&quot;}\"><p>a &lt; b</p>"
        );
    }

    /// The build leaves no place in a page that nobody fills, and the page names files that are there.
    #[test]
    fn the_pages_are_whole() {
        let files = Files::new();
        for name in ["", "sign-in", "join"] {
            let page = String::from_utf8(files.get(name).unwrap().bytes.to_vec()).unwrap();
            assert!(!page.contains("{{"), "{page}");
            let named: Vec<&str> = page
                .split('"')
                .filter_map(|part| part.strip_prefix("/app/"))
                .collect();
            assert_eq!(named.len(), 2, "{page}");
            assert!(
                named.iter().all(|name| files.by_name.contains_key(*name)),
                "{page}"
            );
        }
    }
}
