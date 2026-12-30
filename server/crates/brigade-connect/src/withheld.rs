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
const DRESS: [char; 12] = ['*', '_', '"', '\'', '`', '“', '”', '„', '‘', '’', '«', '»'];
/// What can stand behind a word and is not known to be of it.
const BEHIND: [char; 8] = [',', ';', '.', '!', '?', ')', ']', ':'];
/// What ends a word in a text that is written with no blanks.
const ENDS: [char; 8] = ['。', '、', '，', '；', '！', '？', '」', '）'];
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
    const LAST: [&str; 6] = [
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
    } else if KEYS.contains(&one) || word == "pass" || LAST.iter().any(|name| one.ends_with(name)) {
        Some(Label::Key)
    } else {
        None
    }
}

/// Takes out of a text, as the board has it, what is found to be a password or a key.
#[must_use]
pub fn clean(text: &str) -> Cleaned {
    #[cfg(test)]
    assert!(!text.contains(tests::A_FAULT), "a fault on purpose");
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
        // The dashes that end one can begin the next.
        let next = edge(text, body, "BEGIN").map_or(text.len(), |(next, _)| next.max(body));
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
    const BLOCK: &str = " BLOCK";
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
            let mut end = from + name + NAME.len();
            end += if text[end..].starts_with(BLOCK) {
                BLOCK.len()
            } else {
                0
            };
            return Some((start, end + of(&text[end..], |c| c == '-')));
        }
    }
}

/// How far what follows the head of a key can be of the key: long words on its own line, then lines of one word.
fn key_lines(text: &str) -> usize {
    /// A word of that length is none of a sentence.
    const LONG: usize = 16;
    /// What a line between the head and the key can begin with.
    const HEADS: [&str; 5] = ["Proc-Type:", "DEK-Info:", "Version:", "Comment:", "Hash:"];
    let is_of_one = |word: &str| {
        word.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '\\'))
    };
    let (mut at, mut end, mut is_far, mut is_headed) = (0, 0, true, false);
    for line in text.split_inclusive('\n') {
        // It can stand in a quotation.
        let its = line.trim_start_matches(['>', ' ']);
        at += line.len() - its.len();
        if HEADS.iter().any(|head| its.starts_with(head)) {
            at += its.len();
            (is_headed, is_far) = (true, false);
            end = at - (its.len() - its.trim_end().len());
            continue;
        }
        for word in its.split_inclusive(char::is_whitespace) {
            let is = word.trim();
            at += word.len();
            if is.is_empty() {
                continue;
            }
            let is_line = is.len() == its.trim().len();
            if !is_of_one(is) || is.len() < LONG && (is_far || !is_line) {
                return end;
            }
            end = at - (word.len() - word.trim_end().len());
            is_headed = false;
        }
        // After an empty line a short word can be the text's again. The head's own line is one with nothing else on it.
        is_far = end > 0 && its.trim().is_empty() && !is_headed;
    }
    end
}

/// What stands behind "password:" and its like.
fn labelled(text: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    let lines: Vec<Range<usize>> = text
        .split('\n')
        .map(|line| {
            let at = start;
            start += line.len() + 1;
            at..at + line.len()
        })
        .collect();
    let mut cuts = Vec::new();
    // The line before which every list and block was read already: one label of it does not read the rest again.
    let mut read = 0;
    for (nth, line) in lines.iter().enumerate() {
        let mut from = line.start;
        while let Some(at) = text[from..line.end].find(char::is_alphabetic) {
            let at = from + at;
            let end = at + of(&text[at..line.end], char::is_alphabetic);
            from = end;
            let Some((label, end)) = label(&text[at..end]).and_then(|is| whole(text, line, at..end, is))
            else {
                continue;
            };
            let Some((sign, place)) = behind(text, line, end) else {
                continue;
            };
            let found = values(text, &lines, (nth, &mut read), sign, (label, place));
            // What goes on this line is read once. What is below it can have a label of its own.
            let last = found.iter().rfind(|cut| cut.end <= line.end);
            from = last.map_or(from, |cut| cut.end);
            cuts.extend(found);
        }
    }
    cuts
}

/// How many bytes of a text's beginning are of these characters.
fn of(text: &str, are: impl Fn(char) -> bool) -> usize {
    text.find(|c| !are(c)).unwrap_or(text.len())
}

/// The first so many characters of a text: nothing is looked for farther than that, so that no line is read again and again.
fn near(text: &str, most: usize) -> &str {
    let end = text.char_indices().nth(most).map_or(text.len(), |(at, _)| at);
    &text[..end]
}

/// Whether it stands between two words of a line.
fn is_blank(c: char) -> bool {
    c != '\n' && c.is_whitespace()
}

/// A label with what belongs to it, as in `password1`, `Password 1`, `PASSWORD_PROD` and "Password for the shop": what it makes
/// sure then, and where it ends. None for a key that is no secret, as a primary one is.
fn whole(text: &str, line: &Range<usize>, word: Range<usize>, label: Label) -> Option<(Label, usize)> {
    const OPEN: [&str; 11] = [
        "primary",
        "foreign",
        "public",
        "issue",
        "sort",
        "partition",
        "cache",
        "max",
        "min",
        "input",
        "output",
    ];
    const FOR: [&str; 11] = [
        "for ", "of ", "to ", "on ", "at ", "in ", "from ", "für ", "zum ", "zur ", "von ",
    ];
    let before = text[line.start..word.start].trim_end_matches(|c: char| is_blank(c) || c == '_' || c == '-');
    let before = before
        .rsplit(|c: char| !c.is_alphabetic())
        .next()
        .unwrap_or_default();
    if label == Label::Key && OPEN.contains(&lower(before).as_str()) {
        return None;
    }
    let mut end = word.end;
    let rest = &text[end..line.end];
    let digits = |text: &str| of(text, |c| c.is_ascii_digit());
    end += match rest.strip_prefix(' ') {
        Some(next) if digits(next) > 0 => 1 + digits(next),
        _ => digits(rest),
    };
    let rest = &text[end..line.end];
    let more = of(near(rest, 48), |c| c == '_' || c.is_alphanumeric());
    if rest.starts_with('_') && !rest[..more].trim_matches('_').is_empty() {
        return Some((Label::Key, end + more));
    }
    let next = rest.trim_start_matches(is_blank);
    if next.len() < rest.len() && FOR.iter().any(|word| next.starts_with(word)) {
        let of_words = of(near(next, 48), |c| c == ' ' || c.is_alphanumeric());
        return Some((Label::Key, line.end - next.len() + of_words));
    }
    Some((label, end))
}

/// Where what stands behind a label's sign begins, and what the sign makes sure. Between the two there may be what dresses the
/// word, and a remark in brackets.
fn behind(text: &str, line: &Range<usize>, end: usize) -> Option<(usize, Place)> {
    let skip = |at: usize| at + of(&text[at..line.end], |c| is_blank(c) || DRESS.contains(&c));
    let mut at = skip(end);
    if text[at..line.end].starts_with('(') {
        at = skip(at + near(&text[at..line.end], 64).find(')')? + 1);
    }
    let rest = &text[at..line.end];
    let sign = of(rest, |c| matches!(c, ':' | '=' | '：'));
    if sign > 0 {
        return Some((
            at + sign + usize::from(rest[sign..].starts_with('>')),
            Place::Beside,
        ));
    }
    let is_dash = at > end && (rest.starts_with("- ") || rest.starts_with("– "));
    (rest.starts_with('|') || is_dash)
        .then(|| (at + rest.chars().next().map_or(0, char::len_utf8), Place::Apart))
}

/// Where a word stands that is behind a label's sign.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// On the label's own line.
    Beside,
    /// Under it, in the next cell of a table or behind a dash: only a word that is alone there is meant.
    Apart,
}

/// What of a text stands behind a label's sign and is to go: a word, those that are counted up with it, each line of a list,
/// or a block that somebody made for it.
fn values(
    text: &str,
    lines: &[Range<usize>],
    (nth, read): (usize, &mut usize),
    sign: usize,
    (label, place): (Label, Place),
) -> Vec<Range<usize>> {
    let end = lines[nth].end;
    let mut at = sign;
    // What dresses the label ends behind the sign, as in `**Password:** word`, and what dresses the word goes with it.
    loop {
        at += of(&text[at..end], is_blank);
        let rest = &text[at..end];
        if is_fence(rest) {
            return fenced(text, lines, (nth + 1, read), label);
        }
        let dress = of(rest, |c| DRESS.contains(&c));
        if dress == 0 || !rest[dress..].is_empty() && !rest[dress..].starts_with(is_blank) {
            break;
        }
        at += dress;
    }
    if at < end {
        return beside(text, at..end, label, place);
    }
    if place == Place::Apart {
        return Vec::new();
    }
    let below = &lines[nth + 1..];
    let start = |line: &Range<usize>| line.start + of(&text[line.clone()], |c| is_blank(c) || c == '>');
    let Some(first) = below.iter().take(3).position(|line| start(line) < line.end) else {
        return Vec::new();
    };
    let first = nth + 1 + first;
    let below = &lines[first..];
    let at = start(&below[0]);
    if is_fence(&text[at..below[0].end]) {
        return fenced(text, lines, (first + 1, read), label);
    }
    if marker(&text[at..below[0].end]) == 0 {
        return value(text, at..below[0].end, label, Place::Apart)
            .into_iter()
            .collect();
    }
    let mut found = Vec::new();
    let mut is_after_empty = false;
    for (at, line) in below.iter().enumerate().take(MOST_LINES) {
        if first + at < *read {
            continue;
        }
        *read = first + at + 1;
        let at = start(line);
        let marker = marker(&text[at..line.end]);
        if at == line.end && !is_after_empty {
            is_after_empty = true;
            continue;
        }
        if marker == 0 {
            break;
        }
        is_after_empty = false;
        let item = at + marker..line.end;
        // "- shop: word" names what it is for first.
        let named = near(&text[item.clone()], 48).find([':', '=']).map(|sign| {
            let at = item.start + sign + 1;
            at + of(&text[at..line.end], is_blank)..line.end
        });
        let named = || value(text, named?, Label::Key, Place::Apart);
        found.extend(value(text, item, label, Place::Apart).or_else(named));
    }
    found
}

/// How many lines of a list or a block are read under one label.
const MOST_LINES: usize = 100;

/// Whether a line begins a block of code, with at most the name of its language.
fn is_fence(line: &str) -> bool {
    line.strip_prefix("```")
        .is_some_and(|kind| kind.trim().chars().all(char::is_alphanumeric))
}

/// What goes of a block that begins with these lines: all of a small one under "password", and of others each line that is one.
fn fenced(
    text: &str,
    lines: &[Range<usize>],
    (first, read): (usize, &mut usize),
    label: Label,
) -> Vec<Range<usize>> {
    /// A longer one is a program or a log.
    const SMALL: usize = 8;
    let from = first.max(*read).min(lines.len());
    let inside: Vec<Range<usize>> = lines[from..]
        .iter()
        .take(MOST_LINES)
        .take_while(|line| {
            !text[(*line).clone()]
                .trim_start_matches([' ', '>'])
                .starts_with("```")
        })
        .filter(|line| !text[(*line).clone()].trim().is_empty())
        .map(|line| line.start + of(&text[line.clone()], is_blank)..line.end)
        .collect();
    *read = from + inside.len();
    match (inside.first(), inside.last()) {
        (Some(first), Some(last)) if label == Label::Password && inside.len() <= SMALL => {
            std::iter::once(first.start..last.end).collect()
        }
        _ => {
            let each = inside.into_iter();
            each.filter_map(|line| value(text, line, label, Place::Apart))
                .collect()
        }
    }
}

/// The word that a line goes on with, and those that are counted up behind it: "quay7, quay8 and quay9".
fn beside(text: &str, rest: Range<usize>, label: Label, place: Place) -> Vec<Range<usize>> {
    const AND: [&str; 9] = [",", ";", "/", "&", "+", "and ", "or ", "und ", "oder "];
    let mut found: Vec<Range<usize>> = value(text, rest.clone(), label, place).into_iter().collect();
    while let Some(last) = found.last() {
        let mut at = last.end;
        let mut is_more = text[last.clone()].ends_with([',', ';']);
        loop {
            at += of(&text[at..rest.end], is_blank);
            let Some(and) = AND.iter().find(|and| text[at..rest.end].starts_with(**and)) else {
                break;
            };
            at += and.len();
            is_more = true;
        }
        let next = value(text, at..rest.end, Label::Key, Place::Beside).filter(|next| {
            let next = &text[next.clone()];
            next.contains(|c: char| c.is_ascii_digit()) && !next.contains([':', '='])
        });
        match next {
            Some(next) if is_more => found.push(next),
            _ => break,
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

/// Where the quotes that a text begins with are closed again, behind them: at one that a word does not go on after.
fn quoted(text: &str) -> Option<usize> {
    let open = text.chars().next()?;
    let closes: &[char] = match open {
        '"' | '`' | '\'' => &[open],
        '“' | '„' => &['”', '“'],
        '‘' => &['’'],
        '«' => &['»'],
        _ => return None,
    };
    let inside = open.len_utf8();
    let near = &near(text, 256)[inside..];
    let mut all = near.match_indices(closes).filter(|(at, _)| *at > 0);
    all.find_map(|(at, close)| {
        let end = inside + at + close.len();
        let next = text[end..].chars().next();
        let is_last =
            next.is_none_or(|c| c.is_whitespace() || c == '}' || BEHIND.contains(&c) || ENDS.contains(&c));
        is_last.then_some(end)
    })
}

/// The word that a line goes on with, when it is to go.
fn value(text: &str, rest: Range<usize>, label: Label, place: Place) -> Option<Range<usize>> {
    let line = &text[rest.clone()];
    let bare = line.trim_start_matches(DRESS);
    let is_address = bare.starts_with("https://") || bare.starts_with("http://");
    if line.starts_with(LEFT_OUT) || label == Label::Key && is_address {
        return None;
    }
    let quoted = quoted(line);
    let end = quoted.unwrap_or_else(|| {
        let is_cell = place == Place::Apart;
        of(line, |c| {
            !c.is_whitespace() && !ENDS.contains(&c) && !(is_cell && c == '|')
        })
    });
    let is_dress = |c: char| DRESS.contains(&c) || BEHIND.contains(&c) || c == '(' || c.is_whitespace();
    let inner = line[..end].trim_matches(is_dress);
    let is_short = inner.chars().take(SHORT).count() < SHORT;
    let after = &line[end..];
    let next = after.trim_start_matches(is_blank);
    // A remark in brackets behind it leaves it alone, and so does the next value of a file or the next cell of a table.
    let after = match near(next, 64).find(')') {
        Some(close) if next.starts_with('(') => &next[close + 1..],
        _ => after,
    };
    let is_alone = after.chars().all(is_dress)
        || quoted.is_some() && next.starts_with([',', '}', ']'])
        || place == Place::Apart && next.starts_with('|');
    let has_sign = match label {
        // An apostrophe is of a word: "Password: can't be shared".
        Label::Password => inner
            .chars()
            .any(|c| !c.is_alphabetic() && !matches!(c, '\'' | '’')),
        Label::Key => inner
            .chars()
            .any(|c| !c.is_alphabetic() && !c.is_whitespace() && !matches!(c, '\'' | '’' | '-')),
    };
    let is_one = if inner.is_empty() || is_short && (!is_alone || label == Label::Key) {
        false
    } else if place == Place::Apart {
        is_alone && has_sign
    } else {
        has_sign || label == Label::Password && is_alone
    };
    is_one.then_some(rest.start..rest.start + end)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// What a text has in it that is to be a fault, in the tests of what happens then.
    pub(crate) const A_FAULT: &str = "a fault, please";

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
            (
                "Password:\n```\nkim\nharbour7\n```\nthen",
                format!("Password:\n```\n{out}\n```\nthen"),
            ),
            (
                "Passwords: harbour7, quay8 and quay9 are for trying",
                format!("Passwords: {out} {out} and {out} are for trying"),
            ),
            ("PINs: 4711, 4712", format!("PINs: {out} {out}")),
            (
                "Passwords:\n\n- harbour7\n\n- quay8\n\n\n- quay9",
                format!("Passwords:\n\n- {out}\n\n- {out}\n\n\n- quay9"),
            ),
            (
                "password: “harbour quay 7” is for trying",
                format!("password: {out} is for trying"),
            ),
            ("Passwort: „hafen 7“", format!("Passwort: {out}")),
            ("pass: harbour7", format!("pass: {out}")),
            ("PASS=harbour7", format!("PASS={out}")),
            ("password1: harbour", format!("password1: {out}")),
            ("Password 1: harbour", format!("Password 1: {out}")),
            ("PASSWORD_PROD=harbour7", format!("PASSWORD_PROD={out}")),
            ("SECRET_KEY_BASE=harbour7", format!("SECRET_KEY_BASE={out}")),
            (
                "Password for the shop: harbour7",
                format!("Password for the shop: {out}"),
            ),
            (
                "| password | harbour7 | kim |",
                format!("| password | {out} | kim |"),
            ),
            ("Password - harbour7Quay", format!("Password - {out}")),
            (
                "Password: harbour (the shop)",
                format!("Password: {out} (the shop)"),
            ),
            (
                "Passwords:\n- shop: harbour7\n- quay8 (test)\n- harbour\n- quay9",
                format!("Passwords:\n- shop: {out}\n- {out} (test)\n- harbour\n- {out}"),
            ),
            (
                "Passwords:\n- password: harbour\n- quay8",
                format!("Passwords:\n- password: {out}\n- {out}"),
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
            "Password: can't be shared",
            "Password: isn’t known yet",
            "The key: don't rush",
            "Secret: high-level plan",
            "Token: pre-paid card",
            "Access token:\n- read-only\n- log in",
            "max_tokens: 4096",
            "Issue key: ABC-123",
            "Primary key: user_id",
            "Keys:\n- F5",
            "Token: n/a",
            "Password - see below",
            "| password | must be 8 long |",
            "PASSWORD_MIN_LENGTH=8",
            "The key to success: 3 things to do",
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
            (
                "> -----BEGIN PRIVATE KEY-----\n> MADEUPmadeupMADEUPmadeup\n> up==\n\nThen press",
                format!("> {LEFT_OUT}\n\nThen press"),
            ),
            (
                "-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,MADE\nDEK-Info: UP,1\n\nMADEUPmadeupMADEUP\nup\n\nThen press",
                format!("{LEFT_OUT}\n\nThen press"),
            ),
            (
                "-----BEGIN MADE UP PRIVATE KEY BLOCK-----\nmade\n-----END MADE UP PRIVATE KEY BLOCK----- b",
                format!("{LEFT_OUT} b"),
            ),
            (
                "-----BEGIN PRIVATE KEY-----BEGIN PRIVATE KEY-----",
                LEFT_OUT.to_owned(),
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

    /// Any text is read, whatever is in it: one that is not would end the server.
    #[test]
    fn no_text_stops_it() {
        const PARTS: [&str; 44] = [
            "password",
            "Passwords",
            "key",
            "PIN",
            "pass",
            ":",
            "=",
            "：",
            " ",
            " ",
            "\n",
            "\n",
            "\t",
            "\u{a0}",
            "-",
            "- ",
            "-----",
            "BEGIN",
            "END",
            " PRIVATE KEY",
            " BLOCK",
            "```",
            "`",
            "'",
            "\"",
            "“",
            "”",
            "„",
            "«",
            "»",
            "(",
            ")",
            "|",
            "> ",
            "1. ",
            "*",
            "_",
            "é",
            "。",
            "ß7",
            "harbour7",
            ",",
            " and ",
            "://a:b@",
        ];
        // The numbers of a small generator: the same each time.
        let mut state: u64 = 758;
        let mut next = |most: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(state >> 33).unwrap() % most
        };
        for _ in 0..60_000 {
            let text: String = (0..next(24)).map(|_| PARTS[next(PARTS.len())]).collect();
            let cleaned = clean(&text);
            assert!(cleaned.is_held || cleaned.text == text, "{text:?}");
        }
    }

    /// A text of one long line is read in one go, whatever it repeats.
    #[test]
    fn a_long_line_takes_no_longer_than_many_short_ones() {
        let parts = [
            "key: ",
            "key (",
            "key: ' ",
            "password:** ",
            "key:https://",
            "key:",
            "Passwords:\n- ",
            "- key:\n",
            "key for a ",
            "-----BEGIN PRIVATE KEY",
            "BEGIN",
            "password: a, ",
            "key____",
            "pass -",
            "password: “",
            "://a@:",
        ];
        let from = std::time::Instant::now();
        for part in parts {
            let _ = clean(&part.repeat(200_000 / part.len()));
        }
        // Not a bound on the speed of a machine: each of them took minutes when it was read again and again.
        assert!(from.elapsed().as_secs() < 60, "{:?}", from.elapsed());
    }
}
