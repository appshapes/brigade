//! The passwords and the keys that a text of another tool is not to bring onto the board.
//!
//! The board refuses a text that has a known key's shape in it, whole. What comes from another tool nobody can be asked
//! about, so here the passage goes and the text stays, and the rule is stricter: what stands behind "password:" goes too.
//! It finds what is written in these ways and no more, so nothing says of a text that there is none in it.

use std::ops::Range;

use brigade_board::text::{carries_credential, lower};

/// What stands in the place of one.
pub const LEFT_OUT: &str = "[password left out]";
/// What stands in the place of a text that none could be taken out of.
pub const WHOLE_LEFT_OUT: &str = "[This text was left out, because it has a password or a key in it.]";

/// A text with nothing in it that was found to be a password or a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleaned {
    pub text: String,
    /// Whether something was left out.
    pub is_held: bool,
}

/// What goes around a word and is none of it.
const DRESS: [char; 5] = ['*', '_', '"', '\'', '`'];
/// What can stand behind a word and is not known to be of it.
const BEHIND: [char; 8] = [',', ';', '.', '!', '?', ')', ']', ':'];
/// A shorter word with more behind it is an amount or a number: "Password: 8 characters or more".
const SHORT: usize = 4;

/// How sure a word makes that what follows is one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Label {
    /// "password": a word of letters alone goes too, when nothing else stands on the line.
    Password,
    /// "key": it says many other things as well, so what goes has a digit or a sign in it.
    Key,
}

fn label(word: &str) -> Option<Label> {
    const PASSWORDS: [&str; 7] = [
        "password",
        "passwort",
        "passcode",
        "passwd",
        "passphrase",
        "kennwort",
        "pwd",
    ];
    const KEYS: [&str; 5] = ["key", "secret", "token", "pin", "pw"];
    const ENDS: [&str; 5] = ["apikey", "accesskey", "secretkey", "privatekey", "accesstoken"];
    let word = lower(word);
    let one = word.strip_suffix('s').unwrap_or(&word);
    if PASSWORDS.iter().any(|name| one.ends_with(name)) {
        Some(Label::Password)
    } else if KEYS.contains(&one) || ENDS.iter().any(|name| one.ends_with(name)) {
        Some(Label::Key)
    } else {
        None
    }
}

/// Takes out of a text, as the board has it, what is found to be a password or a key.
#[must_use]
pub fn clean(text: &str) -> Cleaned {
    let mut cuts = private_keys(text);
    cuts.extend(words(text).filter(|word| {
        let word = &text[word.clone()];
        carries_credential(word) || has_userinfo(word)
    }));
    cuts.extend(labelled(text));
    if cuts.is_empty() && !carries_credential(text) {
        return Cleaned {
            text: text.to_owned(),
            is_held: false,
        };
    }
    cuts.sort_by_key(|cut| (cut.start, cut.end));
    let (mut out, mut at) = (String::with_capacity(text.len()), 0);
    for cut in cuts {
        // One can be found in two ways.
        if cut.start >= at {
            out.push_str(&text[at..cut.start]);
            out.push_str(LEFT_OUT);
        }
        at = at.max(cut.end);
    }
    out.push_str(&text[at..]);
    // One that is written over a blank is in no word, and the board would refuse all of it.
    if carries_credential(&out) {
        WHOLE_LEFT_OUT.clone_into(&mut out);
    }
    Cleaned {
        text: out,
        is_held: true,
    }
}

/// Where each word of a text is.
fn words(text: &str) -> impl Iterator<Item = Range<usize>> {
    let start = text.as_ptr().addr();
    text.split_whitespace().map(move |word| {
        let at = word.as_ptr().addr() - start;
        at..at + word.len()
    })
}

/// Whether a word is an address with a name and a password in it, as `https://name:password@host`.
fn has_userinfo(word: &str) -> bool {
    word.match_indices("://").any(|(at, _)| {
        let rest = &word[at + 3..];
        let host = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        rest[..host]
            .rsplit_once('@')
            .is_some_and(|(info, _)| info.contains(':'))
    })
}

/// Private keys with all their lines: `-----BEGIN … PRIVATE KEY-----` to the end of the line that ends it, or of the text.
fn private_keys(text: &str) -> Vec<Range<usize>> {
    const NAME: &str = "PRIVATE KEY";
    let mut cuts = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("BEGIN").map(|at| at + from) {
        from = at + "BEGIN".len();
        let before = text[..at].trim_end_matches(' ');
        let start = before.trim_end_matches('-').len();
        let head = text[from..].lines().next().unwrap_or_default();
        let Some(name) = head.find(NAME).filter(|_| start < before.len()) else {
            continue;
        };
        let body = from + name + NAME.len();
        let end = text[body..].find("END").map_or(text.len(), |at| {
            let last = body + at;
            // On one line, as in a title, what follows the key stays.
            let line = text[last..].find('\n').map_or(text.len(), |at| last + at);
            text[last..line].find(NAME).map_or(line, |at| {
                let name = last + at + NAME.len();
                name + (text[name..line].len() - text[name..line].trim_start_matches('-').len())
            })
        });
        cuts.push(start..end);
        from = end;
    }
    cuts
}

/// What stands behind "password:" and its like.
fn labelled(text: &str) -> Vec<Range<usize>> {
    let mut cuts = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find(char::is_alphabetic).map(|at| at + from) {
        let end = text[at..]
            .find(|c: char| !c.is_alphabetic())
            .map_or(text.len(), |length| at + length);
        from = end;
        let cut = label(&text[at..end]).and_then(|label| value(text, behind(text, end)?, label));
        if let Some(cut) = cut {
            from = cut.end;
            cuts.push(cut);
        }
    }
    cuts
}

/// How many bytes of a text's beginning are of these characters.
fn of(text: &str, are: impl Fn(char) -> bool) -> usize {
    text.find(|c| !are(c)).unwrap_or(text.len())
}

/// Where the colon or the equals sign ends that stands behind a word, with what may stand between: what dresses the word,
/// and a remark in brackets.
fn behind(text: &str, end: usize) -> Option<usize> {
    let mut at = end + of(&text[end..], |c| c == ' ' || DRESS.contains(&c));
    if text[at..].starts_with('(') {
        let line = text[at..].lines().next().unwrap_or_default();
        at += line.find(')')? + 1;
        at += of(&text[at..], |c| c == ' ' || DRESS.contains(&c));
    }
    let sign = of(&text[at..], |c| matches!(c, ':' | '=' | '：'));
    (sign > 0).then(|| {
        let at = at + sign;
        at + usize::from(text[at..].starts_with('>'))
    })
}

/// The word behind a label's sign, when it is to go.
fn value(text: &str, sign: usize, label: Label) -> Option<Range<usize>> {
    let mut at = sign;
    let mut is_below = false;
    // What dresses the label ends behind the sign, as in `**Password:** word`, and what dresses the word goes with it.
    let start = loop {
        at += of(&text[at..], |c| c != '\n' && c.is_whitespace());
        if text[at..].starts_with('\n') && !is_below {
            is_below = true;
            at += of(&text[at..], |c| c.is_whitespace() || c == '>');
            continue;
        }
        let dress = of(&text[at..], |c| DRESS.contains(&c));
        let next = text[at + dress..].chars().next()?;
        if dress == 0 || !next.is_whitespace() {
            break at;
        }
        at += dress;
    };
    let line = text[start..].find('\n').map_or(text.len(), |at| start + at);
    let open = text[start..].chars().next().filter(|c| DRESS.contains(c));
    let quoted = open.filter(|c| matches!(c, '"' | '`' | '\'')).and_then(|quote| {
        let inside = start + quote.len_utf8();
        let close = text[inside..line].rfind(quote)?;
        (close > 0).then(|| inside + close + quote.len_utf8())
    });
    let word = of(&text[start..line], |c| !c.is_whitespace());
    let end = quoted.unwrap_or(start).max(start + word);
    let is_dress = |c: char| DRESS.contains(&c) || BEHIND.contains(&c) || c == '(' || c.is_whitespace();
    let inner = text[start..end].trim_matches(is_dress);
    let is_alone = text[end..line].trim_matches(is_dress).is_empty();
    let has_sign = inner.chars().any(|c| !c.is_alphabetic());
    let is_one = if inner.is_empty()
        || text[start..].starts_with(LEFT_OUT)
        || !is_alone && inner.chars().count() < SHORT
        || label == Label::Key && (inner.starts_with("https://") || inner.starts_with("http://"))
    {
        false
    } else if is_below {
        is_alone && has_sign
    } else {
        has_sign || label == Label::Password && is_alone
    };
    is_one.then_some(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every value here is made up, and none has a real key's whole shape.
    #[test]
    fn what_is_behind_a_password_goes_and_the_rest_of_the_text_stays() {
        let out = LEFT_OUT;
        for (text, left) in [
            (
                "For trying a payment.\n\npassword: made-up-Quay7",
                format!("For trying a payment.\n\npassword: {out}"),
            ),
            ("Password: harbour", format!("Password: {out}")),
            (
                "Password: harbour!\nand more",
                format!("Password: {out}\nand more"),
            ),
            ("DB_PASSWORD=quay7 PORT=1", format!("DB_PASSWORD={out} PORT=1")),
            (
                "**Password:** `quay 7 harbour` is for trying",
                format!("**Password:** {out} is for trying"),
            ),
            (
                "Password (test shop): Quay77",
                format!("Password (test shop): {out}"),
            ),
            ("Passwort: hafen", format!("Passwort: {out}")),
            (
                "password:\n  quay7harbour\nthen press",
                format!("password:\n  {out}\nthen press"),
            ),
            ("api_key = quay7harbour", format!("api_key = {out}")),
            (
                "Name: kim, PIN: 4711, floor 2",
                format!("Name: kim, PIN: {out} floor 2"),
            ),
            (
                "see https://kim:quay@shop.example/a now",
                format!("see {out} now"),
            ),
            ("{\"password\": \"quay\"}", format!("{{\"password\": {out}")),
        ] {
            let cleaned = clean(text);
            assert_eq!((cleaned.text.as_str(), cleaned.is_held), (left.as_str(), true));
            // What was left out is not found a second time.
            assert!(!clean(&cleaned.text).text.contains("out] left"), "{text}");
        }
    }

    #[test]
    fn what_only_speaks_of_one_stays() {
        for text in [
            "",
            "Reset the password",
            "Password: 8 characters or more",
            "Password: must have a digit",
            "Key: north",
            "The key: a second door",
            "Secret: nobody knows",
            "Monkey: 4711 bananas",
            "Key: https://docs.example/keys",
            "Password:",
            "Password: ???",
            "password:\nPress the button",
            "Mail kim@ferry.example, https://ferry.example/@kim:1",
            "BEGIN with the PRIVATE KEY",
        ] {
            assert_eq!(
                clean(text),
                Cleaned {
                    text: text.to_owned(),
                    is_held: false
                }
            );
        }
    }

    #[test]
    fn a_private_key_goes_with_all_its_lines() {
        let key = "-----BEGIN MADE UP PRIVATE KEY-----\nmade\nup\n-----END MADE UP PRIVATE KEY-----";
        assert_eq!(clean(&format!("a\n{key}\nb")).text, format!("a\n{LEFT_OUT}\nb"));
        assert_eq!(
            clean(&format!("a {} b", key.replace('\n', " "))).text,
            format!("a {LEFT_OUT} b")
        );
        assert_eq!(
            clean("a -----BEGIN PRIVATE KEY-----\nmade\nup").text,
            format!("a {LEFT_OUT}")
        );
    }

    #[test]
    fn a_known_keys_shape_goes_as_a_word_and_what_is_left_is_a_text_the_board_takes() {
        let cleaned = clean("use ghp_madeup, please");
        assert_eq!(cleaned.text, format!("use {LEFT_OUT} please"));
        assert!(!carries_credential(&cleaned.text));
        // Written over a blank that the board does not count as one, it is in no word.
        let cleaned = clean("brg1.\u{a0}madeup");
        assert_eq!((cleaned.text.as_str(), cleaned.is_held), (WHOLE_LEFT_OUT, true));
    }
}
