//! The text rules every string of the board goes through: `internal/protocol/sanitize.go`'s.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::canonical_combining_class;

use crate::tables::{BACKWARD, FOLD, FORMAT};

const MARKER: &str = "...";

/// The tags a text can never open or close.
const FORGEABLE: [&str; 5] = [
    "brigade-message",
    "cross-session-message",
    "teammate-message",
    "channel",
    "system-reminder",
];

/// The code point a character folds to: the smallest of those it is equal to without case.
#[must_use]
pub fn fold(c: char) -> char {
    let code = u32::from(c);
    let row = FOLD.partition_point(|(_, last, _, _)| *last < code);
    match FOLD.get(row) {
        Some((first, _, step, below)) if code >= *first && (code - first).is_multiple_of(*step) => {
            char::from_u32(code - below).unwrap_or(c)
        }
        _ => c,
    }
}

/// Whether two texts are equal without case.
#[must_use]
pub fn same_without_case(a: &str, b: &str) -> bool {
    a.chars().map(fold).eq(b.chars().map(fold))
}

/// A text that is the same for every text [`same_without_case`] holds equal to it.
#[must_use]
pub fn without_case(text: &str) -> String {
    text.chars().map(fold).collect()
}

/// A character in lower case, one for one, as Go's `unicode.ToLower` has it.
///
/// Rust's own mapping is the full one, which gives two characters for U+0130; every other character has
/// the same single one in both.
fn lower_one(c: char) -> char {
    if c == '\u{130}' {
        return 'i';
    }
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

/// A text in lower case, one character for one.
#[must_use]
pub fn lower(text: &str) -> String {
    text.chars().map(lower_one).collect()
}

/// Whether a character is removed: a control character but the line feed and the tab, or a format character.
fn stripped(c: char) -> bool {
    if c == '\n' || c == '\t' {
        return false;
    }
    c.is_control() || among(FORMAT, c)
}

/// Whether the text after a `<` begins one of the forgeable tags, open or closed, without case.
fn starts_a_tag(rest: &str) -> bool {
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('/').map_or(rest, str::trim_start);
    FORGEABLE.iter().any(|name| {
        let mut found = rest.chars().map(fold);
        name.chars().map(fold).all(|wanted| found.next() == Some(wanted))
    })
}

/// Whether a table of (first, last) has the character.
fn among(table: &[(u32, u32)], c: char) -> bool {
    let code = u32::from(c);
    let row = table.partition_point(|(_, last)| *last < code);
    table.get(row).is_some_and(|(first, _)| code >= *first)
}

/// The text with a joiner after each thirty characters in a row that combine with the one before them, where
/// Go's NFC puts it (`golang.org/x/text/unicode/norm`, `streamSafe`).
///
/// `unicode-normalization` has the same rule and does not take a Hangul letter or its like for combining, as
/// Go does.
fn joined(text: &str) -> String {
    const MOST: usize = 30;
    const JOINER: char = '\u{34f}';
    let combines = |c: &char| canonical_combining_class(*c) != 0 || among(BACKWARD, *c);
    let mut out = String::with_capacity(text.len());
    let mut row = 0;
    for c in text.chars() {
        if c.is_ascii() {
            row = 0;
            out.push(c);
            continue;
        }
        let parts: Vec<char> = [c].into_iter().nfkd().collect();
        let leading = parts.iter().take_while(|c| combines(c)).count();
        if row + leading > MOST {
            out.push(JOINER);
            row = 0;
        }
        row = if leading == 0 {
            parts.iter().rev().take_while(|c| combines(c)).count()
        } else {
            row + leading
        };
        out.push(c);
    }
    out
}

/// The text in NFC, as Go has it.
fn composed(text: &str) -> String {
    joined(text).nfc().collect()
}

/// Composes, strips and makes every forged tag inert.
#[must_use]
pub fn sanitize(text: &str) -> String {
    if text
        .bytes()
        .all(|b| (b.is_ascii_graphic() && b != b'<') || matches!(b, b' ' | b'\n' | b'\t'))
    {
        return text.to_owned();
    }
    let kept: String = composed(text).chars().filter(|c| !stripped(*c)).collect();
    let composed = composed(&kept);
    let mut out = String::with_capacity(composed.len());
    for (at, c) in composed.char_indices() {
        if c == '<' && starts_a_tag(&composed[at + 1..]) {
            out.push_str("&lt;");
        } else {
            out.push(c);
        }
    }
    out
}

/// A text on one sanitised line.
#[must_use]
pub fn line(text: &str) -> String {
    sanitize(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A sanitised text that keeps its line breaks, without the blank space around it.
#[must_use]
pub fn block(text: &str) -> String {
    sanitize(text).trim().to_owned()
}

/// A text of at most `most` code points, the mark of a cut among them.
#[must_use]
pub fn cut(text: String, most: usize) -> String {
    if text.len() <= most || text.chars().count() <= most {
        return text;
    }
    let keep = most.saturating_sub(MARKER.len());
    text.chars().take(keep).chain(MARKER.chars()).collect()
}

/// The credential formats a text of the board never carries: containment is the test.
const CREDENTIALS: [&str; 6] = ["sbp_", "ghp_", "gho_", "github_pat_", "sk-ant-", "xoxb-"];

/// Whether what follows a prefix anywhere in the text passes `rest`.
fn after(text: &str, prefix: &str, rest: impl Fn(&str) -> bool) -> bool {
    text.match_indices(prefix)
        .any(|(at, _)| rest(&text[at + prefix.len()..]))
}

/// Whether the text has a JSON Web Token: `eyJ`, two characters or more, a point, one or more, a point.
///
/// A row of a token's characters is looked at once, from its first `eyJ`: a later one in it has less before the
/// same end.
fn has_token(text: &str) -> bool {
    let row = |text: &str| {
        text.find(|c: char| !(c.is_ascii_alphanumeric() || "_=-".contains(c)))
            .unwrap_or(text.len())
    };
    let mut rest = text;
    while let Some(at) = rest.find("eyJ") {
        rest = &rest[at + "eyJ".len()..];
        let header = row(rest);
        rest = &rest[header..];
        if let (true, Some(payload)) = (header >= 2, rest.strip_prefix('.')) {
            let length = row(payload);
            if length >= 1 && payload[length..].starts_with('.') {
                return true;
            }
        }
    }
    false
}

/// Whether the text carries a credential's shape.
#[must_use]
pub fn carries_credential(text: &str) -> bool {
    let not_space = |rest: &str| {
        rest.chars()
            .next()
            .is_some_and(|c| !matches!(c, ' ' | '\t' | '\n' | '\u{c}' | '\r'))
    };
    CREDENTIALS.iter().any(|prefix| text.contains(prefix))
        || has_token(text)
        || after(text, "brg1.", not_space)
        || after(text, "sb_secret_", not_space)
}

/// The beginning of a text of at most `most` characters, cut between two words where one ends in its last half.
#[must_use]
pub fn cut_at_a_word(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let kept: String = text.chars().take(most.saturating_sub(1)).collect();
    let at = kept.rfind(char::is_whitespace).filter(|at| *at * 2 > kept.len());
    format!("{}…", kept[..at.unwrap_or(kept.len())].trim_end())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use ring::digest::{Context, SHA256};

    /// Every fact of Unicode the rules lean on, over every character, is Go's: a character that no case of a
    /// board has can still differ. When this fails, one side moved to another version of Unicode:
    /// `make board-cases` writes Go's facts and tables, and `unicode-normalization` has to have the same one.
    #[test]
    fn unicode_is_the_version_go_has() {
        let go: BTreeMap<String, String> = serde_json::from_str(include_str!(
            "../../../../internal/harness/workitem/testdata/unicode.json"
        ))
        .expect("the facts of Go");
        let one = |c: char| c.to_string();
        let facts: [(&str, &dyn Fn(char) -> String); 9] = [
            ("fold", &|c| one(fold(c))),
            ("format", &|c| (stripped(c) && !c.is_control()).to_string()),
            ("control", &|c| c.is_control().to_string()),
            ("space", &|c| c.is_whitespace().to_string()),
            ("lower", &|c| one(lower_one(c))),
            ("nfc", &|c| one(c).nfc().collect()),
            ("nfd", &|c| one(c).nfd().collect()),
            ("recomposed", &|c| one(c).nfd().nfc().collect()),
            ("class", &|c| {
                if one(c).nfd().eq([c]) {
                    canonical_combining_class(c).to_string()
                } else {
                    String::new()
                }
            }),
        ];
        assert_eq!(go.len(), facts.len());
        for (name, fact) in facts {
            let mut hash = Context::new(&SHA256);
            for c in '\0'..=char::MAX {
                hash.update(fact(c).as_bytes());
                hash.update(b"\n");
            }
            let hash: String = hash
                .finish()
                .as_ref()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(hash, go[name], "{name}");
        }
    }
}
