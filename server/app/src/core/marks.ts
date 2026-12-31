// Reads the Markdown that people and sessions write on the board: headings, lists, quotes, code, emphasis and links.
//
// It makes a tree of plain objects and never HTML; what it does not know stays the text it is. It goes through a text
// once: wherever it looks ahead, it remembers what it found, so that a text made to be slow takes no longer than any other.

export type Span =
  | string
  | { is: "strong" | "em" | "struck"; spans: Span[] }
  | { is: "code"; text: string }
  | { is: "link"; to: string; spans: Span[] }
  /** A file of the work item that the text stands on, by its id: `![name](file:id)`. */
  | { is: "file"; id: string; name: string }
  /** A picture that somebody pasted into the text at Trello, by its id there: `![name](address)`. */
  | { is: "file-there"; there: string; name: string; to: string }
  /** "work item 12" */
  | { is: "item"; number: number; text: string };

/** The line of the text that something begins on, from 0, when it was asked for. */
interface Begins {
  line?: number;
}

export interface Entry extends Begins {
  spans: Span[];
  /** A checkbox, and whether it is ticked. */
  done?: boolean;
  blocks: Block[];
}

export type Block = Begins & (
  | { is: "heading"; level: number; spans: Span[] }
  | { is: "text"; lines: Span[][] }
  | { is: "code"; text: string }
  | { is: "quote"; blocks: Block[] }
  | { is: "list"; from?: number; entries: Entry[] }
  /** Its rows stand on the lines from the second after its head on. */
  | { is: "table"; head: Span[][]; rows: Span[][][] }
  | { is: "rule" }
);

const HEADING = /^ {0,3}(#{1,6})[ \t]+(.*)$/;
// Three backticks that end on the same line are code within a text.
const FENCE = /^ {0,3}(?:(```+)[^`]*|(~~~+).*)$/;
const RULE = /^ {0,3}([-*_])[ \t]*(?:\1[ \t]*){2,}$/;
const ENTRY = /^( *)([-*+]|\d{1,9}[.)])( +|$)(.*)$/;
const TICK = /^\[([ xX])\][ \t]+(.*)$/;
const QUOTE = /^ {0,3}> ?(.*)$/;
const DIVIDER = /^ *\|?(?: *:?-+:? *\|)+ *(?::?-+:? *)?$/;
/** Lists and quotes within each other, further in than anybody reads. */
const DEEPEST = 8;

/** With `lines`, each part says which line of the text it begins on. */
export function read(text: string, lines = false): Block[] {
  return blocks(text.split("\n"), 0, lines ? 0 : undefined);
}

/**
 * A text whose lines were broken at a width, as a changelog's are, with each paragraph and each entry on one line. What people write on
 * the board keeps its lines, and is not read through this.
 */
export function unwrapped(text: string): string {
  const all: string[] = [];
  let fence: string | undefined;
  let isTable = false;
  /** Whether words can go on from the line before, which ends in no break that was meant. */
  let isOpen: boolean = false;
  for (const line of text.split("\n")) {
    const opens = FENCE.exec(line);
    if (fence !== undefined) {
      all.push(line);
      if (line.trim().startsWith(fence) && !line.trim().replaceAll(fence[0]!, "")) fence = undefined;
      continue;
    }
    if (line.trim() === "") isTable = false;
    else if (line.length < 1000 && line.includes("|") && DIVIDER.test(line)) isTable = true;
    const isRow = isTable || line.trimStart().startsWith("|");
    const goesOn: boolean = isOpen && !isRow && line.trim() !== "" && !starts(line);
    if (goesOn) all[all.length - 1] += ` ${line.trim()}`;
    else all.push(line);
    fence = opens?.[1] ?? opens?.[2];
    isOpen = goesOn || (line.trim() !== "" && !fence && !isRow && !HEADING.test(line) && !RULE.test(line));
    if (line.endsWith("  ") || line.endsWith("\\")) isOpen = false;
  }
  return all.join("\n");
}

/** `first` is the line of the whole text that these begin on, when that is asked for. */
function blocks(lines: string[], depth: number, first: number | undefined): Block[] {
  const all: Block[] = [];
  const on = (at: number): Begins => (first === undefined ? {} : { line: first + at });
  let text: Span[][] = [];
  let at = 0;
  const flush = () => {
    if (text.length > 0) all.push({ is: "text", lines: text, ...on(at - text.length) });
    text = [];
  };
  while (at < lines.length) {
    const line = lines[at]!;
    if (line.trim() === "") {
      flush();
      at++;
      continue;
    }
    const opens = FENCE.exec(line);
    const fence = opens?.[1] ?? opens?.[2];
    const isEnd = (line: string) => line.trim().startsWith(fence!) && !line.trim().replaceAll(fence![0]!, "");
    if (fence) {
      flush();
      const [code, begins]: [string[], Begins] = [[], on(at + 1)];
      for (at++; at < lines.length && !isEnd(lines[at]!); at++) code.push(lines[at]!);
      at++;
      all.push({ is: "code", text: code.join("\n"), ...begins });
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      flush();
      all.push({ is: "heading", level: heading[1]!.length, spans: spans(heading[2]!.trimEnd().replace(/(^|[ \t])#+$/, "")), ...on(at) });
      at++;
      continue;
    }
    if (RULE.test(line)) {
      flush();
      all.push({ is: "rule" });
      at++;
      continue;
    }
    if (depth < DEEPEST && QUOTE.test(line)) {
      flush();
      const inner: string[] = [];
      const from = first === undefined ? undefined : first + at;
      for (; at < lines.length; at++) {
        const quoted = QUOTE.exec(lines[at]!);
        if (!quoted) break;
        inner.push(quoted[1]!);
      }
      all.push({ is: "quote", blocks: blocks(inner, depth + 1, from) });
      continue;
    }
    if (depth < DEEPEST && ENTRY.test(line)) {
      flush();
      const read = list(lines, at, depth, first);
      all.push(read.list);
      at = read.at;
      continue;
    }
    if (line.includes("|") && at + 1 < lines.length && lines[at + 1]!.length < 1000 && DIVIDER.test(lines[at + 1]!)) {
      flush();
      const head = cells(line);
      const rows: Span[][][] = [];
      const begins = on(at);
      for (at += 2; at < lines.length && lines[at]!.includes("|"); at++) rows.push(cells(lines[at]!));
      all.push({ is: "table", head, rows, ...begins });
      continue;
    }
    text.push(spans(line.trim()));
    at++;
  }
  flush();
  return all;
}

const isNumber = (mark: string) => mark >= "0" && mark <= ":";

function list(lines: string[], start: number, depth: number, whole: number | undefined): { list: Block; at: number } {
  const [, indent, mark] = ENTRY.exec(lines[start]!)!;
  const [edge, numbered] = [indent!.length, isNumber(mark!)];
  const entries: Entry[] = [];
  let at = start;
  while (at < lines.length) {
    const entry = ENTRY.exec(lines[at]!);
    if (!entry || entry[1]!.length !== edge || isNumber(entry[2]!) !== numbered) break;
    const tick = TICK.exec(entry[4]!);
    const inner: string[] = [];
    const line = whole === undefined ? undefined : whole + at;
    // What stands further in is the entry's, blank lines between included.
    for (at++; at < lines.length; at++) {
      const line = lines[at]!;
      const further = line.length - line.trimStart().length;
      if (line.trim() === "") {
        const next = lines[at + 1];
        if (next === undefined || next.trim() === "") break;
        if (next.length - next.trimStart().length <= edge) break;
      } else if (further <= edge) {
        // A line that goes on with the entry's own words, as long as nothing else begins there.
        if (inner.length > 0 || edge > 0 || starts(line)) break;
      }
      inner.push(line.slice(Math.min(further, edge + 2)));
    }
    const first = spans(tick ? tick[2]! : entry[4]!);
    entries.push({
      spans: first,
      ...(tick ? { done: tick[1] !== " " } : {}),
      blocks: blocks(inner, depth + 1, line === undefined ? undefined : line + 1),
      ...(line === undefined ? {} : { line }),
    });
    // One blank line between two entries.
    if (at + 1 < lines.length && lines[at]!.trim() === "") {
      const next = ENTRY.exec(lines[at + 1]!);
      if (next && next[1]!.length === edge && isNumber(next[2]!) === numbered) at++;
    }
  }
  const from = numbered ? Number.parseInt(mark!, 10) : 1;
  return { list: { is: "list", ...(numbered ? { from } : {}), entries }, at };
}

const starts = (line: string) => [ENTRY, HEADING, FENCE, QUOTE, RULE].some((begins) => begins.test(line));

function cells(line: string): Span[][] {
  return line.trim().replace(/^\||\|$/g, "").split("|").map((cell) => spans(cell.trim()));
}

/** Where each mark comes next, looked for once however often it is asked. */
class Ahead {
  private text: string;
  private found = new Map<string, number>();
  constructor(text: string) {
    this.text = text;
  }
  next(mark: string, from: number): number {
    const had = this.found.get(mark);
    if (had !== undefined && (had === -1 || had >= from)) return had;
    const at = this.text.indexOf(mark, from);
    this.found.set(mark, at);
    return at;
  }
}

const MARKS = [["**", "strong"], ["~~", "struck"], ["*", "em"], ["_", "em"]] as const;
/** An address is one of these two and nothing else. */
const ADDRESS = /^https?:\/\/[^\s<>"]+$/i;
const WORDS = /[\p{L}\p{N}]/u;
const FILE = /!\[([^\]\n]*)\]\(file:([0-9a-f]{16})\)/y;
/** The address that Trello writes for one is of a smaller version of it. */
const THERE = "](https://trello.com/1/cards/";
const FILE_THERE = /!\[([^\]\n]*)\]\((https:\/\/trello\.com\/1\/cards\/[0-9a-f]{24}\/attachments\/([0-9a-f]{24})\/(?:previews\/[0-9a-f]{24}\/)?download\/[^\s()<>"]{1,300})\)/y;
const ITEM = /work item (\d{1,9})(?![\p{L}\p{N}])/iuy;

/** One line's words. `within` are the marks it is inside of, so that nothing is inside itself. */
export function spans(text: string, within = ""): Span[] {
  const all: Span[] = [];
  const ahead = new Ahead(text);
  let plain = 0;
  let at = 0;
  const put = (span: Span, end: number) => {
    if (at > plain) all.push(text.slice(plain, at));
    all.push(span);
    at = plain = end;
  };
  scan: while (at < text.length) {
    const mark = text[at]!;
    if (mark === "\\" && /[\\`*_~[\]#|>-]/.test(text[at + 1] ?? "")) {
      put(text[at + 1]!, at + 2);
      continue;
    }
    if (mark === "`") {
      let ticks = 1;
      while (text[at + ticks] === "`") ticks++;
      const fence = "`".repeat(Math.min(ticks, 3));
      const end = ahead.next(fence, at + ticks);
      if (end >= 0) put({ is: "code", text: text.slice(at + ticks, end).trim() }, end + fence.length);
      else at += ticks;
      continue;
    }
    if (mark === "!" && text[at + 1] === "[") {
      const close = ahead.next("](file:", at + 2);
      // Where no file is named behind it nothing is looked for: a text made to be slow would have it looked for at every sign.
      if (close >= 0 && close === ahead.next("]", at + 2)) {
        FILE.lastIndex = at;
        const file = FILE.exec(text);
        if (file) {
          put({ is: "file", id: file[2]!, name: file[1]!.trim() || "a file" }, at + file[0].length);
          continue;
        }
      }
      const other = ahead.next(THERE, at + 2);
      if (other >= 0 && other === ahead.next("]", at + 2)) {
        FILE_THERE.lastIndex = at;
        const file = FILE_THERE.exec(text);
        if (file) {
          put({ is: "file-there", there: file[3]!, name: file[1]!.trim() || "a picture", to: file[2]! }, at + file[0].length);
          continue;
        }
      }
    }
    if (mark === "[" && !within.includes("[")) {
      const [close, other] = [ahead.next("](", at + 1), ahead.next("[", at + 1)];
      const end = close >= 0 && (other < 0 || other > close) ? ahead.next(")", close) : -1;
      if (end >= 0) {
        const to = text.slice(close + 2, end).trim();
        if (ADDRESS.test(to)) {
          put({ is: "link", to, spans: spans(text.slice(at + 1, close), `${within}[`) }, end + 1);
          continue;
        }
      }
    }
    if (mark === "h" && !within.includes("[") && !WORDS.test(text[at - 1] ?? "")) {
      const found = /^https?:\/\/[^\s<>"]+/i.exec(text.slice(at, at + 2048))?.[0].replace(/[.,;:!?'*_~]+$/, "");
      // A bracket that the text around it opened is no part of the address.
      const to = found?.endsWith(")") && !found.includes("(") ? found.slice(0, -1) : found;
      if (to && to.length > 8) {
        put({ is: "link", to, spans: [to] }, at + to.length);
        continue;
      }
    }
    if ((mark === "w" || mark === "W") && !WORDS.test(text[at - 1] ?? "")) {
      ITEM.lastIndex = at;
      const item = ITEM.exec(text);
      if (item) {
        put({ is: "item", number: Number(item[1]), text: item[0] }, at + item[0].length);
        continue;
      }
    }
    for (const [sign, is] of MARKS) {
      if (mark !== sign[0] || within.includes(sign[0]!) || !text.startsWith(sign, at)) continue;
      const [from, before] = [at + sign.length, text[at - 1] ?? ""];
      // `snake_case` and `2 * 3 * 4` are no emphasis.
      if (/\s/.test(text[from] ?? " ") || (sign === "_" && WORDS.test(before))) break;
      const end = ahead.next(sign, from + 1);
      if (end < 0 || /\s/.test(text[end - 1]!) || (sign === "_" && WORDS.test(text[end + 1] ?? ""))) break;
      put({ is, spans: spans(text.slice(from, end), within + sign[0]!) }, end + sign.length);
      continue scan;
    }
    at++;
  }
  if (text.length > plain) all.push(text.slice(plain));
  return all;
}

/** The beginning of a text in one line, without its marks. */
export function inShort(text: string): string {
  const all = text.slice(0, 600).replace(/!(\[[^\]\n]*\]\((?:file:[0-9a-f]{16}\)|https:\/\/trello\.com\/1\/cards\/))/g, "$1").replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/^\s*(#+|[-*]|>|\d+\.)\s+/gm, "").replace(/[*`]+/g, "").replace(/\s+/g, " ").trim();
  return all.length > 160 || text.length > 600 ? `${all.slice(0, 160).trimEnd()}…` : all;
}
