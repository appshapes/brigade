// Where in a text somebody clicked, when what they see is that text formatted.

/** What begins a line of Markdown and is not among the words on the page. */
const BEGINS = /^\s*(?:>\s?)*\s*(?:#{1,6}\s+|(?:[-*+]|\d{1,9}[.)])\s+(?:\[[ xX]\]\s+)?|\|\s*)?/;

/** The place in one line of the source that comes after the words `before`, as they are shown. */
export function after(line: string, before: string, isCode = false): number {
  let at = isCode ? 0 : BEGINS.exec(line)![0].length;
  for (const sign of before) {
    if (!isCode && /\s/.test(sign)) continue;
    const next = line.indexOf(sign, at);
    if (next < 0) break;
    at = next + sign.length;
    // A link's address is not among its words.
    if (!isCode && line.startsWith("](", at)) at = line.indexOf(")", at) + 1 || at;
  }
  return at;
}

function pointAt(x: number, y: number): { node: Node; offset: number } | undefined {
  const at = document.caretPositionFromPoint?.(x, y);
  if (at) return { node: at.offsetNode, offset: at.offset };
  const range = document.caretRangeFromPoint?.(x, y);
  return range ? { node: range.startContainer, offset: range.startOffset } : undefined;
}

/**
 * Where in `source` the click was: on the line that was clicked, as near the word as can be told. Undefined where that
 * cannot be told, which is the end.
 */
export function caretAt(source: string, root: Element, { clientX, clientY }: { clientX: number; clientY: number }): number | undefined {
  const point = pointAt(clientX, clientY);
  if (!point || !root.contains(point.node)) return undefined;
  const element = point.node instanceof Element ? point.node : point.node.parentElement!;
  const holder = element.closest<HTMLElement>("[data-line]");
  const range = document.createRange();
  range.setStart(holder && root.contains(holder) ? holder : root, 0);
  range.setEnd(point.node, point.offset);
  const before = range.cloneContents();
  for (const end of before.querySelectorAll("br")) end.replaceWith("\n");
  const shown = before.textContent!.split("\n");
  const lines = source.split("\n");
  const at = Number(holder?.dataset.line ?? 0) + shown.length - 1;
  if (lines[at] === undefined) return undefined;
  const isPlain = !holder || holder.tagName === "PRE";
  return lines.slice(0, at).reduce((sum, line) => sum + line.length + 1, 0) + after(lines[at], shown.at(-1)!, isPlain);
}
