//! The app's files, in the binary: its page, its script and its style, as `make server-app` built them, and the plain
//! pages of a sign-in and of a link.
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
/// The licences of what the script has of others.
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
    by_name: HashMap<String, File>,
}

/// What a text is compressed. Writing to memory does not fail.
pub fn packed(text: &[u8], level: Compression) -> Option<Bytes> {
    let mut encoder = GzEncoder::new(Vec::with_capacity(text.len() / 4), level);
    encoder.write_all(text).ok()?;
    encoder.finish().ok().map(Bytes::from)
}

impl Files {
    pub fn new() -> Self {
        // As `server/app/build.ts` names a build.
        let mut hash = Context::new(&SHA256);
        [SCRIPT, STYLE, PAGE.as_bytes()]
            .iter()
            .for_each(|part| hash.update(part));
        let build = format!("app-{}", &hex(hash.finish().as_ref())[..8]);
        let page = PAGE.replace("{{app}}", &build);
        let (script, style) = (format!("{build}.js"), format!("{build}.css"));
        let files = [
            ("", HTML, page.into_bytes(), false),
            (script.as_str(), JAVASCRIPT, SCRIPT.to_vec(), true),
            (style.as_str(), CSS, STYLE.to_vec(), true),
            (
                "licences.txt",
                "text/plain; charset=utf-8",
                LICENCES.into(),
                false,
            ),
            ("sign-in", HTML, include_str!("pages/sign-in.html").into(), false),
            (
                "sign-in.js",
                JAVASCRIPT,
                include_str!("pages/sign-in.js").into(),
                false,
            ),
            ("join", HTML, include_str!("pages/join.html").into(), false),
            ("join.js", JAVASCRIPT, include_str!("pages/join.js").into(), false),
            (
                "plain.js",
                JAVASCRIPT,
                include_str!("pages/plain.js").into(),
                false,
            ),
            ("plain.css", CSS, include_str!("pages/plain.css").into(), false),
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
        Self { build, by_name }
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
