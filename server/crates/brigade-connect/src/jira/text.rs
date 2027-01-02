//! Jira's form of a text, as Markdown.
//!
//! Jira gives a description and a comment as a tree of nodes with marks. What Markdown has a form for comes in it. Of all else the
//! words come, and [`Text::is_whole`] says that something was left there. Whole is only what is named here: a node, a mark or an
//! attribute that nobody thought of has lost something, so that no text there is ever written over by one that has less.

use brigade_board::time::Instant;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::names::has_address;
use super::tree::is_web;
use crate::trello::or_none;
use crate::withheld::is_language;

/// A text of Jira's as it is here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    /// Whether nothing of it was left there.
    pub is_whole: bool,
    /// Whether a picture or a file stands in it, which comes as its name.
    pub has_pictures: bool,
}

members!(Node {
    is = "type": String,
    content: Vec<Node>,
    text: String,
    marks: Vec<Mark>,
    attrs: Map<String, Value>,
});
members!(Mark { is = "type": String, attrs: Map<String, Value> });

/// Reads a text as Jira answers it, which is `null` where there is none. One that cannot be read is empty, and not whole.
#[must_use]
pub fn markdown(answer: &str) -> Text {
    let Ok(root) = serde_json::from_str::<Option<Node>>(answer) else {
        return Text::default();
    };
    let mut reads = Reads { is_whole: true };
    let has_pictures = root.as_ref().is_some_and(Node::has_pictures);
    let text = root.map(|root| reads.blocks(&root.content, "\n\n"));
    Text {
        text: text.unwrap_or_default().trim_matches('\n').to_owned(),
        is_whole: reads.is_whole,
        has_pictures,
    }
}

struct Reads {
    is_whole: bool,
}

/// Words that have the same marks.
#[derive(Default)]
struct Piece<'a> {
    text: String,
    link: &'a str,
    is_strong: bool,
    is_struck: bool,
    is_em: bool,
    is_code: bool,
}

/// The marks that stand around words, the outermost first.
const AROUND: [fn(&Piece<'_>) -> bool; 3] = [
    |piece| piece.is_strong,
    |piece| piece.is_struck,
    |piece| piece.is_em,
];

impl Node {
    fn is_among_words(&self) -> bool {
        matches!(
            self.is.as_str(),
            "text"
                | "hardBreak"
                | "emoji"
                | "mention"
                | "date"
                | "status"
                | "inlineCard"
                | "mediaInline"
                | "inlineExtension"
                | "placeholder"
        )
    }

    fn has_pictures(&self) -> bool {
        matches!(self.is.as_str(), "media" | "mediaInline") || self.content.iter().any(Self::has_pictures)
    }

    fn is_list(&self) -> bool {
        matches!(self.is.as_str(), "bulletList" | "orderedList" | "taskList")
    }

    fn attr(&self, name: &str) -> &str {
        self.attrs.get(name).and_then(Value::as_str).unwrap_or_default()
    }

    /// The words that a node has outside its content. An id is none.
    fn says(&self) -> String {
        if self.is == "date" {
            return day(self.attrs.get("timestamp"));
        }
        let all = ["title", "text", "alt", "shortName", "url"].map(|name| self.attr(name));
        let says = all.into_iter().find(|text| !text.trim().is_empty());
        // Whoever did not say a name yet is called by a mail address there.
        let says = says.filter(|text| self.is != "mention" || !has_address(text));
        match says {
            Some(says) => says.to_owned(),
            None if self.is == "mention" => "@…".to_owned(),
            None => String::new(),
        }
    }
}

/// The day of a date in a text: Jira's editor writes milliseconds, and the page about it shows seconds.
fn day(at: Option<&Value>) -> String {
    let at = at.and_then(|at| at.as_i64().or_else(|| at.as_str()?.parse().ok()));
    let seconds = at.map(|at| if at.abs() > 100_000_000_000 { at / 1000 } else { at });
    let day = seconds.map(|seconds| Instant { seconds, nanos: 0 }.rfc3339());
    day.and_then(|day| Some(day.split_once('T')?.0.to_owned()))
        .unwrap_or_default()
}

fn is_nothing(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::String(text) => text.is_empty(),
        Value::Array(all) => all.is_empty(),
        _ => false,
    }
}

impl Reads {
    /// Holds that a node has no attribute but those that come here, and those that nobody sees.
    fn has_only(&mut self, attrs: &Map<String, Value>, names: &[&str]) {
        let is_known = |name: &str| names.contains(&name) || matches!(name, "localId" | "uniqueId");
        self.is_whole &= attrs
            .iter()
            .all(|(name, value)| is_known(name) || is_nothing(value));
    }

    fn blocks(&mut self, nodes: &[Node], between: &str) -> String {
        let mut out = String::new();
        for run in nodes.chunk_by(|a, b| a.is_among_words() && b.is_among_words()) {
            let text = match run {
                [one] if !one.is_among_words() => self.block(one),
                words => self.words(words),
            };
            if !text.is_empty() {
                if !out.is_empty() {
                    out.push_str(if run[0].is_list() { between } else { "\n\n" });
                }
                out.push_str(&text);
            }
        }
        out
    }

    fn block(&mut self, node: &Node) -> String {
        self.is_whole &= node.marks.is_empty();
        match node.is.as_str() {
            "paragraph" => {
                self.has_only(&node.attrs, &[]);
                self.words(&node.content)
            }
            "heading" => {
                self.has_only(&node.attrs, &["level"]);
                let level = node.attrs.get("level").and_then(Value::as_u64).unwrap_or(1);
                let text = self.words(&node.content);
                self.is_whole &= !text.contains('\n');
                let marks = "#".repeat(usize::try_from(level.clamp(1, 6)).unwrap_or(1));
                match text.is_empty() {
                    true => text,
                    false => format!("{marks} {}", text.replace('\n', " ")),
                }
            }
            "bulletList" => {
                self.has_only(&node.attrs, &[]);
                self.entries(node, |_, _| "-".to_owned())
            }
            "orderedList" => {
                self.has_only(&node.attrs, &["order"]);
                let first = node.attrs.get("order").and_then(Value::as_u64).unwrap_or(1);
                self.entries(node, |nth, _| format!("{}.", first.saturating_add(nth)))
            }
            "taskList" => {
                self.has_only(&node.attrs, &[]);
                self.entries(node, |_, entry| match entry.attr("state") {
                    "DONE" => "- [x]".to_owned(),
                    _ => "- [ ]".to_owned(),
                })
            }
            "codeBlock" => self.code(node),
            "blockquote" => {
                self.has_only(&node.attrs, &[]);
                let text = self.blocks(&node.content, "\n\n");
                let lines = text.lines().map(|line| format!("> {line}").trim_end().to_owned());
                lines.collect::<Vec<_>>().join("\n")
            }
            "rule" => "---".to_owned(),
            "table" => self.table(node),
            _ => {
                self.is_whole = false;
                let says = escaped(&node.says(), false, false).trim().to_owned();
                let holds = self.blocks(&node.content, "\n\n");
                match says.is_empty() || holds.is_empty() {
                    true => says + &holds,
                    false => format!("{says}\n\n{holds}"),
                }
            }
        }
    }

    fn entries(&mut self, list: &Node, mark: impl Fn(u64, &Node) -> String) -> String {
        let mut out: Vec<String> = Vec::new();
        for (nth, entry) in (0..).zip(&list.content) {
            // A list of ticks holds the one below it beside its ticks, and not in one.
            if entry.is_list() {
                let text = self.block(entry);
                out.push(within(&text, 2));
                continue;
            }
            self.has_only(&entry.attrs, &["state"]);
            self.is_whole &= entry.marks.is_empty() && matches!(entry.is.as_str(), "listItem" | "taskItem");
            let mark = mark(nth, entry);
            let text = self.blocks(&entry.content, "\n");
            let begins = entry.content.first();
            // Only words can stand on the line of the mark: a list or a code there would be read as words. Jira has a list begin with no words in
            // a paragraph of its own.
            let has_words = |first: &Node| {
                first.is == "paragraph" && (!first.content.is_empty() || entry.content.len() == 1)
            };
            let is_words = begins.is_none_or(|first| first.is_among_words() || has_words(first));
            let width = mark.find(' ').unwrap_or(mark.len()) + 1;
            let text = within(&text, width);
            out.push(match is_words {
                true => format!("{mark} {}", text.trim_start()).trim_end().to_owned(),
                false => format!("{mark}\n{text}"),
            });
        }
        out.join("\n")
    }

    fn code(&mut self, node: &Node) -> String {
        self.has_only(&node.attrs, &["language"]);
        self.is_whole &= node
            .content
            .iter()
            .all(|text| text.is == "text" && text.marks.is_empty());
        let text: String = node.content.iter().map(|text| text.text.as_str()).collect();
        let language = node.attr("language");
        // What finds a password has to see that a block of code begins here.
        let is_word = is_language(language);
        self.is_whole &= is_word;
        let fence = "`".repeat(ticks_in(&text).max(2) + 1);
        format!("{fence}{}\n{text}\n{fence}", if is_word { language } else { "" })
    }

    fn table(&mut self, table: &Node) -> String {
        // How wide it is drawn is no part of what it says.
        self.has_only(&table.attrs, &["layout", "width", "displayMode"]);
        let mut rows: Vec<Vec<String>> = Vec::new();
        for (nth, row) in table.content.iter().enumerate() {
            self.is_whole &= row.is == "tableRow";
            let mut cells = Vec::new();
            for cell in &row.content {
                // Markdown has a head in the first row, and nowhere else.
                self.is_whole &= cell.is == if nth == 0 { "tableHeader" } else { "tableCell" };
                let is_one = |name: &str| cell.attrs.get(name).is_none_or(|many| many.as_u64() == Some(1));
                self.is_whole &= is_one("colspan") && is_one("rowspan");
                self.has_only(&cell.attrs, &["colspan", "rowspan"]);
                self.is_whole &=
                    cell.content.len() < 2 && cell.content.iter().all(|one| one.is == "paragraph");
                let text = self.blocks(&cell.content, "\n");
                self.is_whole &= !text.contains('\n');
                let words: Vec<&str> = text
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .collect();
                cells.push(words.join(" ").replace('|', "\\|"));
            }
            rows.push(cells);
        }
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        let Some((head, rows)) = rows.split_first_mut().filter(|_| width > 0) else {
            return String::new();
        };
        // The head says how many cells a row has at most. A row that has fewer needs no more: a table of one long row and many short
        // ones would else become a text without end.
        head.resize(width, String::new());
        let line = |cells: &[String]| format!("| {} |", cells.join(" | "));
        let mut out = vec![line(head), line(&vec!["---".to_owned(); width])];
        out.extend(rows.iter().map(|cells| line(cells)));
        out.join("\n")
    }

    /// Words with their marks. Each line stands on one of its own.
    fn words(&mut self, nodes: &[Node]) -> String {
        let mut lines = vec![Vec::new()];
        self.pieces(nodes, &mut lines);
        let lines = lines.iter().map(|pieces| {
            let line = marked(pieces, 0);
            let line = line.trim();
            format!("{}{line}", if begins_something(line) { "\\" } else { "" })
        });
        lines.collect::<Vec<_>>().join("\n").trim().to_owned()
    }

    fn pieces<'a>(&mut self, nodes: &'a [Node], lines: &mut Vec<Vec<Piece<'a>>>) {
        for node in nodes {
            let mut piece = Piece::default();
            for mark in &node.marks {
                match mark.is.as_str() {
                    "strong" => piece.is_strong = true,
                    "strike" => piece.is_struck = true,
                    "em" => piece.is_em = true,
                    "code" => piece.is_code = true,
                    "link" => {
                        self.has_only(&mark.attrs, &["href"]);
                        piece.link = mark.attrs.get("href").and_then(Value::as_str).unwrap_or_default();
                    }
                    _ => self.is_whole = false,
                }
            }
            match node.is.as_str() {
                "text" => piece.text.clone_from(&node.text),
                "hardBreak" => {
                    lines.push(Vec::new());
                    continue;
                }
                "inlineCard" if !node.attr("url").is_empty() => {
                    self.has_only(&node.attrs, &["url"]);
                    piece.link = node.attr("url");
                    piece.text = piece.link.to_owned();
                }
                "emoji" => {
                    // One that a company made has a name and no sign.
                    let sign = node.attr("text");
                    self.is_whole &= !sign.is_empty() && !sign.starts_with(':');
                    piece.text = node.says();
                }
                _ => {
                    self.is_whole = false;
                    piece.text = node.says();
                }
            }
            // Of another address than one of the web the words alone would go back.
            self.is_whole &= piece.link.is_empty() || is_web(piece.link.trim());
            let Piece {
                link,
                is_strong,
                is_struck,
                is_em,
                is_code,
                ..
            } = piece;
            for (nth, text) in piece.text.split('\n').enumerate() {
                if nth > 0 {
                    lines.push(Vec::new());
                }
                if let Some(line) = lines.last_mut().filter(|_| !text.is_empty()) {
                    let text = text.to_owned();
                    line.push(Piece {
                        text,
                        link,
                        is_strong,
                        is_struck,
                        is_em,
                        is_code,
                    });
                }
            }
            self.pieces(&node.content, lines);
        }
    }
}

/// Every line further in. One with nothing on it stays so.
fn within(text: &str, by: usize) -> String {
    let lines = text.split('\n').map(|line| match line.is_empty() {
        true => String::new(),
        false => format!("{}{line}", " ".repeat(by)),
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Whether a line of words would be read as the beginning of something else. A number with a point is not among them: Markdown shows
/// it as it stands.
fn begins_something(line: &str) -> bool {
    let after = line.trim_start_matches('#');
    let is_heading = after.len() < line.len() && (after.is_empty() || after.starts_with(' '));
    let ticks = ["[ ] ", "[x] ", "[X] "];
    is_heading
        || line.starts_with('>')
        || line == "-"
        || line.starts_with("- ")
        || line == "+"
        || line.starts_with("+ ")
        || line.starts_with("--")
        || ticks.iter().any(|tick| line.starts_with(tick))
}

fn marked(pieces: &[Piece<'_>], depth: usize) -> String {
    if depth == 0 {
        let runs = pieces.chunk_by(|a, b| a.link == b.link);
        return runs.map(linked).collect();
    }
    let Some(has) = AROUND.get(depth - 1) else {
        return pieces
            .chunk_by(|a, b| a.is_code == b.is_code)
            .map(plain)
            .collect();
    };
    let runs = pieces.chunk_by(|a, b| has(a) == has(b));
    let runs = runs.map(|run| {
        let text = marked(run, depth + 1);
        let words = text.trim();
        if !has(&run[0]) || words.is_empty() {
            return text;
        }
        let mark = match depth {
            1 => "**",
            2 => "~~",
            // Three stars in a row are read in more than one way.
            _ if run[0].is_strong => "_",
            _ => "*",
        };
        // A mark with a space behind it is none.
        let begins = text.len() - text.trim_start().len();
        let ends = text.trim_end().len();
        format!("{}{mark}{words}{mark}{}", &text[..begins], &text[ends..])
    });
    runs.collect()
}

/// Words that have all their marks alike are one text, however many nodes they came in: a sign can need the next one to be read.
fn plain(run: &[Piece<'_>]) -> String {
    let text: String = run.iter().map(|piece| piece.text.as_str()).collect();
    if !run[0].is_code {
        return escaped(&text, !run[0].link.is_empty(), run[0].is_struck);
    }
    let ticks = "`".repeat(ticks_in(&text) + 1);
    let room = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{ticks}{room}{text}{room}{ticks}")
}

fn linked(run: &[Piece<'_>]) -> String {
    let to = run[0].link.trim();
    if to.is_empty() {
        return marked(run, 1);
    }
    let says: String = run.iter().map(|piece| piece.text.as_str()).collect();
    let is_web = to.starts_with("https://") || to.starts_with("http://");
    let is_plain = !to.contains(|sign: char| sign.is_whitespace() || "()<>\"".contains(sign))
        && !to.ends_with(|sign: char| ".,;:!?'*_~".contains(sign));
    if is_web && is_plain && (says == to || says.trim().is_empty()) {
        return to.to_owned();
    }
    let mut address = String::with_capacity(to.len());
    for sign in to.chars() {
        match sign {
            '(' => address.push_str("%28"),
            ')' => address.push_str("%29"),
            '<' => address.push_str("%3C"),
            '>' => address.push_str("%3E"),
            '"' => address.push_str("%22"),
            _ if sign.is_whitespace() || sign.is_control() => address.push_str("%20"),
            _ => address.push(sign),
        }
    }
    let text = marked(run, 1);
    let words = match text.trim() {
        "" => escaped(to, true, false),
        words => words.to_owned(),
    };
    format!("[{words}]({address})")
}

fn ticks_in(text: &str) -> usize {
    let runs = text.split(|sign| sign != '`').map(str::len);
    runs.max().unwrap_or(0)
}

/// Words with a backslash before each sign that would else be read as Markdown. An address stays as it is.
fn escaped(text: &str, is_in_link: bool, is_struck: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let last_link = text.rfind("](");
    let (mut before, mut address) = (' ', 0);
    for (at, sign) in text.char_indices() {
        let rest = &text[at..];
        let then = rest.chars().nth(1);
        let is_address = !is_in_link
            && sign == 'h'
            && at >= address
            && !before.is_alphanumeric()
            && (rest.starts_with("https://") || rest.starts_with("http://"));
        if is_address {
            let ends = |sign: char| sign.is_whitespace() || "<>\"".contains(sign);
            address = at + rest.find(ends).unwrap_or(rest.len());
        }
        let is_read = at >= address
            && match sign {
                '`' | '*' => true,
                '\\' => then.is_none_or(|then| then.is_ascii_punctuation()),
                '_' => !before.is_alphanumeric() && then.is_none_or(|then| !then.is_whitespace()),
                '~' => is_struck || before == '~' || then == Some('~'),
                '[' => is_in_link || last_link.is_some_and(|last| last > at),
                ']' => is_in_link,
                _ => false,
            };
        if is_read {
            out.push('\\');
        }
        out.push(sign);
        before = sign;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(content: &Value) -> Text {
        markdown(&json!({"type": "doc", "version": 1, "content": content}).to_string())
    }

    fn words(content: &Value) -> Text {
        of(&json!([{"type": "paragraph", "content": content}]))
    }

    fn text(says: &str, marks: &[&str]) -> Value {
        let marks: Vec<Value> = marks.iter().map(|mark| json!({"type": mark})).collect();
        json!({"type": "text", "text": says, "marks": marks})
    }

    fn link(says: &str, to: &str) -> Value {
        json!({"type": "text", "text": says, "marks": [{"type": "link", "attrs": {"href": to}}]})
    }

    fn line(says: &str) -> Value {
        json!({"type": "paragraph", "content": [{"type": "text", "text": says}]})
    }

    #[track_caller]
    fn whole(is: Text, says: &str) {
        assert_eq!((is.text.as_str(), is.is_whole), (says, true));
    }

    #[track_caller]
    fn in_part(is: Text, says: &str) {
        assert_eq!((is.text.as_str(), is.is_whole), (says, false));
    }

    #[test]
    fn what_markdown_has_comes_whole() {
        whole(markdown("null"), "");
        whole(
            of(&json!([
                {"type": "heading", "attrs": {"level": 2}, "content": [text("Mooring", &[])]},
                {"type": "paragraph", "content": [
                    text("The line ", &[]), text("must hold ", &["strong"]), text("and ", &["strong", "em"]),
                    text("not", &["strike"]), {"type": "hardBreak"}, text("run `x`", &["code"]), text(" twice.", &[]),
                ]},
                {"type": "rule"},
                {"type": "blockquote", "content": [line("One."), line("Two.")]},
                {"type": "codeBlock", "attrs": {"language": "rust"}, "content": [text("let a = \"```\";\n\n*b", &[])]},
            ])),
            "## Mooring\n\nThe line **must hold _and_** ~~not~~\n`` run `x` `` twice.\n\n---\n\n> One.\n>\n> Two.\n\n\
             ````rust\nlet a = \"```\";\n\n*b\n````",
        );
    }

    /// As a real Jira wrote it, of a made-up text in its older form.
    #[test]
    fn a_text_that_jira_wrote_itself() {
        let doc = json!([
            {"type": "paragraph", "content": [
                text("The line ", &[]), text("must hold ", &["strong"]), text("and", &["em", "strong"]), text(" see ", &[]),
                link("the pier", "https://pier.example/a_b"), text(" ", &[]),
                {"type": "emoji", "attrs": {"shortName": ":slight_smile:", "id": "1f642", "text": "🙂"}},
            ]},
            {"type": "table", "attrs": {"isNumberColumnEnabled": false, "layout": "default"}, "content": [
                {"type": "tableRow", "content": [{"type": "tableHeader", "attrs": {}, "content": [
                    {"type": "paragraph", "content": [text("Berth", &["strong"])]},
                ]}]},
                {"type": "tableRow", "content": [{"type": "tableCell", "attrs": {}, "content": [line("4")]}]},
            ]},
            {"type": "orderedList", "attrs": {"order": 1}, "content": [{"type": "listItem", "content": [line("first")]}]},
            {"type": "codeBlock", "attrs": {"language": "java"}, "content": [text("int a = 1; // *b*", &[])]},
        ]);
        whole(
            of(&doc),
            "The line **must hold _and_** see [the pier](https://pier.example/a_b) 🙂\n\n\
             | **Berth** |\n| --- |\n| 4 |\n\n1. first\n\n```java\nint a = 1; // *b*\n```",
        );
        let panel = json!([{"type": "panel", "attrs": {"panelType": "info"}, "content": [line("The gap.")]}]);
        in_part(of(&panel), "The gap.");
    }

    #[test]
    fn lists_stand_within_each_other() {
        let entry = |content: Value| json!({"type": "listItem", "content": content});
        whole(
            of(&json!([
                {"type": "orderedList", "attrs": {"order": 9}, "content": [
                    entry(json!([line("Nine"), {"type": "bulletList", "content": [entry(json!([line("a"), line("b")]))]}])),
                    entry(json!([{"type": "codeBlock", "content": [text("x", &[])]}])),
                    entry(json!([])),
                ]},
                {"type": "taskList", "attrs": {"localId": "7"}, "content": [
                    {"type": "taskItem", "attrs": {"localId": "8", "state": "DONE"}, "content": [text("Paint", &[])]},
                    {"type": "taskList", "content": [
                        {"type": "taskItem", "attrs": {"state": "TODO"}, "content": [text("Dry", &[])]},
                    ]},
                ]},
            ])),
            "9. Nine\n   - a\n\n     b\n10.\n    ```\n    x\n    ```\n11.\n\n- [x] Paint\n  - [ ] Dry",
        );
    }

    #[test]
    fn a_table_is_whole_where_markdown_has_one_like_it() {
        let cell =
            |is: &str, says: &str| json!({"type": is, "attrs": {"colspan": 1}, "content": [line(says)]});
        let row = |cells: Value| json!({"type": "tableRow", "content": cells});
        let table =
            |rows: Value| of(&json!([{"type": "table", "attrs": {"layout": "center"}, "content": rows}]));
        let head = row(json!([cell("tableHeader", "Berth"), cell("tableHeader", "a|b")]));
        let says = "| Berth | a\\|b |\n| --- | --- |\n| 4 |";
        whole(table(json!([head, row(json!([cell("tableCell", "4")]))])), says);
        in_part(table(json!([head, row(json!([cell("tableHeader", "4")]))])), says);
        let wide = json!({"type": "tableCell", "attrs": {"colspan": 2}, "content": [line("4")]});
        in_part(table(json!([head, row(json!([wide]))])), says);
        let two = json!({"type": "tableCell", "content": [line("4"), line("5")]});
        in_part(
            table(json!([head, row(json!([two]))])),
            "| Berth | a\\|b |\n| --- | --- |\n| 4 5 |",
        );
    }

    #[test]
    fn of_what_has_no_form_the_words_come() {
        in_part(
            of(&json!([
                {"type": "panel", "attrs": {"panelType": "warning"}, "content": [line("Mind the gap.")]},
                {"type": "expand", "attrs": {"title": "Older *notes*"}, "content": [line("None.")]},
                {"type": "mediaSingle", "content": [{"type": "media", "attrs": {"id": "0f", "alt": "pier.png"}}]},
                {"type": "somethingNew", "content": [text("Words", &[]), text(" too", &[])]},
            ])),
            "Mind the gap.\n\nOlder \\*notes\\*\n\nNone.\n\npier.png\n\nWords too",
        );
        in_part(
            words(&json!([
                {"type": "mention", "attrs": {"id": "5b10-secret", "text": "@Mira Lund"}}, text(" by ", &[]),
                {"type": "date", "attrs": {"timestamp": "1792195200000"}}, text(" ", &[]),
                {"type": "status", "attrs": {"text": "AT SEA", "color": "blue"}},
            ])),
            "@Mira Lund by 2026-10-17 AT SEA",
        );
        in_part(
            words(&json!([
                text("red", &["textColor"]),
                text(" H", &[]),
                text("2", &["subsup"])
            ])),
            "red H2",
        );
        // An attribute that nobody here has heard of is lost as well.
        in_part(
            of(&json!([{"type": "paragraph", "attrs": {"tone": "sad"}, "content": [text("So.", &[])]}])),
            "So.",
        );
    }

    #[test]
    fn no_account_and_no_mail_address_comes_with_a_mention() {
        let of = |attrs: Value| words(&json!([{"type": "mention", "attrs": attrs}]));
        in_part(of(json!({"id": "5b10-secret"})), "@…");
        in_part(
            of(json!({"id": "5b10-secret", "text": "@mira@harbour.example"})),
            "@…",
        );
    }

    #[test]
    fn a_sign_stands_for_itself() {
        let same = |says: &str| whole(words(&json!([text(says, &[])])), says);
        for says in [
            "snake_case_name",
            "1. first",
            "C:\\docks\\four",
            "[BUG] it leaks",
            "a - b",
            "-5 at night",
            "#4 is ours",
            "~5",
            "see https://pier.example/_a_*b*?c=[d](e) now",
        ] {
            same(says);
        }
        let other = |says: &str, is: &str| whole(words(&json!([text(says, &[])])), is);
        other("2 * 3 `a` _b_", "2 \\* 3 \\`a\\` \\_b_");
        other("# no heading", "\\# no heading");
        other("- no list", "\\- no list");
        other("--- | ---", "\\--- | ---");
        other("> no quote", "\\> no quote");
        other("+ tax", "\\+ tax");
        other("[x] no tick", "\\[x] no tick");
        other("~~~ no code", "\\~\\~\\~ no code");
        other(
            "![no file](file:0123456789abcdef)",
            "!\\[no file](file:0123456789abcdef)",
        );
        other("a \\* b", "a \\\\\\* b");
        whole(
            words(&json!([
                text("a [link", &[]),
                text("](https://pier.example) not", &[])
            ])),
            "a \\[link](https://pier.example) not",
        );
        whole(words(&json!([text("~5 left", &["strike"])])), "~~\\~5 left~~");
        // Each line begins anew.
        whole(
            words(&json!([text("a", &[]), {"type": "hardBreak"}, text("- b\n# c", &[])])),
            "a\n\\- b\n\\# c",
        );
    }

    #[test]
    fn a_link_keeps_its_address() {
        whole(
            words(&json!([link(
                "https://pier.example/a_b",
                "https://pier.example/a_b"
            )])),
            "https://pier.example/a_b",
        );
        whole(
            words(&json!([{"type": "inlineCard", "attrs": {"url": "https://pier.example/4"}}])),
            "https://pier.example/4",
        );
        whole(
            words(&json!([link("the [new] pier", "https://pier.example/a (b)")])),
            "[the \\[new\\] pier](https://pier.example/a%20%28b%29)",
        );
        whole(
            words(&json!([link("https://pier.example.", "https://pier.example.")])),
            "[https://pier.example.](https://pier.example.)",
        );
        in_part(
            words(&json!([{"type": "inlineCard", "attrs": {"data": {"name": "x"}}}])),
            "",
        );
        // None of these would be a link any more once the text goes back there.
        for to in [
            "mailto:pier@example.com",
            "tel:+1555",
            "#the-pier",
            "/browse/PIER-4",
        ] {
            let read = words(&json!([link("the pier", to)]));
            assert!(!read.is_whole && read.text.contains("the pier"), "{to}");
        }
    }

    /// What finds a password reads Markdown: both have to mean the same by a block of code and by a cell.
    #[test]
    fn a_password_is_found_in_what_comes_of_a_text() {
        const SECRET: &str = "Kv7hunter";
        let code = |language: &str, says: String| json!([line("Password:"), {"type": "codeBlock", "attrs": {"language": language}, "content": [text(&says, &[])]}]);
        let cell = |is: &str, says: &str| json!({"type": is, "content": [line(says)]});
        let table = |rows: &[[&str; 2]]| {
            let rows = rows.iter().enumerate().map(|(nth, row)| {
                let is = if nth == 0 { "tableHeader" } else { "tableCell" };
                json!({"type": "tableRow", "content": row.map(|says| cell(is, says))})
            });
            json!([{"type": "table", "content": rows.collect::<Vec<Value>>()}])
        };
        let behind = format!("ab|{SECRET}");
        let left: Vec<String> = [
            code("rust", SECRET.to_owned()),
            code("c++", SECRET.to_owned()),
            code("objective-c", SECRET.to_owned()),
            code("c++", format!("int a = 1;\n// see below\nauto b = \"{SECRET}\";")),
            code("", format!("```\nx\n```\nand then\n{SECRET}")),
            table(&[["Who", "Password"], ["Mira", SECRET]]),
            table(&[["Who", "Password"], ["Mira|Tomas", SECRET]]),
            table(&[["Who|what", "Password"], ["Mira", SECRET]]),
            table(&[["Who", "Password"], ["Mira", &behind]]),
            table(&[["Place", "Pier"], ["Password", &behind]]),
            table(&[["Who", "Password"], ["Mira\\|Tomas", SECRET]]),
            table(&[["Who", "Password"], ["Mira\\", SECRET]]),
            json!([{"type": "panel", "content": [{"type": "paragraph", "content": [
                text("Password: ", &["strong"]), text(SECRET, &["code"]),
            ]}]}]),
        ]
        .iter()
        .map(|doc| crate::withheld::clean(&of(doc).text).text)
        .filter(|text| text.contains(SECRET))
        .collect();
        assert_eq!(left, Vec::<String>::new());
    }

    #[test]
    fn one_that_cannot_be_read_is_not_whole() {
        in_part(markdown("{\"content\": 4}"), "");
        // As deep as nobody writes: Jira is asked for a hundred issues at once, and this one is to spoil no other.
        in_part(
            markdown(&format!(
                "{}{}",
                "{\"content\":[".repeat(5_000),
                "]}".repeat(5_000)
            )),
            "",
        );
    }

    #[test]
    fn a_text_made_to_be_slow_is_not() {
        let begun = std::time::Instant::now();
        for sign in ["[", "](", "`", "_", "\\", "https://", "~", "- "] {
            let text = words(&json!([text(&sign.repeat(100_000), &[])]));
            assert!(!text.text.is_empty(), "{sign}");
        }
        let cell = json!({"type": "tableCell"});
        let long = json!({"type": "tableRow", "content": vec![cell; 5_000]});
        let mut rows = vec![long];
        rows.resize(5_000, json!({"type": "tableRow"}));
        assert!(of(&json!([{"type": "table", "content": rows}])).text.len() < 200_000);
        assert!(begun.elapsed().as_secs() < 5);
    }
}
