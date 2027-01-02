// What was said of something and what happened to it, in the order of time, and the box for the next word.

import { Fragment, useId, useLayoutEffect, useMemo, useRef, useState, type FormEvent, type ReactNode, type RefObject } from "react";
import { textOf } from "../core/decided.ts";
import { canAsk } from "../core/decisions.ts";
import { cameWith, inTool, isEcho, isNobodys, isTheTools, startInTool } from "../core/elsewhere.ts";
import { numberSaid, wordsThere } from "../core/in-step.ts";
import { fieldAt, fieldIn, nameOfText } from "../core/texts.ts";
import { isOfEntry, THERE, type EntrySought } from "../core/timeline.ts";
import { Decision, isDrawn } from "./decision.tsx";
import type { Comment, Event, Texts } from "../shapes.ts";
import { atOf, isSend, type At } from "./dialog.tsx";
import { useChoice, useDraft, type ForWhom } from "./drafts.ts";
import { Invites } from "./elsewhere.tsx";
import { Grows } from "./grows.tsx";
import { nameIn, type Added } from "../core/files.ts";
import { PutBack, useWithComment } from "./files.tsx";
import { Icon } from "./icons.tsx";
import { ByBrigade, called, Who, whose, Writer } from "./looks.tsx";
import { Marks } from "./marks.tsx";
import { PutAwayButton, useNotesAway, waitingKey } from "./notes.tsx";
import { useShown, When } from "./team.tsx";
import { reached } from "./waiting.tsx";
import { show, useUi } from "./ui.tsx";

type Told = { comment: Comment; event?: undefined } | { event: Event; comment?: undefined };
/** A comment, or what happened between two of them. */
type Part = { comment: Comment; events?: undefined } | { events: Event[]; comment?: undefined };
/** This many changes in a row are all shown. Of more, the last one is, so that what people wrote stands near what they write. */
const IN_A_ROW = 2;

/** What somebody pressed elsewhere on the page, a decision by its version, a comment itself or an entry of the history, and what had the focus then. */
export interface Sought {
  version?: string;
  comment?: Comment;
  entry?: Omit<EntrySought, "item">;
  from: Element | null;
}
const isSought = (one: Comment, { version, comment, entry }: Sought): boolean => (comment ? one === comment : entry ? isOfEntry(one, entry) : one.decision?.version === version);

/** The comments, with what else happened between them. `on` is what they are of, `isAsked` whether its questions to whoever reads are open there already, `hasNotes` whether a comment there can be for somebody, and `had` how many texts each field has had. */
export function Story({ on, comments, history, had, isAsked, hasNotes, sought, found }: { on: string; comments: readonly Comment[]; history: readonly Event[]; had: Texts["had"]; isAsked?: boolean; hasNotes?: boolean; sought?: Sought; found?: () => void }) {
  const shown = useShown();
  const away = useNotesAway();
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
  // A comment that came with a change is what is gone to, and the change alone where there is none.
  const event = sought?.entry && !comments.some((one) => isSought(one, sought)) ? sought.entry : undefined;
  const short = !everything && parts.length > 40;
  const seen = short ? parts.slice(-30) : parts;
  const list = useRef<HTMLOListElement>(null);
  // It gets the focus once it is there, unless whoever pressed has gone on to something else meanwhile.
  useLayoutEffect(() => {
    if (!sought) return;
    if (document.activeElement !== sought.from) return found?.();
    const at = list.current!.querySelector<HTMLElement>("[data-sought]");
    // A comment may be longer than the panel, so it is read from its first line.
    const isLong = !!sought.comment || (!!sought.entry && !event);
    if (at && isLong) at.scrollIntoView({ block: "start" });
    if (at) at.focus({ preventScroll: isLong }), show(at), found?.();
    else if (short && (comments.some((one) => isSought(one, sought)) || (event && history.some((one) => isOfEntry(one, event))))) setEverything(true);
    // It was read anew just now, and is another object: whoever pressed can press again.
    else if (sought.comment) found?.();
  }, [sought, found, comments, history, short]);
  const before = parts.slice(0, parts.length - seen.length).reduce((sum, { events }) => sum + (events?.length ?? 1), 0);
  // The first that a session wrote says what a session is.
  const first = seen.flatMap(({ comment, events }): (Comment | Event)[] => comment ? [comment] : (events!.length > IN_A_ROW ? events!.slice(-1) : events!)).find(({ session }) => session);
  const byOf = (one: Comment | Event) => <><Who shown={shown} name={one.by} id={one.by_id} theirs={one.theirs} />{one.session && <span className="quiet"> in {one === first && "the coding session "}{one.session}</span>}</>;
  const forOf = ({ for_id, for: label }: Comment) => <span className="quiet"> for {for_id === shown.you ? "you" : <Who shown={shown} name={label} id={for_id} isPlain none="somebody" />}</span>;
  return (
    <>
      {short && <button type="button" onClick={() => setEverything(true)}>Show the {before} before these</button>}
      <ol className="story" ref={list}>
        {seen.map(({ comment, events }, at) => {
          if (!comment) return <Changes key={parts.length - seen.length + at} events={events} byOf={byOf} on={on} had={had} {...(event && { sought: event })} />;
          const isFor = !!hasNotes && !!(comment.for || comment.for_id);
          const note = isFor ? waitingKey(on, comment, shown.you, away) : undefined;
          return (
          <li key={parts.length - seen.length + at} className="comment" tabIndex={-1} data-version={comment.decision?.version} data-sought={(sought && isSought(comment, sought)) || undefined} data-note={note}>
            {isDrawn(comment) ? <Decision one={comment} all={comments} on={on} isFirst={comment === first} {...(isAsked && { isAsked })} /> : (
              <>
                <div className="by"><Writer shown={shown} name={comment.by} id={comment.by_id} theirs={comment.theirs} /><span>{byOf(comment)}{isFor && forOf(comment)}</span> <span className="quiet"><When at={comment.at} />{comment.changed_at && !comment.theirs?.deleted && <>, changed <When at={comment.changed_at} /></>}</span>{note && <PutAwayButton note={note} className="plain put-away" what={comment.by_id === shown.you ? "your note" : `the note of ${called(shown, comment.by) ?? "somebody"}`} />}</div>
                {comment.theirs?.deleted
                  ? <p className="quiet">Deleted {inTool(comment.theirs.tool)}{comment.theirs.tool === "jira" && ", or only some may read it there"}{comment.changed_at && <>, <When at={comment.changed_at} /></>}.</p>
                  : <Marks text={textOf(comment, comments, (name, id) => whose(shown, name, id)!)} level={3} />}
              </>
            )}
          </li>
          );
        })}
      </ol>
    </>
  );
}

/** What happened between two comments: all of it, or the last with a word of how many came before. */
function Changes({ events, byOf, on, had, sought }: { events: Event[]; byOf: (event: Event) => ReactNode; on: string; had: Texts["had"]; sought?: Omit<EntrySought, "item"> }) {
  const [wide, setWide] = useState(false);
  const folds = events.length > IN_A_ROW;
  const isHere = (one: Event) => !!sought && isOfEntry(one, sought);
  if (folds && !wide && events.slice(0, -1).some(isHere)) setWide(true);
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
        <li key={at} className="event" {...(isHere(event) && { "data-sought": true })} tabIndex={-1}>{numberSaid(event) ? <ByBrigade did={numberSaid(event)!} /> : <>{!isNobodys(event) && <>{event.theirs && (isEcho(event) || isTheTools(event)) ? <b className="who-says">{startInTool(event.theirs.tool)}</b> : byOf(event)}: </>}<What {...event} on={on} had={had} /></>} <span className="quiet">{isNobodys(event) && "· "}<When at={event.at} /></span><PutBack of={event.files} at={event.at} /></li>
      ))}
    </>
  );
}

/** What a change did. The words that say it wrote a text, or settled which one stands, lead to that text among those there were. */
function What({ what, at, by, theirs, on, had = {} }: Pick<Event, "what" | "at" | "by" | "theirs"> & { on: string; had: Texts["had"] }) {
  const ui = useUi();
  // The name before it says already where that was.
  const isOwn = isNobodys({ what, ...(theirs && { theirs }) });
  const all = (theirs && !isOwn ? wordsThere(what, theirs, by) : isOwn ? `${what[0]!.toUpperCase()}${what.slice(1)}` : what).split("; ");
  return all.map((words, nth) => {
    const field = fieldIn(on, words);
    // Both lead to one window, and one of them is enough.
    const isSettledToo = !words.endsWith(" settled") && all.some((other) => other.endsWith(" settled") && fieldIn(on, other) === field);
    const isOne = !field || isSettledToo || !had[fieldAt(on, field)];
    return (
      <Fragment key={nth}>
        {nth > 0 && "; "}
        {isOne ? words : <button type="button" className="quiet-link how-much" aria-haspopup="dialog" title={`Every ${nameOfText(on, field)} it has had`} onClick={() => ui.setOver({ is: "texts", id: on, field, when: at })}>{words}</button>}
      </Fragment>
    );
  });
}

/** The box for a comment on `on`, and the way to write down what was decided there. `isForSomebody`: a comment there can be for one person. `files`: the work item whose files can go with it. */
export function Write({ on, label = "Comment", draft, most, box, isForSomebody, files: takes, send: sent }: { on: string; label?: string; draft: string; most: number | undefined; box?: RefObject<HTMLTextAreaElement | null>; isForSomebody?: boolean; files?: string; send: (text: string, person?: string, files?: Added[]) => void }) {
  const [text, setText] = useDraft(draft);
  const [choice, choose] = useChoice<ForWhom>(draft);
  const ui = useUi();
  const shown = useShown();
  const { files, isComing, stands } = useWithComment(takes);
  const names = files.map((file) => `\n\n${nameIn(file)}`).join("");
  const isEmpty = !text?.trim() && names === "";
  const form = useRef<HTMLFormElement>(null);
  const says = useId();
  const person = isForSomebody ? reached(shown, choice?.person) : undefined;
  const isYou = person?.id === shown.you;
  const name = person && called(shown, person.name);
  // With the page that shows the choice, and not after it: what had the focus is gone by then, and the next letter would be a key of the page's.
  const toText = useRef(false);
  useLayoutEffect(() => {
    if (!toText.current) return;
    toText.current = false;
    form.current?.querySelector("textarea")?.focus();
  });
  const ask = (at?: At) => ui.setOver({
    is: "for", id: on, at, person: person?.id,
    pick: (person) => {
      toText.current = true;
      choose({ ...choice, person });
      // The letter that opened it is no word of the comment.
      if (form.current?.querySelector("textarea")?.value === "@") setText(undefined);
    },
  });
  const write = (next: string) => {
    setText(next);
    if (isForSomebody && next === "@" && !text) ask(atOf({ currentTarget: form.current!.querySelector("textarea")! }));
  };
  const send = (event?: FormEvent) => {
    event?.preventDefault();
    if (isEmpty || isComing) return;
    sent(`${text?.trim() ?? ""}${names}`.trim(), person?.id, files.length > 0 ? files : undefined);
    setText(undefined);
    choose(undefined);
  };
  return (
    <form
      ref={form}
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
      <label><span className="said">{label}</span><Grows {...(box && { box })} rows={2} placeholder="Comment" maxLength={most && most - names.length} value={text ?? ""} set={write} aria-describedby={person ? says : undefined} /></label>
      {stands}
      {person && (
        <div className="for-whom">
          <span className="pill">
            <span className="kind"><Icon is="mine" />For</span>
            <button type="button" aria-haspopup="dialog" onClick={(event) => ask(atOf(event))}><span className="said">For </span><b>{isYou ? "yourself" : name}</b></button>
            <button type="button" aria-label={`Not for ${isYou ? "yourself" : name}`} onClick={() => (toText.current = true, choose(choice?.files && { files: choice.files }))}><Icon is="close" /></button>
          </span>
          <p id={says} className="quiet small">
            {cameWith(person) ? <>{name} is on {cameWith(person)} and not in the team. It waits for them until they are let in. <Invites who={person.id}>{`Invite ${name}`}</Invites></>
              : isYou ? "It stands on your own Home until you put it away. Nothing is sent. The whole team can read it." : `It stands on ${name}’s Home until they put it away or answer. It is not sent to Slack or mail. The whole team can read it.`}
          </p>
        </div>
      )}
      <div className="beside-write">
        {isForSomebody && !person && <button type="button" className="plain for" aria-haspopup="dialog" onClick={(event) => ask(atOf(event))}><Icon is="mine" />For…</button>}
        <button type="submit" disabled={isEmpty || isComing}>Comment</button>
      </div>
      <div className="of-decision">
        {canAsk(shown, on) && <button type="button" className="plain" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "ask", id: on })}><Icon is="asks" />Ask for a decision</button>}
        <button type="button" className="plain" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "decide", id: on })}><Icon is="check" />Write down a decision</button>
      </div>
    </form>
  );
}
