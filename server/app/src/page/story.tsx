// What was said of something and what happened to it, in the order of time, and the box for the next word.

import { useLayoutEffect, useMemo, useRef, useState, type FormEvent, type ReactNode, type RefObject } from "react";
import { textOf } from "../core/decided.ts";
import { Decision, isDrawn } from "./decision.tsx";
import type { Comment, Event } from "../shapes.ts";
import { isSend } from "./dialog.tsx";
import { useDraft } from "./drafts.ts";
import { Grows } from "./grows.tsx";
import { Icon } from "./icons.tsx";
import { called, Face } from "./looks.tsx";
import { Marks } from "./marks.tsx";
import { useShown, When } from "./team.tsx";
import { useUi } from "./ui.tsx";

type Told = { comment: Comment; event?: undefined } | { event: Event; comment?: undefined };
/** A comment, or what happened between two of them. */
type Part = { comment: Comment; events?: undefined } | { events: Event[]; comment?: undefined };
/** This many changes in a row are all shown. Of more, the last one is, so that what people wrote stands near what they write. */
const IN_A_ROW = 2;
/** What a comment that is there says itself. */
const THERE: ReadonlySet<string> = new Set([
  "commented", "asked for a decision", "answered a question", "withdrew a question", "ended a question that nobody answered", "ended a question that is needed no longer", "took back a decision", "wrote down a decision",
]);

/** The version of a decision that somebody pressed elsewhere on the page, and what had the focus then. */
export interface Sought {
  version: string;
  from: Element | null;
}

/** The comments, with what else happened between them. `on` is what they are of, and `isAsked` whether its questions to whoever reads are open there already. */
export function Story({ on, comments, history, isAsked, sought, found }: { on: string; comments: readonly Comment[]; history: readonly Event[]; isAsked?: boolean; sought?: Sought; found?: () => void }) {
  const shown = useShown();
  const [everything, setEverything] = useState(false);
  const all = useMemo(() => {
    // A comment is there itself, so the history need not say that there was one.
    const events = history.flatMap((event): Told[] => {
      const what = event.what.split("; ").filter((what) => !THERE.has(what)).join("; ");
      return what ? [{ event: { ...event, what } }] : [];
    });
    const at = ({ comment, event }: Told) => (comment ?? event)!.at;
    return [...events, ...comments.map((comment): Told => ({ comment }))].sort((a, b) => (at(a) < at(b) ? -1 : at(a) > at(b) ? 1 : 0));
  }, [comments, history]);
  const parts = useMemo(() => {
    const parts: Part[] = [];
    for (const { comment, event } of all) {
      const last = parts.at(-1);
      if (comment) parts.push({ comment });
      else if (last?.events) last.events.push(event);
      else parts.push({ events: [event] });
    }
    return parts;
  }, [all]);
  const short = !everything && parts.length > 40;
  const seen = short ? parts.slice(-30) : parts;
  const list = useRef<HTMLOListElement>(null);
  // It gets the focus once it is there, unless whoever pressed has gone on to something else meanwhile.
  useLayoutEffect(() => {
    if (!sought) return;
    if (document.activeElement !== sought.from) return found?.();
    const at = list.current!.querySelector<HTMLElement>(`[data-version="${CSS.escape(sought.version)}"]`);
    if (at) at.focus(), found?.();
    else if (short && comments.some(({ decision }) => decision?.version === sought.version)) setEverything(true);
  }, [sought, found, comments, short]);
  const before = parts.slice(0, parts.length - seen.length).reduce((sum, { events }) => sum + (events?.length ?? 1), 0);
  // The first that a session wrote says what a session is.
  const first = seen.flatMap(({ comment, events }): (Comment | Event)[] => comment ? [comment] : (events!.length > IN_A_ROW ? events!.slice(-1) : events!)).find(({ session }) => session);
  const byOf = (one: Comment | Event) => <><b>{called(shown, one.by) ?? "Somebody"}</b>{one.session && <span className="quiet"> in {one === first && "the coding session "}{one.session}</span>}</>;
  return (
    <>
      {short && <button type="button" onClick={() => setEverything(true)}>Show the {before} before these</button>}
      <ol className="story" ref={list}>
        {seen.map(({ comment, events }, at) => comment ? (
          <li key={parts.length - seen.length + at} className="comment" tabIndex={-1} data-version={comment.decision?.version}>
            {isDrawn(comment) ? <Decision one={comment} all={comments} on={on} isFirst={comment === first} {...(isAsked && { isAsked })} /> : (
              <>
                <p className="by"><Face name={comment.by} />{byOf(comment)} <span className="quiet"><When at={comment.at} /></span></p>
                <Marks text={textOf(comment, comments)} level={3} />
              </>
            )}
          </li>
        ) : <Changes key={parts.length - seen.length + at} events={events} byOf={byOf} />)}
      </ol>
    </>
  );
}

/** What happened between two comments: all of it, or the last with a word of how many came before. */
function Changes({ events, byOf }: { events: Event[]; byOf: (event: Event) => ReactNode }) {
  const [wide, setWide] = useState(false);
  const folds = events.length > IN_A_ROW;
  const more = events.length - 1;
  return (
    <>
      {folds && (
        <li className="event">
          <button type="button" className="plain" aria-expanded={wide} onClick={() => setWide(!wide)}><Icon is="next" />{wide ? "Fold these changes" : `${more} changes before this one`}</button>
          {!wide && <span className="quiet"> the first <When at={events[0]!.at} /></span>}
        </li>
      )}
      {(folds && !wide ? events.slice(-1) : events).map((event, at) => (
        <li key={at} className="event">{byOf(event)}: {event.what} <span className="quiet"><When at={event.at} /></span></li>
      ))}
    </>
  );
}

/** The box for a comment on `on`, and the way to write down what was decided there. */
export function Write({ on, label = "Comment", draft, most, box, send: sent }: { on: string; label?: string; draft: string; most: number | undefined; box?: RefObject<HTMLTextAreaElement | null>; send: (text: string) => void }) {
  const [text, setText] = useDraft(draft);
  const ui = useUi();
  const send = (event?: FormEvent) => {
    event?.preventDefault();
    if (!text?.trim()) return;
    sent(text.trim());
    setText(undefined);
  };
  return (
    <form
      className="write"
      onSubmit={send}
      onKeyDown={(event) => {
        if (isSend(event)) send(event);
        else if (event.key === "Escape") {
          event.preventDefault();
          (event.target as HTMLElement).closest<HTMLElement>(".beside, [data-texts]")?.focus();
        }
      }}
    >
      <label><span className="said">{label}</span><Grows {...(box && { box })} rows={2} placeholder="Comment" maxLength={most} value={text ?? ""} set={setText} /></label>
      <div className="beside-write">
        <button type="button" className="plain" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "decide", id: on })}><Icon is="check" />Write down a decision</button>
        <button type="submit" disabled={!text?.trim()}>Comment</button>
      </div>
    </form>
  );
}
