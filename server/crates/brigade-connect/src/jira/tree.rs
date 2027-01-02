//! A text of ours as Jira has one: a tree of nodes with marks.
//!
//! It is the way back of [`super::text`]: what came whole from there goes there as it was. Of Markdown it reads what the board's app shows, and
//! what it does not know stays the words that were written. A mention, a card and a picture are none of its nodes: no text of ours tells
//! somebody of itself there, or shows what stands behind a link.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::withheld::is_language;

/// Lists and quotes within each other, further in than anybody reads.
const DEEPEST: usize = 8;

#[must_use]
pub fn tree(text: &str) -> Value {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut content = Vec::new();
    Blocks::default().read(&lines, (0, Within::Page), &mut content);
    json!({"type": "doc", "version": 1, "content": content})
}

/// What a block stands in. Jira takes no heading, no quote, no line and no table within a list or a quote, and refuses the whole text for one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Within {
    Page,
    Quote,
    List,
}

#[derive(Default)]
struct Blocks {
    /// How many lists of ticks and ticks there are: Jira wants an id of each.
    ids: usize,
}

/// A line that begins an entry of a list.
#[derive(Clone, Copy)]
struct Mark<'a> {
    indent: usize,
    /// Such as `-` or `10.`.
    mark: &'a str,
    words: &'a str,
}

impl Mark<'_> {
    fn number(&self) -> Option<u64> {
        self.mark.trim_end_matches(['.', ')']).parse().ok()
    }
}

struct Entry<'a> {
    /// Whether it is ticked, for one that has a box.
    tick: Option<bool>,
    /// All of its first line behind the mark, and behind the box.
    line: &'a str,
    words: &'a str,
    inner: Vec<&'a str>,
}

/// Without the spaces that a block can begin with; none where there are more.
fn near(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(' ');
    (line.len() - rest.len() <= 3).then_some(rest)
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let line = near(line)?;
    let words = line.trim_start_matches('#');
    let level = line.len() - words.len();
    if !(1..=6).contains(&level) || !words.starts_with([' ', '\t']) {
        return None;
    }
    let words = words.trim();
    // Signs at its end close it.
    let closed = words.trim_end_matches('#');
    let is_closed = closed.is_empty() || closed.ends_with([' ', '\t']);
    Some((level, if is_closed { closed.trim_end() } else { words }))
}

/// What a block of code begins with, and the word behind it.
fn fence(line: &str) -> Option<(&str, &str)> {
    let line = near(line)?;
    let sign = line.chars().next().filter(|sign| matches!(sign, '`' | '~'))?;
    let behind = line.trim_start_matches(sign);
    let fence = &line[..line.len() - behind.len()];
    // Ticks that end on the same line are code within a text.
    let is_one = fence.len() >= 3 && (sign == '~' || !behind.contains('`'));
    is_one.then(|| (fence, behind.trim()))
}

fn ends(line: &str, fence: &str) -> bool {
    let line = line.trim();
    line.starts_with(fence) && line.trim_start_matches(&fence[..1]).is_empty()
}

fn is_rule(line: &str) -> bool {
    let line = near(line).unwrap_or_default();
    let Some(sign) = line.chars().next().filter(|sign| matches!(sign, '-' | '*' | '_')) else {
        return false;
    };
    line.matches(sign).count() >= 3 && line.chars().all(|one| one == sign || matches!(one, ' ' | '\t'))
}

fn quoted(line: &str) -> Option<&str> {
    let line = near(line)?.strip_prefix('>')?;
    Some(line.strip_prefix(' ').unwrap_or(line))
}

fn mark(line: &str) -> Option<Mark<'_>> {
    let rest = line.trim_start_matches(' ');
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let width = match digits {
        0 if rest.starts_with(['-', '*', '+']) => 1,
        1..=9 if rest[digits..].starts_with(['.', ')']) => digits + 1,
        _ => return None,
    };
    let (mark, behind) = rest.split_at(width);
    (behind.is_empty() || behind.starts_with(' ')).then(|| Mark {
        indent: line.len() - rest.len(),
        mark,
        words: behind.trim_start_matches(' '),
    })
}

/// Whether the box at the beginning of an entry is ticked, and the words behind it.
fn tick(words: &str) -> Option<(bool, &str)> {
    let rest = words.strip_prefix('[')?;
    let is_ticked = !rest.starts_with(' ');
    let behind = rest.strip_prefix([' ', 'x', 'X'])?.strip_prefix(']')?;
    behind
        .starts_with([' ', '\t'])
        .then(|| (is_ticked, behind.trim_start()))
}

/// Whether a line stands between the head of a table and its rows.
fn is_divider(line: &str) -> bool {
    let line = line.trim();
    let cells: Vec<&str> = line.strip_prefix('|').unwrap_or(line).split('|').collect();
    let is_one = |cell: &str| {
        let cell = cell.trim_matches(' ');
        let cell = cell.strip_prefix(':').unwrap_or(cell);
        let cell = cell.strip_suffix(':').unwrap_or(cell);
        !cell.is_empty() && cell.bytes().all(|byte| byte == b'-')
    };
    match &cells[..] {
        [all @ .., last] => {
            !all.is_empty() && all.iter().all(|cell| is_one(cell)) && (last.is_empty() || is_one(last))
        }
        [] => false,
    }
}

fn begins_something(line: &str) -> bool {
    mark(line).is_some()
        || heading(line).is_some()
        || fence(line).is_some()
        || quoted(line).is_some()
        || is_rule(line)
}

/// How far in a line stands.
fn further(line: &str) -> usize {
    line.chars().take_while(|sign| sign.is_whitespace()).count()
}

/// A line without the first `by` spaces that it stands further in.
fn less(line: &str, by: usize) -> &str {
    let by = by.min(further(line));
    line.char_indices().nth(by).map_or("", |(at, _)| &line[at..])
}

/// The cells of a row. A line between two that has a backslash before it is a sign of the cell.
fn cells(row: &str) -> Vec<String> {
    let row = row.trim();
    let mut all = vec![String::new()];
    let mut signs = row.strip_prefix('|').unwrap_or(row).chars().peekable();
    while let Some(sign) = signs.next() {
        let cell = all.last_mut().expect("there is always one");
        match sign {
            '\\' if signs.peek() == Some(&'|') => cell.extend(signs.next()),
            '\\' => cell.extend([Some(sign), signs.next()].into_iter().flatten()),
            '|' if signs.peek().is_some() => all.push(String::new()),
            '|' => {}
            _ => cell.push(sign),
        }
    }
    all
}

fn node(is: &str, content: Vec<Value>) -> Value {
    json!({"type": is, "content": content})
}

/// Each line on one of its own.
fn paragraph(lines: &[&str]) -> Value {
    let mut content = Vec::new();
    for (nth, line) in lines.iter().enumerate() {
        if nth > 0 {
            content.push(json!({"type": "hardBreak"}));
        }
        words(line.trim(), Marks::default(), &mut content);
    }
    node("paragraph", content)
}

fn code(text: &str, language: &str) -> Value {
    let mut code = node("codeBlock", Vec::new());
    if !text.is_empty() {
        code["content"] = json!([{"type": "text", "text": text}]);
    }
    // Only such a one comes back as what it is.
    if !language.is_empty() && is_language(language) {
        code["attrs"] = json!({"language": language});
    }
    code
}

fn table(head: &str, rows: &[&str]) -> Value {
    let row = |is: &str, row: &str| {
        let cells = cells(row);
        let cells = cells.iter().map(|cell| node(is, vec![paragraph(&[cell])]));
        node("tableRow", cells.collect())
    };
    let mut all = vec![row("tableHeader", head)];
    all.extend(rows.iter().map(|one| row("tableCell", one)));
    node("table", all)
}

impl Blocks {
    fn id(&mut self) -> String {
        self.ids += 1;
        self.ids.to_string()
    }

    fn read(&mut self, lines: &[&str], (depth, within): (usize, Within), out: &mut Vec<Value>) {
        let mut text: Vec<&str> = Vec::new();
        let mut at = 0;
        while let Some(line) = lines.get(at).copied() {
            let begun = at;
            at += 1;
            let block = if line.trim().is_empty() {
                None
            } else if let Some((fence, language)) = fence(line) {
                let end = lines[at..].iter().position(|line| ends(line, fence));
                let end = end.map_or(lines.len(), |end| at + end);
                let text = lines[at..end].join("\n");
                at = (end + 1).min(lines.len());
                Some(code(&text, language))
            } else if let Some((level, title)) = heading(line) {
                let mut content = Vec::new();
                words(title, Marks::default(), &mut content);
                let mut heading = node("heading", content);
                heading["attrs"] = json!({"level": level});
                Some(heading)
            } else if is_rule(line) {
                Some(json!({"type": "rule"}))
            } else if let Some(first) = quoted(line).filter(|_| depth < DEEPEST) {
                let more = lines[at..].iter().map_while(|line| quoted(line));
                let inner: Vec<&str> = [first].into_iter().chain(more).collect();
                at = begun + inner.len();
                let mut content = Vec::new();
                self.read(&inner, (depth + 1, Within::Quote), &mut content);
                Some(node("blockquote", content)).filter(|quote| quote["content"] != json!([]))
            } else if let Some(mark) = mark(line).filter(|_| depth < DEEPEST) {
                let (entries, end) = entries(lines, begun, mark);
                at = end;
                Some(self.list(&entries, mark.number(), depth))
            } else if line.contains('|') && lines.get(at).is_some_and(|next| is_divider(next)) {
                let rows = lines[at + 1..].iter().take_while(|line| line.contains('|'));
                let begins = at + 1;
                at = begins + rows.count();
                Some(table(line, &lines[begins..at]))
            } else {
                text.push(line);
                continue;
            };
            if !text.is_empty() {
                out.push(paragraph(&std::mem::take(&mut text)));
            }
            let Some(block) = block else { continue };
            let fits = |block: &Value| {
                matches!(
                    block["type"].as_str(),
                    Some("codeBlock" | "bulletList" | "orderedList" | "taskList")
                )
            };
            out.push(match within == Within::Page || fits(&block) {
                true => block,
                false => paragraph(&lines[begun..at]),
            });
        }
        if !text.is_empty() {
            out.push(paragraph(&text));
        }
    }

    fn list(&mut self, all: &[Entry<'_>], first: Option<u64>, depth: usize) -> Value {
        let ticks = if first.is_none() {
            self.ticks(all, depth)
        } else {
            None
        };
        if let Some(ticks) = ticks {
            return ticks;
        }
        let entries = all.iter().map(|entry| {
            let mut content = Vec::new();
            self.read(&entry.inner, (depth + 1, Within::List), &mut content);
            // Before a block of code there need be no words, and before a list there have to be some.
            if !entry.line.is_empty() || content.first().is_none_or(|first| first["type"] != "codeBlock") {
                content.insert(0, paragraph(&[entry.line]));
            }
            node("listItem", content)
        });
        let entries = entries.collect();
        let Some(first) = first else {
            return node("bulletList", entries);
        };
        let mut list = node("orderedList", entries);
        list["attrs"] = json!({"order": first});
        list
    }

    /// A list of ticks, where each entry has a box and nothing within it but others of them.
    fn ticks(&mut self, all: &[Entry<'_>], depth: usize) -> Option<Value> {
        let mut content = Vec::new();
        for entry in all {
            let state = if entry.tick? { "DONE" } else { "TODO" };
            let mut says = Vec::new();
            words(entry.words, Marks::default(), &mut says);
            let mut item = node("taskItem", says);
            item["attrs"] = json!({"localId": self.id(), "state": state});
            content.push(item);
            let Some(begins) = entry.inner.iter().position(|line| !line.trim().is_empty()) else {
                continue;
            };
            let first =
                mark(entry.inner[begins]).filter(|first| first.number().is_none() && depth + 1 < DEEPEST)?;
            let (within, end) = entries(&entry.inner, begins, first);
            if entry.inner[end..].iter().any(|line| !line.trim().is_empty()) {
                return None;
            }
            content.push(self.ticks(&within, depth + 1)?);
        }
        let mut list = node("taskList", content);
        list["attrs"] = json!({"localId": self.id()});
        Some(list)
    }
}

/// The entries of the list that begins on the line `at`, and the line behind it.
fn entries<'a>(lines: &[&'a str], mut at: usize, first: Mark<'a>) -> (Vec<Entry<'a>>, usize) {
    let edge = first.indent;
    let goes_on = |line: &'a str| {
        let mark = mark(line)?;
        (mark.indent == edge && mark.number().is_some() == first.number().is_some()).then_some(mark)
    };
    let mut all = Vec::new();
    while let Some(mark) = lines.get(at).and_then(|line| goes_on(line)) {
        at += 1;
        let by = edge + mark.mark.len() + 1;
        let mut inner = Vec::new();
        let mut open: Option<&str> = None;
        while let Some(line) = lines.get(at).copied() {
            let is_empty = line.trim().is_empty();
            if let Some(fence) = open {
                if !is_empty && further(line) <= edge {
                    break;
                }
                if ends(line, fence) {
                    open = None;
                }
            } else if is_empty {
                // What stands further in is the entry's, and a blank line before it.
                let next = lines.get(at + 1).filter(|next| !next.trim().is_empty());
                if next.is_none_or(|next| further(next) <= edge) {
                    break;
                }
            } else if further(line) <= edge {
                // A line that goes on with the entry's own words, as long as nothing else begins there.
                if !inner.is_empty() || edge > 0 || begins_something(line) {
                    break;
                }
            } else {
                open = fence(line.trim_start()).map(|(fence, _)| fence);
            }
            inner.push(less(line, by));
            at += 1;
        }
        let box_ = tick(mark.words);
        all.push(Entry {
            tick: box_.map(|(is_ticked, _)| is_ticked),
            line: mark.words.trim(),
            words: box_.map_or(mark.words, |(_, words)| words).trim(),
            inner,
        });
        // One blank line between two entries.
        let is_blank = lines.get(at).is_some_and(|line| line.trim().is_empty());
        if is_blank && lines.get(at + 1).is_some_and(|line| goes_on(line).is_some()) {
            at += 1;
        }
    }
    (all, at)
}

/// The marks of some words, and by which signs they have them: none of those opens anything within.
#[derive(Clone, Copy, Default)]
struct Marks<'a> {
    link: Option<&'a str>,
    is_strong: bool,
    is_struck: bool,
    is_em: bool,
    stars: bool,
    lines: bool,
}

impl Marks<'_> {
    fn text(&self, text: &str) -> Value {
        let names = [
            (self.is_strong, "strong"),
            (self.is_em, "em"),
            (self.is_struck, "strike"),
        ];
        let all = names
            .iter()
            .filter(|(is, _)| *is)
            .map(|(_, name)| json!({"type": name}));
        self.with(text, all.collect())
    }

    /// Jira takes code in a link, and no code with another mark.
    fn code(&self, text: &str) -> Value {
        self.with(text, vec![json!({"type": "code"})])
    }

    fn with(&self, text: &str, mut marks: Vec<Value>) -> Value {
        let link = self.link.map(|to| json!({"type": "link", "attrs": {"href": to}}));
        marks.extend(link);
        let mut node = json!({"type": "text", "text": text});
        if !marks.is_empty() {
            node["marks"] = Value::Array(marks);
        }
        node
    }
}

/// Where each sign comes next, looked for once however often it is asked: a text made to be slow takes no longer than any other.
struct Ahead<'a> {
    text: &'a str,
    found: BTreeMap<&'static str, Option<usize>>,
    ticks: BTreeMap<usize, Option<usize>>,
}

impl<'a> Ahead<'a> {
    fn next(
        &mut self,
        sign: &'static str,
        from: usize,
        is_it: impl Fn(&'a str, usize) -> bool,
    ) -> Option<usize> {
        if let Some(had) = self.found.get(sign).filter(|had| had.is_none_or(|at| at >= from)) {
            return *had;
        }
        let rest = self.text.get(from..).unwrap_or_default();
        let all = rest.match_indices(&sign[..1]).map(|(at, _)| from + at);
        let mut all = all.filter(|at| self.text[*at..].starts_with(sign) && !is_escaped(self.text, *at));
        let at = all.find(|at| is_it(self.text, *at));
        self.found.insert(sign, at);
        at
    }

    /// A sign wherever it stands for more than itself.
    fn sign(&mut self, sign: &'static str, from: usize) -> Option<usize> {
        self.next(sign, from, |_, _| true)
    }

    /// The end of what such a mark began.
    fn closes(&mut self, sign: &'static str, from: usize) -> Option<usize> {
        self.next(sign, from, |text, at| {
            let is_behind_words = !text[..at].ends_with(char::is_whitespace);
            // Two stars are another mark, and close no single one.
            let stars = || text[at..].bytes().take_while(|byte| *byte == b'*').count();
            is_behind_words
                && match sign {
                    "_" => !text[at + 1..].starts_with(char::is_alphanumeric),
                    "*" => !text[..at].ends_with('*') && stars() != 2,
                    _ => true,
                }
        })
    }

    /// So many ticks in a row, no more and no less.
    fn ticks(&mut self, many: usize, from: usize) -> Option<usize> {
        if let Some(had) = self
            .ticks
            .get(&many)
            .filter(|had| had.is_none_or(|at| at >= from))
        {
            return *had;
        }
        let mut at = from;
        let mut found = None;
        while let Some(begins) = self.text[at..].find('`').map(|begins| at + begins) {
            let run = ticks_at(self.text, begins);
            if run == many {
                found = Some(begins);
                break;
            }
            at = begins + run;
        }
        self.ticks.insert(many, found);
        found
    }
}

fn ticks_at(text: &str, at: usize) -> usize {
    text[at..].bytes().take_while(|byte| *byte == b'`').count()
}

/// Whether a backslash stands before a sign, and stands for no backslash itself.
fn is_escaped(text: &str, at: usize) -> bool {
    text[..at].bytes().rev().take_while(|byte| *byte == b'\\').count() % 2 == 1
}

pub(super) fn is_web(text: &str) -> bool {
    let begins = |scheme: &str| {
        text.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    begins("http://") || begins("https://")
}

/// The address that a text begins with, as far as it goes.
fn address(text: &str) -> Option<&str> {
    const LONGEST: usize = 2048;
    let is_of = |sign: char| !sign.is_whitespace() && !"<>\"".contains(sign);
    let end = text.char_indices().take(LONGEST).find(|(_, sign)| !is_of(*sign));
    let end = end
        .or_else(|| text.char_indices().nth(LONGEST))
        .map_or(text.len(), |(at, _)| at);
    let to = text[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_', '~']);
    // A bracket that the text around it opened is no part of the address.
    let to = to.strip_suffix(')').filter(|to| !to.contains('(')).unwrap_or(to);
    (is_web(to) && to.len() > 8).then_some(to)
}

const AROUND: [&str; 4] = ["**", "~~", "*", "_"];

/// The words of one line with their marks.
fn words<'a>(text: &'a str, marks: Marks<'a>, out: &mut Vec<Value>) {
    let mut ahead = Ahead {
        text,
        found: BTreeMap::new(),
        ticks: BTreeMap::new(),
    };
    let mut plain = String::new();
    let put = |plain: &mut String, out: &mut Vec<Value>| {
        if !plain.is_empty() {
            out.push(marks.text(&std::mem::take(plain)));
        }
    };
    let (mut at, mut before) = (0, ' ');
    'scan: while let Some(sign) = text[at..].chars().next() {
        let rest = &text[at..];
        let was = std::mem::replace(&mut before, sign);
        let stands = rest[sign.len_utf8()..]
            .chars()
            .next()
            .filter(|next| r"\`*_~[]#|>+-".contains(*next));
        if let Some(next) = stands.filter(|_| sign == '\\') {
            plain.push(next);
            (at, before) = (at + 2, next);
            continue;
        }
        if sign == '`' {
            let many = ticks_at(text, at);
            let end = ahead.ticks(many, at + many);
            let code = end.map(|end| (end, text[at + many..end].trim()));
            if let Some((end, code)) = code.filter(|(_, code)| !code.is_empty()) {
                put(&mut plain, out);
                out.push(marks.code(code));
                at = end + many;
            } else {
                plain.push_str(&rest[..many]);
                at += many;
            }
            continue;
        }
        if sign == '[' && marks.link.is_none() {
            let (close, other) = (ahead.sign("](", at + 1), ahead.sign("[", at + 1));
            let close = close.filter(|close| other.is_none_or(|other| other > *close));
            let end = close.and_then(|close| Some((close, ahead.sign(")", close)?)));
            let link = end.map(|(close, end)| (&text[at + 1..close], text[close + 2..end].trim(), end));
            let is_one = |to: &str| {
                is_web(to) && !to.contains(|sign: char| sign.is_whitespace() || "<>\"".contains(sign))
            };
            if let Some((says, to, end)) = link.filter(|(_, to, _)| is_one(to)) {
                put(&mut plain, out);
                let marks = Marks {
                    link: Some(to),
                    ..marks
                };
                match says.trim() {
                    "" => out.push(marks.text(to)),
                    _ => words(says, marks, out),
                }
                (at, before) = (end + 1, ')');
                continue;
            }
        }
        let can_be = sign == 'h' && marks.link.is_none() && !was.is_alphanumeric();
        if let Some(to) = can_be.then(|| address(rest)).flatten() {
            put(&mut plain, out);
            out.push(
                Marks {
                    link: Some(to),
                    ..marks
                }
                .text(to),
            );
            at += to.len();
            before = to.chars().next_back().unwrap_or(' ');
            continue;
        }
        for mark in AROUND {
            let is_within = match &mark[..1] {
                "*" => marks.stars,
                "_" => marks.lines,
                _ => marks.is_struck,
            };
            if is_within || !rest.starts_with(mark) {
                continue;
            }
            let from = at + mark.len();
            // `snake_case` and `2 * 3 * 4` are no emphasis.
            let opens = text[from..].starts_with(|next: char| !next.is_whitespace())
                && !(mark == "_" && was.is_alphanumeric());
            let next = text[from..].chars().next().map_or(0, char::len_utf8);
            let Some(end) = opens.then(|| ahead.closes(mark, from + next)).flatten() else {
                break;
            };
            put(&mut plain, out);
            let within = match mark {
                "**" => Marks {
                    is_strong: true,
                    stars: true,
                    ..marks
                },
                "~~" => Marks {
                    is_struck: true,
                    ..marks
                },
                "*" => Marks {
                    is_em: true,
                    stars: true,
                    ..marks
                },
                _ => Marks {
                    is_em: true,
                    lines: true,
                    ..marks
                },
            };
            words(&text[from..end], within, out);
            at = end + mark.len();
            before = mark.chars().next().unwrap_or(' ');
            continue 'scan;
        }
        plain.push(sign);
        at += sign.len_utf8();
    }
    put(&mut plain, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jira::text::{Text, markdown};

    fn back(text: &str) -> Text {
        markdown(&tree(text).to_string())
    }

    fn content(text: &str) -> Value {
        tree(text)["content"].clone()
    }

    /// Whatever of Jira's came whole is there as it was once somebody here has changed a word of it.
    #[test]
    fn what_came_whole_goes_back_as_it_was() {
        for text in [
            "",
            "## Mooring\n\nThe line **must hold _and_** ~~not~~\n`` run `x` `` twice.\n\n---\n\n> One.\n>\n> Two.\n\n\
             ````rust\nlet a = \"```\";\n\n*b\n````",
            "The line **must hold _and_** see [the pier](https://pier.example/a_b) 🙂\n\n\
             | **Berth** |\n| --- |\n| 4 |\n\n1. first\n\n```java\nint a = 1; // *b*\n```",
            "9. Nine\n   - a\n\n     b\n10.\n    ```\n    x\n\n\n      y\n    ```\n11.\n\n- [x] Paint\n  - [ ] Dry",
            "-\n  - a",
            "| Berth | a\\|b |\n| --- | --- |\n| 4 |",
            "| a\\\\\\|b | `c` |\n| --- | --- |\n|  | 5 |",
            "snake_case_name",
            "C:\\docks\\four",
            "[BUG] it leaks",
            "a - b",
            "-5 at night",
            "#4 is ours",
            "~5",
            "2 \\* 3 \\`a\\` \\_b_",
            "\\# no heading",
            "\\- no list",
            "\\--- | ---",
            "\\> no quote",
            "\\+ tax",
            "\\[x] no tick",
            "\\~\\~\\~ no code",
            "!\\[no file](file:0123456789abcdef)",
            "a \\\\\\* b",
            "a \\[link](https://pier.example) not",
            "~~\\~5 left~~",
            "a\n\\- b\n\\# c",
            "https://pier.example/a_b",
            "[the \\[new\\] pier](https://pier.example/a%20%28b%29)",
            "[https://pier.example.](https://pier.example.)",
            "**a***b* and *a \\* b*",
            "**_x_y z_** *c*~~d~~",
        ] {
            let is = back(text);
            assert_eq!((is.text.as_str(), is.is_whole), (text, true));
        }
    }

    /// An address that stands by itself is a link there, as it is here.
    #[test]
    fn an_address_is_a_link_to_all_of_it() {
        let to = "https://pier.example/_a_*b*?c=[d](e)";
        let all = &content(&format!("see {to}, now"))[0]["content"];
        assert_eq!(
            (&all[1]["text"], &all[1]["marks"][0]["attrs"]["href"]),
            (&json!(to), &json!(to))
        );
        assert_eq!(all[2]["text"], ", now");
    }

    /// Jira refuses a whole text for one node that stands where it takes none (tried at a real one), and holds back all that is not whole.
    #[test]
    fn what_has_no_place_there_goes_as_it_was_written() {
        let says = |text: &str| json!({"type": "text", "text": text});
        let line = |text: &str| node("paragraph", vec![says(text)]);
        let item = |content: Vec<Value>| node("bulletList", vec![node("listItem", content)]);
        assert_eq!(
            content("- a\n  ## b"),
            json!([item(vec![line("a"), line("## b")])])
        );
        assert_eq!(content("- a\n  > b"), json!([item(vec![line("a"), line("> b")])]));
        assert_eq!(content("- a\n  ---"), json!([item(vec![line("a"), line("---")])]));
        assert_eq!(content("> # a"), json!([node("blockquote", vec![line("# a")])]));
        assert_eq!(content("> > a"), json!([node("blockquote", vec![line("> a")])]));
        // A box in a list that is none of boxes alone, and in one with numbers.
        assert_eq!(
            content("- [x] a\n- b")[0]["content"][0],
            node("listItem", vec![line("[x] a")])
        );
        assert_eq!(
            content("1. [ ] a")[0]["content"][0],
            node("listItem", vec![line("[ ] a")])
        );
        // Code has no other mark than a link.
        let code = |marks: Value| json!({"type": "text", "text": "x", "marks": marks});
        assert_eq!(
            content("**`x`**")[0]["content"],
            json!([code(json!([{"type": "code"}]))])
        );
        let to = json!({"type": "link", "attrs": {"href": "https://quay.example"}});
        assert_eq!(
            content("[`x`](https://quay.example)")[0]["content"],
            json!([code(json!([{"type": "code"}, to]))])
        );
        // No word for a language that would hold the whole text back later.
        assert!(content("```rust,no_run\nx\n```")[0].get("attrs").is_none());
        assert_eq!(content("```\n```"), json!([{"type": "codeBlock", "content": []}]));
    }

    #[test]
    fn nobody_is_called_and_no_address_but_one_of_the_web_is_a_link() {
        let all = tree(
            "@sam [~sam] [~accountid:5b10] [x](mailto:sam@quay.example) [x](file:///etc) [x](javascript:x) !a.png! {code} [^a.txt]",
        );
        let of = &all["content"][0]["content"];
        assert_eq!(of.as_array().map(Vec::len), Some(1), "{of}");
        assert_eq!(
            content("a <https://quay.example/3>.")[0]["content"][1]["text"],
            "https://quay.example/3"
        );
    }

    /// Whatever somebody writes, Jira takes it, and a later change of it goes there too.
    #[test]
    fn any_text_goes_and_is_whole_when_it_comes_back() {
        const PARTS: [&str; 34] = [
            "a",
            "b c",
            " ",
            "  ",
            "\n",
            "\n",
            "\n\n",
            "\n  ",
            "\n    ",
            "- ",
            "* ",
            "1. ",
            "12) ",
            "[ ] ",
            "[x] ",
            "# ",
            "### ",
            "> ",
            "---",
            "```",
            "```rust\n",
            "~~~",
            "`",
            "``",
            "**",
            "*",
            "_",
            "~~",
            "\\",
            "|",
            "| --- |",
            "[",
            "](https://quay.example/a_(b)",
            "https://quay.example)",
        ];
        // A row of numbers that looks like none, and is the same each time.
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % most as u64).unwrap()
        };
        for _ in 0..20_000 {
            let text: String = (0..=next(24)).map(|_| PARTS[next(PARTS.len())]).collect();
            let tree = tree(&text);
            takes(&tree, "", &text);
            assert!(markdown(&tree.to_string()).is_whole, "{text:?}");
        }
    }

    /// What a real Jira took and what it refused.
    #[track_caller]
    fn takes(node: &Value, within: &str, of: &str) {
        let is = node["type"].as_str().unwrap();
        let content = node["content"].as_array().map_or(&[][..], Vec::as_slice);
        let all: &[&str] = match within {
            "" => &["doc"],
            "doc" => &[
                "paragraph",
                "heading",
                "rule",
                "blockquote",
                "codeBlock",
                "bulletList",
                "orderedList",
                "taskList",
                "table",
            ],
            "blockquote" => &["paragraph", "codeBlock", "bulletList", "orderedList", "taskList"],
            "listItem" => &["paragraph", "codeBlock", "bulletList", "orderedList", "taskList"],
            "bulletList" | "orderedList" => &["listItem"],
            "taskList" => &["taskItem", "taskList"],
            "table" => &["tableRow"],
            "tableRow" => &["tableHeader", "tableCell"],
            "tableHeader" | "tableCell" => &["paragraph"],
            "codeBlock" => &["text"],
            _ => &["text", "hardBreak"],
        };
        assert!(all.contains(&is), "{is} in {within}: {of:?}");
        let marks: Vec<&str> = node["marks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|mark| mark["type"].as_str().unwrap())
            .collect();
        assert!(
            !marks.contains(&"code") || marks.iter().all(|mark| ["code", "link"].contains(mark)),
            "{of:?}"
        );
        assert!(is != "text" || node["text"] != "", "{of:?}");
        let has_to = matches!(
            is,
            "bulletList" | "orderedList" | "taskList" | "listItem" | "blockquote" | "table" | "tableRow"
        );
        assert!(!has_to || !content.is_empty(), "{is}: {of:?}");
        assert!(is != "taskList" || content[0]["type"] == "taskItem", "{of:?}");
        content.iter().for_each(|one| takes(one, is, of));
    }

    #[test]
    fn a_text_made_to_be_slow_is_not() {
        let begun = std::time::Instant::now();
        for sign in [
            "[",
            "](",
            "[a](",
            "`",
            "` ``",
            "_",
            "*a",
            "\\",
            "\\*",
            "https://",
            "~",
            "- ",
            "-\n",
            "> ",
            "|",
            "|\n",
            "|-|\n",
            "a\n\n",
            "- a\n  ",
            "- [ ] a\n  ",
        ] {
            let text = sign.repeat(65_536 / sign.len());
            assert!(tree(&text).to_string().len() < 20_000_000, "{sign}");
        }
        let deep: String = (0..300)
            .map(|nth| format!("{}- [x] a\n", " ".repeat(nth)))
            .collect();
        assert_ne!(tree(&deep), Value::Null);
        assert!(begun.elapsed().as_secs() < 10, "{:?}", begun.elapsed());
    }
}
