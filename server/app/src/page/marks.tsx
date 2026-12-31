// Shows what `core/marks.ts` read. Every text is a text here, and nothing of anybody's is ever read as HTML.

import { memo, useMemo, type MouseEvent, type ReactNode } from "react";
import { read, type Block, type Span } from "../core/marks.ts";
import { InText, InTextThere } from "./files.tsx";
import { useOpenItem } from "./ui.tsx";
import { useTeam } from "./team.tsx";

/** `level` is the first heading's, whichever level somebody's text begins with: the page has its own above it. */
export const Marks = memo(function Marks({ text, level }: { text: string; level: 2 | 3 | 4 }) {
  const blocks = useMemo(() => read(text, true), [text]);
  const levels = [...new Set(blocks.flatMap((of) => (of.is === "heading" ? [of.level] : [])))].sort();
  const ranked = blocks.map((of) => (of.is === "heading" ? { ...of, level: levels.indexOf(of.level) + level } : of));
  return <div className="marks">{ranked.map(block)}</div>;
});

function block(of: Block, key: number): ReactNode {
  switch (of.is) {
    case "heading": {
      const Heading = `h${Math.min(6, of.level)}` as "h3";
      return <Heading key={key} data-line={of.line}>{of.spans.map(span)}</Heading>;
    }
    case "text":
      return (
        <p key={key} data-line={of.line}>
          {of.lines.flatMap((line, at) => [at > 0 && <br key={`br${at}`} />, <Fragment key={at} of={line} />])}
        </p>
      );
    case "code":
      return <pre key={key} tabIndex={0} data-line={of.line}><code>{of.text}</code></pre>;
    case "quote":
      return <blockquote key={key}>{of.blocks.map(block)}</blockquote>;
    case "rule":
      return <hr key={key} />;
    case "table":
      return (
        <div key={key} className="wide" tabIndex={0}>
          <table>
            <thead><tr data-line={of.line}>{of.head.map((cell, at) => <th key={at}>{cell.map(span)}</th>)}</tr></thead>
            <tbody>
              {of.rows.map((row, at) => <tr key={at} data-line={of.line! + 2 + at}>{row.map((cell, at) => <td key={at}>{cell.map(span)}</td>)}</tr>)}
            </tbody>
          </table>
        </div>
      );
    case "list": {
      const entries = of.entries.map((entry, at) => (
        <li key={at} data-line={entry.line} className={entry.done === undefined ? undefined : "tick"}>
          {entry.done !== undefined && (
            <span role="img" aria-label={entry.done ? "Done:" : "Not done:"} className={entry.done ? "box done" : "box"} />
          )}
          {entry.spans.map(span)}
          {entry.blocks.map(block)}
        </li>
      ));
      return of.from === undefined ? <ul key={key}>{entries}</ul> : <ol key={key} start={of.from}>{entries}</ol>;
    }
  }
}

function Fragment({ of }: { of: Span[] }) {
  return <>{of.map(span)}</>;
}

function span(of: Span, key: number): ReactNode {
  if (typeof of === "string") return of;
  switch (of.is) {
    case "strong":
      return <strong key={key}>{of.spans.map(span)}</strong>;
    case "em":
      return <em key={key}>{of.spans.map(span)}</em>;
    case "struck":
      return <s key={key}>{of.spans.map(span)}</s>;
    case "code":
      return <code key={key}>{of.text}</code>;
    case "link":
      return <a key={key} href={of.to} target="_blank" rel="noopener noreferrer">{of.spans.map(span)}</a>;
    case "file":
      return <InText key={key} id={of.id} name={of.name} />;
    case "file-there":
      return <InTextThere key={key} there={of.there} name={of.name} to={of.to} />;
    case "item":
      return <ToItem key={key} number={of.number}>{of.text}</ToItem>;
  }
}

/** "work item 12", when the board has it: by the number it has now, else by one it had. */
function ToItem({ number, children }: { number: number; children: string }) {
  const { store } = useTeam();
  const open = useOpenItem();
  const items = store.shown!.items;
  const item = items.find((item) => item.number === number) ?? items.find((item) => item.former_numbers?.includes(number));
  if (!item) return children;
  const go = (event: MouseEvent) => open.click(event, item.id);
  return <a href={open.address(item.id)} title={item.title} onClick={go}>{children}</a>;
}
