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
    const ENDS: [&str; 6] = [
        "apikey",
        "accesskey",
        "secretkey",
        "privatekey",
        "secret",
        "token",
    ];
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
        let rest = &rest[..rest.find('/').unwrap_or(rest.len())];
        // A password can have a sign in it that ends an address, and an address has its name before that.
        let query = rest.find(['?', '#']).unwrap_or(rest.len());
        rest.rsplit_once('@')
            .is_some_and(|(info, _)| info[..query.min(info.len())].contains(':'))
    })
}

/// Private keys with all their lines: `-----BEGIN … PRIVATE KEY-----` to the end of the line that ends it. Of one that has no
/// such line, what can be of a key goes, and the text after it stays.
fn private_keys(text: &str) -> Vec<Range<usize>> {
    let mut cuts = Vec::new();
    let mut from = 0;
    while let Some((start, body)) = edge(text, from, "BEGIN") {
        let next = edge(text, body, "BEGIN").map_or(text.len(), |(next, _)| next);
        let end = edge(&text[..next], body, "END")
            .map_or_else(|| body + key_lines(&text[body..next]), |(_, end)| end);
        cuts.push(start..end);
        from = end;
    }
    cuts
}

/// The next `-----<word> … PRIVATE KEY-----` from there on, with its dashes: where it begins and ends.
fn edge(text: &str, mut from: usize, word: &str) -> Option<(usize, usize)> {
    const NAME: &str = "PRIVATE KEY";
    /// No kind of a key has a longer name.
    const NEAR: usize = 48;
    loop {
        let at = from + text[from..].find(word)?;
        from = at + word.len();
        let before = text[..at].trim_end_matches(' ');
        let start = before.trim_end_matches('-').len();
        if start == before.len() {
            continue;
        }
        let near = text[from..].char_indices().take(NEAR + NAME.len());
        let near = near.take_while(|(_, c)| *c != '\n').last();
        let near = near.map_or(from, |(last, c)| from + last + c.len_utf8());
        if let Some(name) = text[from..near].find(NAME) {
            let end = from + name + NAME.len();
            return Some((start, end + of(&text[end..], |c| c == '-')));
        }
    }
}

/// How far what follows the head of a key can be of the key: long words on its own line, then lines of one word.
fn key_lines(text: &str) -> usize {
    /// A word of that length is none of a sentence.
    const LONG: usize = 16;
    let is_of_one = |word: &str| {
        word.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
    };
    let (mut at, mut end, mut is_far) = (0, 0, true);
    for line in text.split_inclusive('\n') {
        for word in line.split_inclusive(char::is_whitespace) {
            let is = word.trim();
            at += word.len();
            if is.is_empty() {
                continue;
            }
            let is_line = is.len() == line.trim().len();
            if !is_of_one(is) || is.len() < LONG && (is_far || !is_line) {
                return end;
            }
            end = at - (word.len() - word.trim_end().len());
        }
        // After an empty line a short word can be the text's again. The head's own line is one with nothing else on it.
        is_far = end > 0 && line.trim().is_empty();
    }
    end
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
        if let Some((label, sign)) = label(&text[at..end]).zip(behind(text, end)) {
            let found = values(text, sign, label);
            from = found.last().map_or(from, |cut| cut.end);
            cuts.extend(found);
        }
    }
    cuts
}

/// How many bytes of a text's beginning are of these characters.
fn of(text: &str, are: impl Fn(char) -> bool) -> usize {
    text.find(|c| !are(c)).unwrap_or(text.len())
}

/// Whether it stands between two words of a line.
fn is_blank(c: char) -> bool {
    c != '\n' && c.is_whitespace()
}

/// Where the colon or the equals sign ends that stands behind a word, with what may stand between: what dresses the word,
/// and a remark in brackets.
fn behind(text: &str, end: usize) -> Option<usize> {
    let mut at = end + of(&text[end..], |c| is_blank(c) || DRESS.contains(&c));
    if text[at..].starts_with('(') {
        let line = text[at..].lines().next().unwrap_or_default();
        at += line.find(')')? + 1;
        at += of(&text[at..], |c| is_blank(c) || DRESS.contains(&c));
    }
    let sign = of(&text[at..], |c| matches!(c, ':' | '=' | '：'));
    (sign > 0).then(|| {
        let at = at + sign;
        at + usize::from(text[at..].starts_with('>'))
    })
}

/// Where a word stands that is behind a label's sign.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// On the label's own line.
    Beside,
    /// On the line under it.
    Below,
    /// In a block of its own, which somebody made for it.
    Fenced,
}

/// What of a text stands behind a label's sign and is to go: a word, or each line of a list.
fn values(text: &str, sign: usize, label: Label) -> Vec<Range<usize>> {
    let line_end = |at: usize| text[at..].find('\n').map_or(text.len(), |end| at + end);
    let mut at = sign;
    let mut place = Place::Beside;
    let mut found = Vec::new();
    // What dresses the label ends behind the sign, as in `**Password:** word`, and what dresses the word goes with it.
    loop {
        at += of(&text[at..], is_blank);
        let end = line_end(at);
        let fence = text[at..end].strip_prefix("```").map(str::trim);
        if place != Place::Fenced
            && fence.is_some_and(|kind| kind.chars().all(char::is_alphanumeric))
            && end < text.len()
        {
            place = Place::Fenced;
            at = end + 1;
        } else if at == end && end < text.len() && place == Place::Beside {
            place = Place::Below;
            at += of(&text[at..], |c| c.is_whitespace() || c == '>');
        } else {
            let dress = of(&text[at..end], |c| DRESS.contains(&c));
            if dress == 0 || place != Place::Beside || !text[at + dress..].starts_with(char::is_whitespace) {
                break;
            }
            at += dress;
        }
    }
    let marker = if place == Place::Below {
        marker(&text[at..])
    } else {
        0
    };
    found.extend(value(text, at + marker, label, place));
    if marker > 0 {
        let mut next = line_end(at);
        while next < text.len() && !found.is_empty() {
            next += 1;
            next += of(&text[next..], is_blank);
            let marker = self::marker(&text[next..]);
            if marker == 0 {
                break;
            }
            found.extend(value(text, next + marker, label, place));
            next = line_end(next);
        }
    }
    found
}

/// How long the mark of a list is that a line begins with: `- `, `* `, `+ ` or `1. `.
fn marker(line: &str) -> usize {
    let digits = of(line, |c| c.is_ascii_digit());
    let sign = if digits > 0 {
        line[digits..].starts_with(['.', ')'])
    } else {
        line.starts_with(['-', '*', '+', '•'])
    };
    let end = digits + line[digits..].chars().next().map_or(0, char::len_utf8);
    let blanks = of(&line[end..], is_blank);
    if sign && blanks > 0 { end + blanks } else { 0 }
}

/// The word that begins there, when it is to go.
fn value(text: &str, start: usize, label: Label, place: Place) -> Option<Range<usize>> {
    /// What ends a word in a text that is written with no blanks.
    const ENDS: [char; 8] = ['。', '、', '，', '；', '！', '？', '」', '）'];
    let line = text[start..].find('\n').map_or(text.len(), |at| start + at);
    let open = text[start..line].chars().next()?;
    let quoted = Some(open)
        .filter(|c| matches!(c, '"' | '`' | '\''))
        .and_then(|quote| {
            let inside = start + quote.len_utf8();
            let is_last = |end: &usize| {
                let next = text[*end..line].chars().next();
                next.is_none_or(|c| c.is_whitespace() || c == '}' || BEHIND.contains(&c) || ENDS.contains(&c))
            };
            let mut closes = text[inside..line].match_indices(quote);
            closes.find_map(|(at, _)| (at > 0).then_some(inside + at + quote.len_utf8()).filter(is_last))
        });
    let end = quoted
        .unwrap_or_else(|| start + of(&text[start..line], |c| !c.is_whitespace() && !ENDS.contains(&c)));
    let is_dress = |c: char| DRESS.contains(&c) || BEHIND.contains(&c) || c == '(' || c.is_whitespace();
    let inner = text[start..end].trim_matches(is_dress);
    // As one value of several in a file, it is alone too.
    let is_in_data = quoted.is_some() && text[end..line].trim_start().starts_with([',', '}', ']']);
    let is_alone = is_in_data || text[end..line].trim_matches(is_dress).is_empty();
    let has_sign = inner
        .chars()
        .any(|c| !c.is_alphabetic() && (label == Label::Password || !c.is_whitespace()));
    let is_one = if inner.is_empty()
        || text[start..].starts_with(LEFT_OUT)
        || !is_alone && inner.chars().count() < SHORT
        || label == Label::Key && (inner.starts_with("https://") || inner.starts_with("http://"))
    {
        false
    } else if place == Place::Below {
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
            ("{\"password\": \"quay\"}", format!("{{\"password\": {out}}}")),
            (
                "{\"password\": \"quay7\", \"user\": \"kim\"}",
                format!("{{\"password\": {out}, \"user\": \"kim\"}}"),
            ),
            (
                "{\"password\": \"quay\", \"user\": \"kim\"}",
                format!("{{\"password\": {out}, \"user\": \"kim\"}}"),
            ),
            (
                "Password:\n```\nQuay7!harbour\n```\nthen",
                format!("Password:\n```\n{out}\n```\nthen"),
            ),
            (
                "Password: ```sh\nharbour\n```",
                format!("Password: ```sh\n{out}\n```"),
            ),
            (
                "Passwords:\n- Quay7harbour\n- Harbour8\n\n- the door",
                format!("Passwords:\n- {out}\n- {out}\n\n- the door"),
            ),
            ("PINs:\n1. 4711\n2. 4712", format!("PINs:\n1. {out}\n2. {out}")),
            ("Password\u{a0}: Quay77", format!("Password\u{a0}: {out}")),
            ("Password\t: Quay77", format!("Password\t: {out}")),
            ("clientSecret: quay7harbour", format!("clientSecret: {out}")),
            ("authToken=quay7harbour", format!("authToken={out}")),
            ("postgres://app:Quay#7@db.example/x", out.to_owned()),
            (
                "登録画面のpassword: Quay7。このあとに続く",
                format!("登録画面のpassword: {out}。このあとに続く"),
            ),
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
            "Keys: 'Esc' closes the page, 'Enter' sends the form, and 'Tab' goes on to the next field",
            "Key: 'the north door' is the one",
            "Passwords:\n- can be long\n- have a digit",
            "Password:\n```",
            "see https://shop.example?next=a:b@c",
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
        // The letters of its last line can be in the key too.
        assert_eq!(
            clean("-----BEGIN PRIVATE KEY-----\nabc\nBACKENDzzz\nmade\n-----END PRIVATE KEY-----\nb").text,
            format!("{LEFT_OUT}\nb")
        );
        // Who speaks of one, or copied its beginning alone, keeps the text after it.
        for (text, left) in [
            (
                "It begins with -----BEGIN RSA PRIVATE KEY----- and nothing before it.\nThen press",
                format!("It begins with {LEFT_OUT} and nothing before it.\nThen press"),
            ),
            (
                "-----BEGIN PRIVATE KEY-----\nmade\nupup\n\nThen\npress the button",
                format!("{LEFT_OUT}\n\nThen\npress the button"),
            ),
            (
                "-----BEGIN PRIVATE KEY----- MADEUPmadeupMADEUPmadeup then press",
                format!("{LEFT_OUT} then press"),
            ),
        ] {
            assert_eq!(clean(text).text, left);
        }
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
