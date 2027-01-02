//! The passwords and the keys that a text of another tool is not to bring onto the board.
//!
//! The board refuses a text that has a known key's shape in it, whole. What comes from another tool nobody can be asked
//! about, so here the passage goes and the text stays, and the rule is stricter: whatever stands behind "password:" goes too,
//! also when it may be none. A passage is found by the word before it, so nothing says of a text that there is none in it.

use std::ops::Range;

use brigade_board::text::{carries_credential, lower};

use crate::apart::apart;
use crate::source::{Behind, Line, Other, Source, SourceBoard, SourceCard, Ways};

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

/// A source of which the texts that no other step looks through have nothing in them that is held back: what stands beside a card's text,
/// how the tool calls where it stands, what it asks for before a card goes, its releases, and what ends work there. None where none of them says anything.
#[must_use]
pub fn looked_through(source: &Source) -> Option<Source> {
    let has_any = |board: &SourceBoard| {
        let says = |card: &SourceCard| {
            let has_ways = matches!(&card.ways, Ways::These(ways) if !ways.is_empty());
            has_ways || !(card.lines.is_empty() && card.stands_as.is_empty() && card.ended_as.is_empty())
        };
        board.releases.is_some()
            || !board.ends.is_empty()
            || !board.behind.is_empty()
            || !board.aside.is_empty()
            || board.cards.iter().any(says)
    };
    if !source.boards.iter().any(has_any) {
        return None;
    }
    // One over which there is a fault says nothing, and stops nothing else.
    let look = |text: &mut String| {
        let held = || Cleaned {
            text: WHOLE_LEFT_OUT.to_owned(),
            is_held: true,
        };
        *text = apart(|| clean(text)).unwrap_or_else(held).text;
    };
    let other = |other: &mut Other| other.title.iter_mut().for_each(look);
    let mut source = source.clone();
    for board in &mut source.boards {
        board.aside.iter_mut().for_each(|card| look(&mut card.stands_as));
        for card in &mut board.cards {
            look(&mut card.stands_as);
            look(&mut card.ended_as);
            if let Ways::These(ways) = &mut card.ways {
                let wants = ways.iter_mut().flat_map(|way| &mut way.wants);
                wants.for_each(|one| look(&mut one.field));
            }
            for line in &mut card.lines {
                match line {
                    Line::Due(_) | Line::ReportedBy(_) => {}
                    Line::Priority(text) => look(text),
                    Line::PartOf(one) => other(one),
                    Line::Linked(all) => {
                        for (how, one) in all {
                            look(how);
                            other(one);
                        }
                    }
                }
            }
        }
        for release in board.releases.iter_mut().flatten() {
            look(&mut release.name);
            look(&mut release.text);
        }
        for end in &mut board.ends {
            look(&mut end.name);
            end.lacks.iter_mut().flatten().for_each(look);
        }
        for behind in &mut board.behind {
            if let Behind::AboveEpics { types, .. } = behind {
                types.iter_mut().for_each(look);
            }
        }
    }
    Some(source)
}

/// What goes around a word and is none of it.
const DRESS: [char; 13] = ['*', '_', '~', '"', '\'', '`', '“', '”', '„', '‘', '’', '«', '»'];
/// What can stand behind a word and is not known to be of it.
const BEHIND: [char; 8] = [',', ';', '.', '!', '?', ')', ']', ':'];
/// What ends a word in a text that is written with no blanks.
const ENDS: [char; 8] = ['。', '、', '，', '；', '！', '？', '」', '）'];
/// A shorter word with more behind it is an amount or a number: "Password: 8 characters or more".
const SHORT: usize = 4;

/// How sure a word makes that what follows is one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Label {
    /// "password": whatever is said to be it goes.
    Password,
    /// "key": it says many other things as well, so what goes has a digit or a sign in it.
    Key,
}

fn label(text: &str, line: &Range<usize>, at: Range<usize>) -> Option<Label> {
    const PASSWORDS: [&str; 7] = [
        "password",
        "passwort",
        "passcode",
        "passwd",
        "passphrase",
        "kennwort",
        "pwd",
    ];
    /// Words for it that are also the end of others.
    const ALONE: [&str; 20] = [
        "pw",
        "contraseña",
        "contrasena",
        "senha",
        "wachtwoord",
        "lösenord",
        "adgangskode",
        "passord",
        "salasana",
        "hasło",
        "heslo",
        "parola",
        "пароль",
        "şifre",
        "パスワード",
        "密码",
        "密碼",
        "비밀번호",
        "passkey",
        "geheimwort",
    ];
    const KEYS: [&str; 6] = ["key", "secret", "token", "pin", "credential", "cred"];
    const LAST: [&str; 6] = [
        "apikey",
        "accesskey",
        "secretkey",
        "privatekey",
        "secret",
        "token",
    ];
    let word = lower(&text[at.clone()]);
    let one = word.strip_suffix('s').unwrap_or(&word);
    let is_mot_de_passe = || {
        let before = text[line.start..at.start].trim_end_matches(is_blank);
        let before = before
            .strip_suffix("de")
            .map(|before| before.trim_end_matches(is_blank));
        before.is_some_and(|before| {
            let mut last = before.chars().rev().take(4).collect::<Vec<char>>();
            last.reverse();
            lower(&last.into_iter().collect::<String>())
                .trim_end_matches('s')
                .ends_with("mot")
        })
    };
    if PASSWORDS.iter().any(|name| one.ends_with(name))
        || ALONE.contains(&one)
        || ["パスワード", "密码", "密碼", "비밀번호"]
            .iter()
            .any(|name| one.ends_with(name))
        || one == "passe" && is_mot_de_passe()
    {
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
    without(text, cuts_of(text))
}

/// The same for a text that stands under a heading of its own, as that of a card stands under its title: when that is "Shop
/// password", the first thing in the text can be it.
#[must_use]
pub fn clean_under(heading: &str, text: &str) -> Cleaned {
    let its = clean(text);
    let whole = format!("{heading}\n{text}");
    let start = whole.len() - text.len();
    if !labelled(&format!("{heading}\nharbour7"))
        .iter()
        .any(|cut| cut.start >= start)
    {
        return its;
    }
    let under = labelled(&whole).into_iter().filter(|cut| cut.start >= start);
    let mut cuts: Vec<Range<usize>> = under.map(|cut| cut.start - start..cut.end - start).collect();
    cuts.extend(cuts_of(text));
    without(text, cuts)
}

/// Whether something in a text that goes to a tool is to be held back: as it is written, or as people read it there, where a sign that stands
/// for itself has no stroke before it any more.
#[must_use]
pub fn has_password(heading: &str, text: &str) -> bool {
    clean_under(heading, text).is_held
        || text.contains('\\') && clean_under(heading, &text.replace('\\', "")).is_held
}

/// Where a text has what is found to be a password or a key.
fn cuts_of(text: &str) -> Vec<Range<usize>> {
    let mut cuts = private_keys(text);
    cuts.extend(words(text).filter(|word| {
        let word = &text[word.clone()];
        carries_credential(word) || has_userinfo(word)
    }));
    cuts.extend(labelled(text));
    cuts
}

fn without(text: &str, mut cuts: Vec<Range<usize>>) -> Cleaned {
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
    let ends = ends_of_blocks(text, &lines);
    let of = Lines {
        text,
        all: &lines,
        ends: &ends,
    };
    let mut cuts = Vec::new();
    let mut read = Read::default();
    for (nth, line) in lines.iter().enumerate() {
        let mut from = line.start;
        let mut odd = None;
        while let Some(at) = text[from..line.end].find(char::is_alphabetic) {
            let at = from + at;
            let end = at + self::of(&text[at..line.end], char::is_alphabetic);
            from = end;
            let Some((label, end)) = label(text, line, at..end).and_then(|is| whole(text, line, at..end, is))
            else {
                continue;
            };
            let Some((sign, is)) = behind(text, line, at, (label, end)) else {
                continue;
            };
            let odd = odd.get_or_insert_with(|| Odd::of(text, line));
            let found = of.values((nth, &mut read), odd, sign, (label, is));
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

/// Whether it stands between two words of a line. Some that do are seen by nobody.
fn is_blank(c: char) -> bool {
    c != '\n' && c.is_whitespace() || matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}')
}

/// How much of a text's beginning is a mark of HTML or a blank of its own. Another word in such brackets can be what is looked for.
fn tag(text: &str) -> usize {
    const BLANK: &str = "&nbsp;";
    const NAMES: [&str; 30] = [
        "a",
        "b",
        "big",
        "blockquote",
        "br",
        "code",
        "dd",
        "div",
        "dt",
        "em",
        "font",
        "h1",
        "h2",
        "h3",
        "h4",
        "i",
        "kbd",
        "li",
        "mark",
        "p",
        "pre",
        "s",
        "samp",
        "small",
        "span",
        "strong",
        "td",
        "th",
        "tt",
        "u",
    ];
    if text.starts_with(BLANK) {
        return BLANK.len();
    }
    let Some(inside) = text.strip_prefix('<') else {
        return 0;
    };
    let inside = inside.strip_prefix('/').unwrap_or(inside);
    let name = &inside[..of(near(inside, 12), |c| c.is_ascii_alphanumeric())];
    if !NAMES.contains(&name.to_ascii_lowercase().as_str()) {
        return 0;
    }
    let is_ended = inside[name.len()..].starts_with(|c: char| c == '>' || c == '/' || is_blank(c));
    let end = near(text, 256).find('>').filter(|_| is_ended);
    end.map_or(0, |end| end + 1)
}

/// How much of a text's beginning only dresses what is behind it.
fn dress(text: &str) -> usize {
    let mut at = 0;
    loop {
        let more = of(&text[at..], |c| is_blank(c) || DRESS.contains(&c));
        let more = more + tag(&text[at + more..]);
        if more == 0 {
            return at;
        }
        at += more;
    }
}

/// A label with what belongs to it, as in `password1`, `Password 1`, `PASSWORD_PROD` and "Password for the shop": what it makes
/// sure then, and where it ends. None for a key that is no secret, as a primary one is.
fn whole(text: &str, line: &Range<usize>, word: Range<usize>, label: Label) -> Option<(Label, usize)> {
    const OPEN: [&str; 16] = [
        "primary",
        "foreign",
        "public",
        "issue",
        "jira",
        "project",
        "ticket",
        "sort",
        "partition",
        "cache",
        "max",
        "min",
        "input",
        "output",
        "season",
        "tests",
    ];
    /// Before "password" they make it something that is done, or that is wrong with it: "Reset password: no mail comes".
    const ACTS: [&str; 16] = [
        "reset",
        "forgot",
        "forgotten",
        "change",
        "changing",
        "lost",
        "update",
        "missing",
        "wrong",
        "invalid",
        "incorrect",
        "show",
        "hide",
        "without",
        "no",
        "expired",
    ];
    const FOR: [&str; 11] = [
        "for ", "of ", "to ", "on ", "at ", "in ", "from ", "für ", "zum ", "zur ", "von ",
    ];
    let before = text[line.start..word.start].trim_end_matches(|c: char| is_blank(c) || c == '_' || c == '-');
    let before = before
        .rsplit(|c: char| !c.is_alphabetic())
        .next()
        .unwrap_or_default();
    let before = lower(before);
    if label == Label::Key && OPEN.contains(&before.as_str()) {
        return None;
    }
    let label = if ACTS.contains(&before.as_str()) {
        Label::Key
    } else {
        label
    };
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
        return Some((label, end + more));
    }
    let next = rest.trim_start_matches(is_blank);
    if next.len() < rest.len() {
        let of_words = of(near(next, 48), |c| c == ' ' || c.is_alphanumeric());
        let at = line.end - next.len() + of_words;
        if FOR.iter().any(|word| next.starts_with(word)) {
            return Some((label, at));
        }
        // "Password shop: …" is one, and "Password rules: …" is none: a word tells them apart.
        let is_named = of_words > 0 && next[of_words..].starts_with([':', '=']) && said_to_be(next) == 0;
        if is_named {
            return Some((Label::Key, at));
        }
    }
    Some((label, end))
}

/// How long the word is by which a text goes on with what something is.
fn said_to_be(text: &str) -> usize {
    const IS: [&str; 8] = ["is", "was", "ist", "lautet", "est", "es", "são", "é"];
    let word = lower(&near(text, 8)[..of(near(text, 8), char::is_alphabetic)]);
    if IS.contains(&word.as_str()) {
        word.len()
    } else {
        0
    }
}

/// How a word is said to be one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sign {
    /// "password: …": whatever stands there is one.
    Sure,
    /// "password - …" and the like: only a word that looks like one is.
    Dash,
    /// "the password is …" and "password …": only the next word can be.
    Next,
    /// The next cell of a table.
    Cell,
    /// The label ends its line, as a heading: what is under it can be.
    Heading,
}

/// Where what stands behind a label begins, and what is between the two. That can also be what dresses the word, and a remark in
/// brackets.
fn behind(
    text: &str,
    line: &Range<usize>,
    start: usize,
    (label, end): (Label, usize),
) -> Option<(usize, Sign)> {
    /// How far away a sign can be.
    const FAR: usize = 96;
    const SIGNS: [&str; 8] = [":", "=", "：", "＝", "→", "⇒", "->", "–>"];
    let skip = |at: usize| at + dress(&text[at..line.end]);
    let mut at = skip(end);
    for (open, close) in [("]", ']'), ("(", ')'), ("[", ']')] {
        if text[at..line.end].starts_with(open) {
            at = skip(at + near(&text[at..line.end], 64).find(close)? + 1);
        }
    }
    let sign = |at: usize| {
        let rest = &text[at..line.end];
        let first = SIGNS.iter().find(|sign| rest.starts_with(**sign))?.len();
        let more = of(&rest[first..], |c| matches!(c, ':' | '=' | '：' | '＝'));
        let end = at + first + more;
        Some(end + usize::from(text[end..line.end].starts_with('>')))
    };
    if let Some(end) = sign(at) {
        return Some((end, Sign::Sure));
    }
    let rest = &text[at..line.end];
    if rest.starts_with('|') {
        return Some((at, Sign::Cell));
    }
    if at > end
        && let Some(next) = rest.strip_prefix(['-', '–', '—'])
        && next.starts_with(|c| is_blank(c) || DRESS.contains(&c))
    {
        return Some((line.end - next.len(), Sign::Dash));
    }
    if label != Label::Password {
        return None;
    }
    if rest.is_empty() {
        /// A longer line that ends with the word is a sentence.
        const HEADING: usize = 48;
        let is_heading = near(&text[line.start..], HEADING).len() > start - line.start;
        return is_heading.then_some((line.end, Sign::Heading));
    }
    // More words stand between, as in "Password, the new one: …".
    let far = near(rest, FAR);
    let far = &far[..far.find(['.', '!', '|']).unwrap_or(far.len())];
    if let Some(sign) = far
        .find([':', '='])
        .filter(|sign| !far[*sign..].starts_with("://"))
    {
        let is_plain = !words(&far[..sign]).any(|word| is_odd(&far[word]));
        if is_plain && said_to_be(rest) == 0 {
            return Some((line.end - rest.len() + sign + 1, Sign::Dash));
        }
    }
    if at == end {
        let next = rest.strip_prefix([',', ';', '?', '>', '/']);
        return next.map(|next| (line.end - next.len(), Sign::Next));
    }
    let is = said_to_be(rest);
    let after = skip(at + is);
    if is > 0
        && let Some(end) = sign(after)
    {
        return Some((end, Sign::Sure));
    }
    Some((after, Sign::Next))
}

/// The words of a line that look like a password, each with a digit in it, so that no label reads the line again for them.
struct Odd {
    all: Vec<Range<usize>>,
    /// Where the last one begins that is hardly anything else, being long and with letters too.
    last_sure: Option<usize>,
}

impl Odd {
    fn of(text: &str, line: &Range<usize>) -> Self {
        let words = words(&text[line.clone()]).map(|word| line.start + word.start..line.start + word.end);
        let all: Vec<Range<usize>> = words.filter(|word| is_odd(&text[word.clone()])).collect();
        let last_sure = all.iter().rfind(|word| is_sure(&text[(*word).clone()]));
        Self {
            last_sure: last_sure.map(|word| word.start),
            all,
        }
    }

    /// Where those from there on begin and end.
    fn from(&self, at: usize) -> Option<Range<usize>> {
        let first = self.all.partition_point(|word| word.start < at);
        Some(self.all.get(first)?.start..self.all.last()?.end)
    }
}

/// Whether a word that stands anywhere can be a password: it has a digit in it, is not short, and is no address and no setting.
fn is_odd(word: &str) -> bool {
    let bare = bare(word);
    bare.contains(|c: char| c.is_ascii_digit())
        && bare.chars().count() >= SHORT
        && !bare.trim_end_matches('=').contains([':', '='])
}

fn is_sure(word: &str) -> bool {
    const LONG: usize = 8;
    let bare = bare(word);
    bare.chars().count() >= LONG && bare.contains(char::is_alphabetic)
}

fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| DRESS.contains(&c) || BEHIND.contains(&c) || c == '(')
}

/// Whether there is anything in it but signs.
fn has_word(text: &str) -> bool {
    text.contains(char::is_alphanumeric)
}

/// A text by its lines, for what stands under a label.
struct Lines<'a> {
    text: &'a str,
    all: &'a [Range<usize>],
    /// Which of them end a block that began in a line above. The block behind such a one is no answer to a label in it.
    ends: &'a [bool],
}

/// What of the lines under a label goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Under {
    /// All that stands there as an answer to it.
    All,
    /// A line that is one word, or has one that looks like a password: something else stood behind the label.
    OneWord,
    /// Only what looks like one: the label had no sign.
    LooksLikeOne,
}

/// Whether what stands behind "password:" says that it comes below, is a remark, or is a picture.
fn points_on(rest: &str) -> bool {
    const ON: [&str; 10] = [
        "below",
        "follows",
        "following",
        "next",
        "underneath",
        "under",
        "here",
        "unten",
        "folgt",
        "folgende",
    ];
    let rest = rest.trim();
    let is_remark =
        rest.starts_with("<!--") || rest.starts_with("![") || rest.starts_with('(') && rest.ends_with(')');
    is_remark
        || rest.ends_with([':', '：', '↓', '…'])
        || words(near(rest, 256)).any(|word| ON.contains(&lower(bare(&rest[word])).as_str()))
}

/// The line before which every list and every block was read already, by how sure the word above it made that one is there: a label in a
/// list does not read the rest of it again, and one that is surer does. A list says nothing of a block, which is read in another way.
#[derive(Default)]
struct Read {
    lists: [usize; 3],
    blocks: [usize; 2],
}

/// How many lines of a list, a block or a table are read under one label.
const MOST_LINES: usize = 100;

impl Lines<'_> {
    /// What of a text stands behind a label's sign and is to go. After "password:" that is all that can be one: the rest of the
    /// line, or what stands under it when there is nothing. After "key:", which says many other things too, it is what looks like one.
    fn values(
        &self,
        (nth, read): (usize, &mut Read),
        odd: &Odd,
        sign: usize,
        (label, is): (Label, Sign),
    ) -> Vec<Range<usize>> {
        let text = self.text;
        let end = self.all[nth].end;
        match is {
            Sign::Next => {
                let at = sign + of(&text[sign..end], is_blank);
                let next = value(text, at..end, Label::Key, Place::Beside);
                let next = next.filter(|word| text[word.clone()].contains(|c: char| c.is_ascii_digit()));
                return next.into_iter().collect();
            }
            Sign::Cell => return self.cells(nth, sign),
            Sign::Heading if self.heads_a_table(nth) => return self.cells(nth, sign),
            Sign::Heading => return self.below((nth + 1, read), (label, Under::LooksLikeOne)),
            Sign::Sure | Sign::Dash => {}
        }
        let mut at = sign;
        // What dresses the label ends behind the sign, as in `**Password:** word`, and what dresses the word goes with it.
        loop {
            at += of(&text[at..end], is_blank);
            let rest = &text[at..end];
            if is_fence(rest) {
                let Some(next) = self.past_nothing(nth) else {
                    return self.fenced((nth + 1, read), (label, label == Label::Password));
                };
                let under = if label == Label::Password {
                    Under::All
                } else {
                    Under::LooksLikeOne
                };
                return self.below((next, read), (label, under));
            }
            let dress = of(rest, |c| DRESS.contains(&c));
            let is_of_label =
                rest[dress..].is_empty() || rest[dress..].starts_with(is_blank) || tag(&rest[dress..]) > 0;
            let more = if is_of_label { dress } else { 0 };
            let more = more + tag(&rest[more..]);
            if more == 0 {
                break;
            }
            at += more;
        }
        let rest = &text[at..end];
        let is_sure = label == Label::Password && is == Sign::Sure;
        if !has_word(rest) {
            // A sign alone says that it comes below, as `|` and `\` do, and more of them can be a password.
            let is_one = is_sure && rest.trim().chars().count() >= SHORT;
            let mut found: Vec<Range<usize>> = is_one.then_some(at..end).into_iter().collect();
            found.extend(self.below(
                (nth + 1, read),
                (
                    label,
                    if is_sure && !is_one {
                        Under::All
                    } else {
                        Under::LooksLikeOne
                    },
                ),
            ));
            return found;
        }
        if !is_sure {
            return looks_like_one(text, at..end, odd).into_iter().collect();
        }
        if let Some(only) = of_a_file(text, at..end) {
            return vec![only];
        }
        let trimmed = at + rest.trim_end_matches(is_blank).len();
        let mut found: Vec<Range<usize>> = std::iter::once(at..trimmed).collect();
        let is_open = rest.ends_with('\\')
            || rest.starts_with(['"', '“', '„', '`'])
                && quoted(rest).is_none()
                && !rest.chars().skip(1).any(|c| matches!(c, '"' | '`' | '”'));
        // "see below" is none, nor is a picture or a remark, and then the next lines can have it.
        let is_other = rest.starts_with(['!', '<', '(', '[']) || !words(rest).any(|word| is_odd(&rest[word]));
        if is_open || points_on(rest) {
            found.extend(self.below((nth + 1, read), (label, Under::All)));
        } else if is_other {
            found.extend(self.below((nth + 1, read), (label, Under::OneWord)));
        }
        found
    }

    /// What goes of the lines under a label. For [`Under::All`] that is all that stands there as an answer to it: the next line, a
    /// list or a block, and after that each line that is one word or has one that looks like a password. Else only what looks like
    /// one goes, and a name before it, as in "User: kim", is passed over.
    fn below(&self, (first, read): (usize, &mut Read), (label, under): (Label, Under)) -> Vec<Range<usize>> {
        let text = self.text;
        let is_sure = under == Under::All;
        let start = |line: &Range<usize>| line.start + of(&text[line.clone()], |c| is_blank(c) || c == '>');
        let is_empty = |line: &Range<usize>| {
            let its = &text[start(line)..line.end];
            !is_fence(its) && !has_word(&its[dress(its)..]) && its.chars().count() < SHORT + tag(its)
        };
        let (above, mut first) = (first, first);
        loop {
            let most = if is_sure { 8 } else { 3 };
            let Some(line) = self.all.get(first).filter(|_| first < above + most) else {
                return Vec::new();
            };
            let next = if is_empty(line) {
                Some(first + 1)
            } else if is_fence(&text[start(line)..line.end]) {
                // Nor does a block with nothing in it answer the label.
                self.past_nothing(first)
            } else {
                None
            };
            let Some(next) = next else { break };
            first = next;
        }
        let all = &self.all[first..];
        let at = start(&all[0]);
        if is_fence(&text[at..all[0].end]) {
            return self.fenced((first + 1, read), (label, is_sure));
        }
        let looks = |line: Range<usize>| value(text, line, label, Place::Apart);
        let has_one = |line: &Range<usize>| {
            let its = &text[line.clone()];
            words(its).nth(1).is_none() || words(its).any(|word| is_odd(&its[word]))
        };
        let is_list = marker(&text[at..all[0].end]) > 0;
        let read = &mut read.lists[usize::from(label == Label::Password) + usize::from(is_sure)];
        let mut found = Vec::new();
        let (mut is_after_empty, mut is_after_cut) = (first > above, false);
        for (nth, line) in all.iter().enumerate().take(MOST_LINES) {
            if is_list && first + nth < *read {
                continue;
            }
            let at = start(line);
            if is_list {
                *read = first + nth + 1;
            }
            if at == line.end {
                if is_list && !is_after_empty {
                    (is_after_empty, is_after_cut) = (true, false);
                    continue;
                }
                break;
            }
            let marker = marker(&text[at..line.end]);
            let item = at + marker..line.end;
            let mut is_passed = false;
            let cut = if marker > 0 && is_list {
                let named = || self.named(item.clone());
                if is_sure {
                    Some(item)
                } else {
                    looks(item.clone()).or_else(named)
                }
            } else if is_list {
                // An item that goes on in the next line.
                Some(item).filter(|item| is_after_cut && !is_after_empty && has_one(item))
            } else if label != Label::Password {
                looks(item)
            } else if let Some(field) = self.field(item.clone()) {
                is_passed = true;
                field
            } else if is_sure {
                Some(item).filter(|item| nth == 0 || has_one(item))
            } else {
                let its = &text[item.clone()];
                let is_word = words(its).nth(1).is_none() && has_word(its);
                is_passed = is_word;
                let is_one = is_word && under == Under::OneWord || words(its).any(|word| is_odd(&its[word]));
                looks(item.clone()).or(is_one.then_some(item))
            };
            is_after_empty = false;
            is_after_cut = cut.is_some();
            let is_last = if is_list {
                marker == 0 && !is_after_cut
            } else {
                label != Label::Password || !is_after_cut && !is_passed && (!is_sure || nth > 0)
            };
            found.extend(cut);
            if is_last {
                break;
            }
        }
        found
    }

    /// "- shop: word" names what it is for first.
    fn named(&self, item: Range<usize>) -> Option<Range<usize>> {
        let sign = near(&self.text[item.clone()], 48).find([':', '='])?;
        let at = item.start + sign + 1;
        let at = at + of(&self.text[at..item.end], is_blank);
        value(self.text, at..item.end, Label::Key, Place::Apart)
    }

    /// For a line that begins with a name of its own, as "User: kim": what looks like a password behind that. None for any other.
    fn field(&self, line: Range<usize>) -> Option<Option<Range<usize>>> {
        let its = near(&self.text[line.clone()], 48);
        let sign = its.find(": ").or_else(|| its.strip_suffix(':').map(str::len))?;
        let is_name = its[..sign]
            .chars()
            .all(|c| c.is_alphabetic() || c == ' ' || DRESS.contains(&c));
        let at = line.start + sign + 1;
        is_name.then(|| looks_like_one(self.text, at..line.end, &Odd::of(self.text, &line)))
    }

    /// Where the text goes on behind a block that begins in this line, when nothing is in it and nothing but a language behind its marks.
    fn past_nothing(&self, nth: usize) -> Option<usize> {
        let line = |nth: usize| self.all.get(nth).map(|line| &self.text[line.clone()]);
        let begins = line(nth).filter(|_| !self.ends[nth])?;
        let (marks, behind) = marks(begins);
        let next = (nth + 1..nth + 8).find(|nth| line(*nth).is_none_or(|line| !line.trim().is_empty()))?;
        let behind = begins[behind..].trim();
        let is_nothing = (!has_word(behind) || is_known_language(behind)) && closes(line(next)?, marks);
        is_nothing.then_some(next + 1)
    }

    /// What goes of a block whose first line is behind its marks: all of it where the label is sure, and else each line that is one. What
    /// stands behind the marks goes as well, unless it is the name of a language.
    fn fenced(
        &self,
        (first, read): (usize, &mut Read),
        (label, is_sure): (Label, bool),
    ) -> Vec<Range<usize>> {
        let text = self.text;
        let its = usize::from(is_sure);
        let from = first.max(read.blocks[its]).min(self.all.len());
        let most = if is_sure { usize::MAX } else { MOST_LINES };
        let line = self.all[first - 1].clone();
        let (marks, behind) = marks(&text[line.clone()]);
        // These marks can be the end of the block that the label is in. Then it goes up to the next ones.
        let is_end = self.ends[first - 1] && marks == 3;
        let goes_on = |line: &&Range<usize>| {
            let its = &text[(*line).clone()];
            !closes(its, marks) && !(is_end && its.trim_start_matches([' ', '>']).starts_with("```"))
        };
        let inside = self.all[from..].iter().take(most);
        let inside: Vec<Range<usize>> = inside.take_while(goes_on).cloned().collect();
        let end = from + inside.len();
        read.blocks[its] = end;
        let inside = inside
            .into_iter()
            .filter(|line| !text[line.clone()].trim().is_empty());
        let mut inside = inside
            .map(|line| line.start + of(&text[line.clone()], is_blank)..line.end)
            .peekable();
        let behind = line.start + behind..line.end;
        let is_alone = from == first && !is_end && inside.peek().is_none();
        let behind = (is_alone || !is_language(text[behind.clone()].trim())).then_some(behind);
        let behind = behind.filter(|behind| has_word(&text[behind.clone()]));
        if is_sure {
            let first = inside.next();
            let last = inside.next_back().or_else(|| first.clone());
            let all = first.zip(last).map(|(first, last)| first.start..last.end);
            // With nothing else in the block that word can also be a language that is not known here, and the answer comes below.
            let below = if is_alone {
                self.below((end + 1, read), (label, Under::OneWord))
            } else {
                Vec::new()
            };
            return behind.into_iter().chain(all).chain(below).collect();
        }
        let behind = behind.and_then(|behind| value(text, behind, label, Place::Apart));
        let inside = inside.filter_map(|line| {
            let at = line.start + of(&text[line.clone()], |c| is_blank(c) || c == '>');
            let item = at + marker(&text[at..line.end])..line.end;
            let line = if has_word(&text[item.clone()]) {
                item
            } else {
                at..line.end
            };
            value(text, line, Label::Key, Place::Apart)
        });
        behind.into_iter().chain(inside).collect()
    }

    /// Whether a line is the first of a table: the next one is of signs alone.
    fn heads_a_table(&self, nth: usize) -> bool {
        let is_rule = |line: &Range<usize>| {
            let its = self.text[line.clone()].trim();
            its.contains('-') && its.contains('|') && its.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
        };
        self.all.get(nth + 1).is_some_and(is_rule)
    }

    /// The cell beside a label when it has what looks like a password, or all under it when the label heads a column.
    fn cells(&self, nth: usize, at: usize) -> Vec<Range<usize>> {
        /// No table that somebody reads has more.
        const COLUMNS: usize = 32;
        let text = self.text;
        let line = &self.all[nth];
        let cell = |from: usize, end: usize| {
            let its = &text[from..end];
            let its = &its[..pipes(its).next().unwrap_or(its.len())];
            let start = from + of(its, is_blank);
            start..start.max(from + its.trim_end_matches(is_blank).len())
        };
        if !self.heads_a_table(nth) {
            let cell = cell(at + 1, line.end);
            let is_one = words(&text[cell.clone()]).any(|word| is_odd(&text[cell.clone()][word]))
                || value(text, cell.clone(), Label::Password, Place::Apart).is_some();
            return is_one.then_some(cell).into_iter().collect();
        }
        let is_led = |line: &Range<usize>| text[line.clone()].trim_start().starts_with('|');
        let column = pipes(near(&text[line.start..at], 4096)).count() + usize::from(!is_led(line));
        if column > COLUMNS {
            return Vec::new();
        }
        let rows = self.all[nth + 2..].iter().take(MOST_LINES);
        let rows = rows.take_while(|line| text[(*line).clone()].contains('|'));
        rows.filter_map(|line| {
            let skipped = column.checked_sub(usize::from(!is_led(line)))?;
            let from = match skipped.checked_sub(1) {
                None => line.start,
                Some(nth) => line.start + pipes(&text[line.clone()]).nth(nth)? + 1,
            };
            Some(cell(from, line.end)).filter(|cell| has_word(&text[cell.clone()]))
        })
        .collect()
    }
}

/// Of a line behind a word that says many things: from the first that looks like a password to the last, when the first word does or
/// one of them is hardly anything else.
fn looks_like_one(text: &str, rest: Range<usize>, odd: &Odd) -> Option<Range<usize>> {
    let at = rest.start + of(&text[rest.clone()], is_blank);
    let Some(first) = value(text, at..rest.end, Label::Key, Place::Beside) else {
        return odd
            .from(at)
            .filter(|_| odd.last_sure.is_some_and(|last| last >= at));
    };
    if goes_on_as_a_file(&text[first.end..rest.end]) {
        return Some(first);
    }
    let end = odd.from(first.end).map_or(first.end, |more| more.end);
    Some(first.start..end)
}

/// The value alone, when a line goes on as a file of settings does: `"word", "user": "kim"}`.
fn of_a_file(text: &str, rest: Range<usize>) -> Option<Range<usize>> {
    let end = quoted(&text[rest.clone()])?;
    goes_on_as_a_file(&text[rest.start + end..rest.end]).then_some(rest.start..rest.start + end)
}

fn goes_on_as_a_file(after: &str) -> bool {
    let after = after.trim_start_matches(is_blank);
    let Some(next) = after.strip_prefix(',') else {
        return after.starts_with(['}', ']']);
    };
    let next = next.trim_start_matches(is_blank);
    let name = quoted(next).map(|end| next[end..].trim_start_matches(is_blank));
    next.is_empty() || name.is_some_and(|after| after.starts_with(':'))
}

/// Where a word stands that is behind a label.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// On the label's own line.
    Beside,
    /// Under it, or in the next cell of a table: only a word that is alone there is meant.
    Apart,
}

/// Whether a line begins a block of code, with at most one word behind the marks.
fn is_fence(line: &str) -> bool {
    let behind = line
        .strip_prefix("```")
        .map(|line| line.trim_start_matches('`').trim());
    behind.is_some_and(|behind| !behind.contains(|c: char| c == '`' || c.is_whitespace()))
}

/// Which of a text's lines end a block that began in a line above.
fn ends_of_blocks(text: &str, lines: &[Range<usize>]) -> Vec<bool> {
    let mut open = None;
    let ends = lines.iter().map(|line| {
        let line = &text[line.clone()];
        if let Some(marks) = open {
            let is_end = closes(line, marks);
            open = open.filter(|_| !is_end);
            return is_end;
        }
        let its = line.trim_start_matches([' ', '\t', '>']);
        let its = &its[marker(its)..];
        let begins = its.starts_with("```") && !its.trim_start_matches('`').contains('`');
        open = begins.then(|| marks(its).0);
        false
    });
    ends.collect()
}

/// How many marks the block has that begins in this line, and where the line goes on behind them.
fn marks(begins: &str) -> (usize, usize) {
    let behind = begins.rfind('`').map_or(begins.len(), |at| at + 1);
    let marks = behind - begins[..behind].trim_end_matches('`').len();
    (marks, behind + of(&begins[behind..], is_blank))
}

/// Whether a line ends a block of so many marks: it has them alone, or more.
fn closes(line: &str, marks: usize) -> bool {
    let its = line.trim_start_matches([' ', '>']).trim_end();
    its.len() >= marks && its.bytes().all(|byte| byte == b'`')
}

/// Whether a word is the name of a language, or none. One with a sign or a digit in it is one only where it is known: it can be a
/// password.
pub(crate) fn is_language(word: &str) -> bool {
    word.chars().all(char::is_alphabetic) || is_known_language(word)
}

/// Those with a sign or a digit in their names, and the usual ones: a block of theirs with nothing in it has no password behind its marks.
fn is_known_language(word: &str) -> bool {
    const KNOWN: [&str; 32] = [
        "c++",
        "c#",
        "f#",
        "objective-c",
        "objective-c++",
        "objective-j",
        "splunk-spl",
        "shell-session",
        "asp.net",
        "vb.net",
        "python3",
        "bash",
        "console",
        "css",
        "go",
        "html",
        "ini",
        "java",
        "javascript",
        "js",
        "json",
        "php",
        "plaintext",
        "python",
        "ruby",
        "rust",
        "sh",
        "shell",
        "sql",
        "text",
        "xml",
        "yaml",
    ];
    KNOWN.contains(&lower(word).as_str())
}

/// Where the line of a table is parted into cells. One right behind a backslash is a cell's own, but for a line of so many that reading
/// them for each label would take long.
fn pipes(line: &str) -> impl Iterator<Item = usize> {
    const MANY: usize = 256;
    let all = line.match_indices('|').enumerate();
    all.filter(|(nth, (at, _))| *nth >= MANY || !line[..*at].ends_with('\\'))
        .map(|(_, (at, _))| at)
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

    /// A tool shows `\_` as `_`, so that what was no key here would be one there.
    #[test]
    fn a_key_goes_nowhere_with_a_stroke_in_it() {
        let key = format!("ghp_{}", "a1B2".repeat(9));
        let with_strokes = key.replace('_', "\\_");
        assert!(!clean(&with_strokes).is_held);
        for text in [key, with_strokes] {
            assert!(
                has_password("The door", &format!("Take {text} for it.")),
                "{text}"
            );
        }
        assert!(!has_password("The door", "Use \\*red\\* on C:\\quay\\rail."));
    }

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
            ("DB_PASSWORD=quay7 PORT=1", format!("DB_PASSWORD={out}")),
            (
                "**Password:** `quay 7 harbour` is for trying",
                format!("**Password:** {out}"),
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
                format!("Passwords:\n- {out}\n- {out}\n\n- {out}"),
            ),
            (
                "Password:\n```\nkim\nharbour7\n```\nthen",
                format!("Password:\n```\n{out}\n```\nthen"),
            ),
            (
                "Passwords: harbour7, quay8 and quay9 are for trying",
                format!("Passwords: {out}"),
            ),
            ("PINs: 4711, 4712", format!("PINs: {out}")),
            (
                "Passwords:\n\n- harbour7\n\n- quay8\n\n\n- quay9",
                format!("Passwords:\n\n- {out}\n\n- {out}\n\n\n- quay9"),
            ),
            (
                "password: “harbour quay 7” is for trying",
                format!("password: {out}"),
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
            ("Password: harbour (the shop)", format!("Password: {out}")),
            (
                "Passwords:\n- shop: harbour7\n- quay8 (test)\n- harbour\n- quay9",
                format!("Passwords:\n- {out}\n- {out}\n- {out}\n- {out}"),
            ),
            (
                "Passwords:\n- password: harbour\n- quay8",
                format!("Passwords:\n- {out}\n- {out}"),
            ),
            ("PINs:\n1. 4711\n2. 4712", format!("PINs:\n1. {out}\n2. {out}")),
            ("Password\u{a0}: Quay77", format!("Password\u{a0}: {out}")),
            ("Password\t: Quay77", format!("Password\t: {out}")),
            ("clientSecret: quay7harbour", format!("clientSecret: {out}")),
            ("authToken=quay7harbour", format!("authToken={out}")),
            ("postgres://app:Quay#7@db.example/x", out.to_owned()),
            (
                "登録画面のpassword: Quay7。このあとに続く",
                format!("登録画面のpassword: {out}"),
            ),
            // Whatever could be one goes, also when it is none.
            ("Password: 8 characters or more", format!("Password: {out}")),
            ("Password: can't be shared", format!("Password: {out}")),
            ("Password: kim / Quay7harbour", format!("Password: {out}")),
            ("Password: correct horse battery", format!("Password: {out}")),
            ("password:\nPress the button", format!("password:\n{out}")),
            (
                "Password for the shop: harbour",
                format!("Password for the shop: {out}"),
            ),
            ("PASSWORD_PROD=harbour", format!("PASSWORD_PROD={out}")),
            // What stands between the label and it.
            ("<b>Password:</b> Quay7harbour", format!("<b>Password:</b> {out}")),
            ("<b>Password</b>: Quay7harbour", format!("<b>Password</b>: {out}")),
            (
                "**Password**: <code>Quay7</code>",
                format!("**Password**: <code>{out}"),
            ),
            ("<b>API key:</b> quay7harbour", format!("<b>API key:</b> {out}")),
            ("Password:&nbsp;Quay7harbour", format!("Password:&nbsp;{out}")),
            ("Password:<br>\nQuay7harbour", format!("Password:<br>\n{out}")),
            ("Password: <Quay7harbour>", format!("Password: {out}")),
            (
                "Password:\u{200b}\nQuay7harbour",
                format!("Password:\u{200b}\n{out}"),
            ),
            ("Password:\\\nQuay7harbour", format!("Password:\\\n{out}")),
            ("Password: Quay7\\\nharbour", format!("Password: {out}\n{out}")),
            ("password: |\n  Quay7harbour", format!("password: |\n  {out}")),
            (
                "password: >-\n  Quay7harbour\nuser: kim",
                format!("password: >-\n  {out}\nuser: kim"),
            ),
            ("token: |\n  quay7harbour", format!("token: |\n  {out}")),
            (
                "password: \"Quay7\nharbour\"\nthen press it",
                format!("password: {out}\n{out}\nthen press it"),
            ),
            ("Password: !?#%&", format!("Password: {out}")),
            ("Password → Quay7harbour", format!("Password → {out}")),
            ("Password -> harbour", format!("Password -> {out}")),
            ("Password — Quay7harbour", format!("Password — {out}")),
            ("Password - kim Quay7harbour", format!("Password - kim {out}")),
            // It is said in a sentence, or stands under a heading.
            ("The password is Quay7harbour.", format!("The password is {out}")),
            ("The password is: harbour", format!("The password is: {out}")),
            (
                "use the password Quay7harbour here",
                format!("use the password {out} here"),
            ),
            (
                "## Shop password\n\nQuay7harbour\n\nthen",
                format!("## Shop password\n\n{out}\n\nthen"),
            ),
            ("Password shop: Quay7harbour", format!("Password shop: {out}")),
            ("Reset password: Quay7harbour", format!("Reset password: {out}")),
            // More than one line of it.
            (
                "Password:\nkim\nQuay7harbour\n\nthen press",
                format!("Password:\n{out}\n{out}\n\nthen press"),
            ),
            ("Password:\n\nkim / Quay7harbour", format!("Password:\n\n{out}")),
            (
                "Password:\nUser: kim\nQuay7harbour",
                format!("Password:\nUser: kim\n{out}"),
            ),
            (
                "Passwords:\n- shop\n  Quay7harbour\n- quay",
                format!("Passwords:\n- {out}\n  {out}\n- {out}"),
            ),
            (
                "| User | Password | Shop |\n|---|---|---|\n| kim | harbour | one |\n| lee |  | two |\n| ana | quay 7 | |",
                format!(
                    "| User | Password | Shop |\n|---|---|---|\n| kim | {out} | one |\n| lee |  | two |\n| ana | {out} | |"
                ),
            ),
            (
                "User | Password\n--- | ---\nkim | harbour",
                format!("User | Password\n--- | ---\nkim | {out}"),
            ),
            (
                "| password | kim / Quay7 | x |",
                format!("| password | {out} | x |"),
            ),
            // More words for a key than the first.
            ("Token: quay1 harbour7quay", format!("Token: {out}")),
            (
                "Token: the new one is harbour7quay now",
                format!("Token: the new one is {out} now"),
            ),
            (
                "{\"token\": \"quay7\", \"room\": \"harbour9\"}",
                format!("{{\"token\": {out}, \"room\": \"harbour9\"}}"),
            ),
            // Other words for it.
            ("Contraseña: puerto", format!("Contraseña: {out}")),
            ("Mot de passe : quai", format!("Mot de passe : {out}")),
            ("Shopのパスワード：minato", format!("Shopのパスワード：{out}")),
            (
                "Password, the new one: Quay7harbour",
                format!("Password, the new one: {out}"),
            ),
            ("Password / PIN: quay7harbour", format!("Password / PIN: {out}")),
            ("password;Quay7harbour", format!("password;{out}")),
            (
                "Password: see below\nQuay7harbour",
                format!("Password: {out}\n{out}"),
            ),
            (
                "Password: see below\n\nharbour quay",
                format!("Password: {out}\n\n{out}"),
            ),
            (
                "Password:\n\nharbour quay\nthen press",
                format!("Password:\n\n{out}\nthen press"),
            ),
            ("Password: changed\nharbour", format!("Password: {out}\n{out}")),
            (
                "Password: as follows:\n\nQuay7harbour\n\nthen press",
                format!("Password: {out}\n\n{out}\n\nthen press"),
            ),
            (
                "Password: harbour\nQuay7harbour is for the admin",
                format!("Password: {out}\n{out}"),
            ),
            (
                "Password: ![](x1y2.png)\nQuay7harbour",
                format!("Password: {out}\n{out}"),
            ),
            (
                "Password: <!-- x -->\nQuay7harbour",
                format!("Password: {out}\n{out}"),
            ),
            (
                "Password [prod]:\nQuay7harbour",
                format!("Password [prod]:\n{out}"),
            ),
            ("[Password]: harbour", format!("[Password]: {out}")),
            ("~~Password~~: harbour", format!("~~Password~~: {out}")),
            ("**Password -** Quay7harbour", format!("**Password -** {out}")),
            ("Password ⇒ harbour", format!("Password ⇒ {out}")),
            ("Password? Quay7harbour", format!("Password? {out}")),
            ("Password:\n\n\n\nharbour", format!("Password:\n\n\n\n{out}")),
            ("pw: harbour", format!("pw: {out}")),
            ("Credentials: kim/quay7harbour", format!("Credentials: {out}")),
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
            "Key: north",
            "The key: a second door",
            "Secret: nobody knows",
            "Monkey: 4711 bananas",
            "Key: https://docs.example/keys",
            "Password:",
            "Mail kim@ferry.example, https://ferry.example/@kim:1",
            "BEGIN with the PRIVATE KEY",
            "Keys: 'Esc' closes the page, 'Enter' sends the form, and 'Tab' goes on to the next field",
            "Key: 'the north door' is the one",
            "Password:\n```",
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
            "The key to success: 3 things to do",
            "see https://shop.example?next=a:b@c",
            "Password: ???",
            "Reset password: no mail comes",
            "Forgot password: the link is broken",
            "Password rules: one digit at least",
            "The password is wrong",
            "The page says that the password is too short",
            "Password reset for the shop",
            "Password",
            "## Password\nIt has to be long",
            "Jira key: ABC-12",
            "Project key: SHOP-1",
            "Season pass: 2027/28",
            "Password reset, as asked for: done",
            "Tests pass: 12/14",
            "| Password | Note |\n| must be long | here |",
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

    /// Marks that begin and end a block, a cell's own sign: what they mean to Markdown they mean here.
    #[test]
    fn one_in_a_block_or_a_cell_goes_whatever_the_marks_are() {
        for text in [
            // A language with a sign, known or not.
            "Password:\n```c++\nhunter2\n```",
            "Token:\n``` c++ \nhunter2harbour\n```",
            "Password:\n```ssh-config\ncorrect horse battery staple\n```",
            "Token:\n```ssh-config\nhunter2harbour\n```",
            "Token:\n````\n- hunter2harbour\n````",
            // Behind the marks, with something in the block and with nothing.
            "Password:\n```hunter2\nthat is it\n```",
            "Password:\n```correct-horse\nthat is it\n```",
            "Password:\n```correct-horse\n```",
            "Password:\n```correct-horse",
            "Password:\n```hunter2\n```",
            "Password: ```correct-horse\n```",
            "Token:\n```hunter2-of-9\n```",
            // A block ends at marks alone, and at as many as it began with.
            "Password:\n```c++\n```horse",
            "Password:\n````\n```\nx\n```\nhunter2\n````",
            // One with nothing in it answers nothing.
            "Password:\n```\n```\nhorse",
            "Password: ```c++\n\n```\n\nhorse",
            "Password: ```sh\n```\nhorse",
            "Password:\n```sh\n```\ncorrect horse battery staple",
            // With nothing in it and a word behind its marks, either can be the answer.
            "Password:\n```ssh-config\n```\nhunter2",
            "Token:\n- Password: ```zig\n```\nhunter2 is the one",
            // What was read for a label that is less sure is read again for one that is, and a block that a list ran into too.
            "Token: ````\nPassword:\n1. horse",
            "Password:\n- one\nPassword: ```\ncorrect horse battery staple\n```",
            "Token: ```\nToken:\n- shop: hunter2harbour\n```",
            // A block above that nobody ended.
            "```\nmake x\n\nPassword:\n````\n```\nhunter2\n```\n````",
            "```\nmake x\n\nPassword:\n````\n```hunter2\n````",
            // Behind a label that is less sure, a sign says enough.
            "Password: for the shop\n```correct-horse\n```",
            "Password\n```correct-horse\n```",
            "| Who | Password |\n| --- | --- |\n| Mira\\|Tomas | hunter2 |",
            "| Who | Password |\n| --- | --- |\n| Mira | ab\\|hunter2 |",
            "| Who | Password |\n| --- | --- |\n| `a\\\\|b` | hunter2 |",
            "| Who | Password |\n| --- | --- |\n| Mira | `a\\\\|hunter2` |",
        ] {
            let left = clean(text).text;
            let is_gone = !left.contains("hunter2") && !left.contains("horse");
            assert!(is_gone, "{text:?} left {left:?}");
        }
    }

    /// What still comes with its text. Whoever closes one of these takes it out of here.
    #[test]
    fn a_known_gap_is_a_list_that_goes_on_behind_another_line_and_a_block_of_tildes() {
        for (text, left) in [
            ("Password:\n- horse\nthat is it\n- hunter2", "hunter2"),
            ("Token:\n- Password:\n- horse\nthat is it\n- hunter2", "hunter2"),
            ("Password:\n~~~js\ncorrect horse battery staple\n~~~", "staple"),
        ] {
            assert!(clean(text).text.contains(left), "{text:?} goes now");
        }
    }

    #[test]
    fn what_is_around_a_block_stays() {
        let out = LEFT_OUT;
        for (text, left) in [
            (
                "Password:\n```objective-c\nhunter2\n```\nand so on",
                format!("Password:\n```objective-c\n{out}\n```\nand so on"),
            ),
            (
                "Password:\n```correct-horse\n```\nand so on",
                format!("Password:\n```{out}\n```\nand so on"),
            ),
            ("PIN:\n```\n4711. \n```", format!("PIN:\n```\n{out} \n```")),
            // The label is in the block, and its marks end it.
            (
                "```\nDB_USER=\nDB_PASSWORD=\n```\n\n```\nmake migrate\n```\n\nThen open the page.",
                "```\nDB_USER=\nDB_PASSWORD=\n```\n\n```\nmake migrate\n```\n\nThen open the page."
                    .to_owned(),
            ),
            (
                "```\nDB_PASSWORD=\n```\n\n```bash\nmake migrate\n```",
                "```\nDB_PASSWORD=\n```\n\n```bash\nmake migrate\n```".to_owned(),
            ),
            (
                "Token:\n```python3\nlog in first\n```",
                "Token:\n```python3\nlog in first\n```".to_owned(),
            ),
            (
                "Token:\n```shell-session\nlog in first\n```\nand so on",
                "Token:\n```shell-session\nlog in first\n```\nand so on".to_owned(),
            ),
        ] {
            assert_eq!(clean(text).text, left);
        }
    }

    /// Any text is read, whatever is in it: one that is not would end the server.
    #[test]
    fn no_text_stops_it() {
        const PARTS: [&str; 54] = [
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
            "<b>",
            "</",
            "&nbsp;",
            "\u{200b}",
            "|---|",
            "\n|",
            "->",
            " is ",
            "\\",
            "- quay7\n",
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

    #[test]
    fn what_stands_under_a_title_that_says_password_goes() {
        let out = LEFT_OUT;
        for (title, text, left) in [
            ("Shop password", "Quay7harbour", out.to_owned()),
            (
                "Password:",
                "harbour\n\nthen press",
                format!("{out}\n\nthen press"),
            ),
            (
                "Shop password",
                "It has to be long\n\nharbour7",
                "It has to be long\n\nharbour7".to_owned(),
            ),
            ("The shop", "Quay7harbour", "Quay7harbour".to_owned()),
            ("Reset the password", "", String::new()),
            ("Shop password", "kim / Quay7harbour", out.to_owned()),
            (
                "Shop password",
                "user: kim\nQuay7harbour",
                format!("user: kim\n{out}"),
            ),
            ("Passwords", "shop: Quay7harbour", format!("shop: {out}")),
            ("Shop password", "password: harbour", format!("password: {out}")),
        ] {
            assert_eq!(clean_under(title, text).text, left);
        }
    }

    /// Where a text says "password:", what stands there goes, however it is dressed: the page says that it stays behind.
    #[test]
    fn what_a_text_says_is_the_password_is_never_left_in_it() {
        const LABELS: [&str; 8] = [
            "password",
            "Passwort",
            "PASSWORD_PROD",
            "Password 2",
            "Password for the shop",
            "Shop password",
            "Contraseña",
            "pw",
        ];
        const AROUND: [&str; 9] = ["", "**", "*", "`", "\"", "<b>", "- ", "> ", "## "];
        const SIGNS: [&str; 8] = [" [prod]:", ":", " :", "=", " = ", " (test):", "：", " is:"];
        const BETWEEN: [&str; 30] = [
            "",
            " ",
            "\n",
            "\n\n",
            "\n  ",
            " \\\n",
            " |\n  ",
            " >-\n  ",
            "<br>",
            "<br>\n",
            "</b> ",
            "</b>\n",
            "** ",
            "**\n",
            "\n- ",
            "\n\n1. ",
            "\n```\n",
            " ```sh\n",
            "\n> ",
            "&nbsp;",
            "\u{200b}\n",
            " kim / ",
            "\nkim\n",
            " see the shop: ",
            " see below\n",
            " as follows:\n\n",
            " (new)\n",
            " changed on Friday\n",
            " <!-- x -->\n",
            " ![](x)\n",
        ];
        const WORDS: [&str; 6] = [
            "Quay7harbour",
            "Quay7harbour!",
            "Qu:ay7=harbour",
            "<Quay7harbour>",
            "`Quay7harbour`",
            "\"Quay7harbour\"",
        ];
        for label in LABELS {
            for around in AROUND {
                for (sign, between) in SIGNS
                    .iter()
                    .flat_map(|sign| BETWEEN.map(|between| (sign, between)))
                {
                    for word in WORDS {
                        let close = around.trim_end_matches(['-', '>', '#', ' ']);
                        let close = if around == "<b>" { "" } else { close };
                        for text in [
                            format!("{around}{label}{close}{sign}{between}{word}\nthen press"),
                            format!("{around}{label}{sign}{close}{between}{word}"),
                        ] {
                            let cleaned = clean(&text);
                            assert!(
                                cleaned.is_held && !cleaned.text.contains("harbour"),
                                "{text:?} {:?}",
                                cleaned.text
                            );
                        }
                    }
                }
            }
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
            "password is ",
            "password <b> ",
            "<b",
            "&nbsp;",
            "password|",
            "key harbour7 ",
            "password - ",
            "password:\n",
            "password:\nharbour7\n",
            "|password\n|-\n",
            "de passe ",
            "key: harbour7quay ",
            "password:\n```\nx\n",
            "\u{200b}",
        ];
        let from = std::time::Instant::now();
        for part in parts {
            let _ = clean(&part.repeat(200_000 / part.len()));
        }
        // Not a bound on the speed of a machine: each of them took minutes when it was read again and again.
        assert!(from.elapsed().as_secs() < 60, "{:?}", from.elapsed());
    }
}
