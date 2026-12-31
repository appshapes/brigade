// Two people wrote one text at the same time, and neither had the other's: the sign on that text, the window that settles it, and
// the one that shows every text there has been.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import { oneLine, placeOf } from "../core/acts.ts";
import { ask, sentence } from "../core/ask.ts";
import { onProject } from "../core/named.ts";
import { requirementOf } from "../core/project.ts";
import type { Shown, Store } from "../core/store.ts";
import { against, fieldAt, nameOfText, nameOfTexts, standingText, type Field, type Piece, type Standing } from "../core/texts.ts";
import type { HadText, Writer as Wrote } from "../shapes.ts";
import { Keys } from "./commands.tsx";
import { aboutOf, isYou } from "./decision.tsx";
import { Dialog, isSend } from "./dialog.tsx";
import { fromBoth, keep, useDraft, useDraftOf } from "./drafts.ts";
import { Grows } from "./grows.tsx";
import { keyOf } from "./keeping.ts";
import { called, Who, Writer } from "./looks.tsx";
import { isHeld, Question } from "./requirement.tsx";
import { read } from "./stores.ts";
import { useShown, useTeam, When } from "./team.tsx";
import { useUi } from "./ui.tsx";

type Limited = Standing & { most: number | undefined };

function textsOf(store: Store, shown: Shown, id: string, field: Field): Limited | undefined {
  const { project, requirement } = onProject(id) ?? {};
  const on = requirement ? requirementOf(shown.pages, id)?.one : project ? shown.pages.get(project) : store.whole(id);
  if (!on) return undefined;
  const { title, requirement_text, text, out_of_scope } = store.projectLimits ?? {};
  const most = !project ? shown.limits[field as "title"] : { title, description: requirement ? requirement_text : text, out_of_scope }[field];
  return { ...standingText(on, id, field), most };
}

function useTexts(id: string, field: Field): Limited | undefined {
  const { store } = useTeam();
  const shown = useShown();
  const whole = useSyncExternalStore(store.subscribe, () => (onProject(id) ? undefined : store.whole(id)));
  return useMemo(() => textsOf(store, shown, id, field), [store, shown, id, field, whole]);
}

const COUNT = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
const begun = (words: string): string => words[0]!.toUpperCase() + words.slice(1);

/** The sign: it stands right at the text that it is about. */
export function TwoTexts({ id, field }: { id: string; field: Field }) {
  const texts = useTexts(id, field);
  const shown = useShown();
  const ui = useUi();
  const { store } = useTeam();
  const mine = useDraftOf(fromBoth(keyOf(store, id, field)));
  const see = () => ui.setOver({ is: "beside", id, field });
  if (texts && !texts.beside.length && mine?.text.trim()) return (
    <Question words={<><b>What you wrote from several {nameOfTexts(id, field)} is not on the board.</b> They were settled meanwhile.</>}>
      <button type="button" aria-haspopup="dialog" onClick={see}>See what you wrote</button>
    </Question>
  );
  if (!texts?.beside.length) return null;
  const { beside } = texts;
  const all = beside.length === 1 ? "both" : `all ${COUNT[beside.length + 1]}`;
  const kind = field === "out_of_scope" ? "text" : nameOfText(id, field);
  const who = [...new Set(beside.map(({ by, by_id, theirs }) => (isYou(shown, by_id) ? "You" : (called(shown, by, theirs) ?? "Somebody"))))];
  return (
    <Question words={<><b>{who.length > 1 ? `${who.slice(0, -1).join(", ")} and ${who.at(-1)}` : who[0]} wrote {beside.length === 1 ? `another ${kind}` : `other ${kind}s`} at the same time.</b> {begun(all)} are kept until somebody says which one stands.</>}>
      <button type="button" aria-haspopup="dialog" onClick={see}>See {all}<span className="said"> {nameOfTexts(id, field)}</span></button>
    </Question>
  );
}

const Differs = ({ pieces }: { pieces: Piece[] }) => pieces.map(({ text, isOwn }, at) => (isOwn && text.trim() ? <ins key={at}>{text}</ins> : text));

/** One of several texts: whose it is and since when, what can be done with it, and its words, with those underlined that `other` does not have. */
function One({ name, text, other, by, end, children }: { name: string; text: string; other: string | undefined; by: Wrote | undefined; end?: ReactNode; children?: ReactNode }) {
  const shown = useShown();
  const pieces = useMemo(() => (other === undefined ? [{ text, isOwn: false }] : against(text, other)), [text, other]);
  return (
    <section tabIndex={-1} aria-label={by ? `The ${name} of ${called(shown, by.by, by.theirs) ?? "somebody"}` : `The ${name} on the board`}>
      <header>
        {by && <Writer shown={shown} name={by.by} id={by.by_id} theirs={by.theirs} />}
        <span className="change">
          {by ? <span><Who shown={shown} name={by.by} id={by.by_id} theirs={by.theirs} isWhole />{by.session && <span className="quiet"> in the coding session {by.session}</span>}</span> : <b>{end}</b>}
          {by && <span className="quiet small"><When at={by.at} />{end}</span>}
        </span>
        {children}
      </header>
      <div className="the-text">{text ? <Differs pieces={pieces} /> : <span className="quiet">Nothing is written here.</span>}</div>
    </section>
  );
}

/** The next key is somebody's again, when the button that opened a window went with what the window did. */
function toWhatItIsOf(id: string): void {
  const { project, requirement } = onProject(id) ?? {};
  const to = document.querySelector<HTMLElement>(requirement ? `[data-requirement="${CSS.escape(id)}"]` : project ? ".of-project" : ".beside");
  requestAnimationFrame(() => (!document.activeElement || document.activeElement === document.body) && to?.focus({ preventScroll: true }));
}

type Opened = { id: string; field: Field; close: () => void };

/** All that stand, one beside the other, and what settles it: one of them is kept, or one is written from them. */
export function BesideDialog({ id: asked, field, close }: Opened) {
  const { store, act } = useTeam();
  const shown = useShown();
  const id = store.now(asked);
  const texts = useTexts(id, field);
  const key = fromBoth(keyOf(store, id, field));
  const begunOn = useDraftOf(key)?.of;
  // Those that somebody has had before them here: one that comes while they choose or write is settled by nobody unseen.
  const [had = texts?.versions, setHad] = useState(begunOn === undefined ? texts?.versions : begunOn.split(" "));
  const [draft, setDraft] = useDraft(key, had?.join(" "));
  const [isWriting, write] = useState(draft !== undefined);
  const list = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  // Its name comes with it, at the top when the whole of it has no room.
  useEffect(() => {
    const field = isWriting && box.current?.closest("label");
    if (field) field.scrollIntoView({ block: field.offsetHeight > field.closest(".scrolls")!.clientHeight ? "start" : "nearest" });
  }, [isWriting, texts?.versions.length]);
  // What says so is at the top, and the box that had the focus is gone.
  const isOver = texts?.beside.length === 0;
  useEffect(() => {
    const scrolls = isOver && list.current?.closest<HTMLElement>(".scrolls");
    if (!scrolls) return;
    scrolls.scrollTop = 0;
    if (!document.activeElement?.closest("dialog button")) scrolls.focus();
  }, [isOver]);
  if (!texts) return null;
  const { is, writer, beside, versions } = texts;
  const [several, name, names] = [beside.length > 1, nameOfText(id, field), nameOfTexts(id, field)];
  const count = begun(several ? COUNT[beside.length + 1]! : "two");
  const one = onProject(id)?.requirement ? requirementOf(shown.pages, id)?.one : undefined;
  const letGo = () => {
    setDraft(undefined);
    read.settling(store, id, field);
  };
  const settle = (text: string, how?: { draft: string }) => {
    close();
    toWhatItIsOf(id);
    letGo();
    act({ do: "edit", id, [field]: { was: is, is: text, settles: versions }, ...(one && isHeld(one) && { wording: true as const }) }, how);
  };
  const own = draft ?? is;
  const mine = draft?.trim() ? draft : undefined;
  const made = field === "title" ? oneLine(own) : own.trim();
  const isSettled = beside.length === 0;
  const come = isSettled ? [] : versions.flatMap((version, at) => (had!.includes(version) ? [] : [at]));
  const look = () => {
    setHad(versions);
    if (draft !== undefined) {
      setDraft(undefined);
      keep([{ key, text: draft, of: versions.join(" ") }]);
    }
    const to = list.current!.children[come[0]!] as HTMLElement;
    to.scrollIntoView({ block: "start" });
    to.focus({ preventScroll: true });
  };
  const send = (event: FormEvent | KeyboardEvent) => {
    event.preventDefault();
    if (come.length) look();
    else if (isWriting && made && !isSettled) settle(made, { draft: fromBoth(field) });
  };
  // One way at a time: what somebody has written here does not go with another button.
  const keeps = (text: string, by: Wrote | undefined) => !isWriting && <button type="button" aria-label={`Keep the ${name} of ${called(shown, by?.by, by?.theirs) ?? "somebody"}`} disabled={come.length > 0} onClick={() => settle(text)}>Keep this one</button>;
  const goes = isWriting ? "These leave the board. They can still be read in the history." : several ? "The others leave the board. They can still be read in the history." : "The other one leaves the board. It can still be read in the history.";
  return (
    <Dialog label={`${count} ${names}`} close={close} wide>
      <form className="in-parts" onSubmit={send} onKeyDown={(event) => isSend(event) && send(event)}>
        <div className="scrolls" tabIndex={-1} data-first>
          <p className="quiet">{aboutOf(shown, id)}</p>
          <h2>{isSettled ? begun(name) : `${count} ${names}, written at the same time`}</h2>
          <p className="quiet">{isSettled ? (mine === undefined ? "It is settled meanwhile. This is the text that stands." : "It is settled meanwhile, and what you wrote is not on the board. What differs is underlined.") : several ? "Nobody who wrote one had the others yet. What differs from the one on the board is underlined." : "Neither writer had the other’s yet. What differs is underlined."}</p>
          <div className="all-texts" ref={list}>
            <One name={name} text={is} other={isSettled ? mine : several ? undefined : beside[0]!.text} by={writer} end={writer ? ", on the board" : "On the board"}>{!isSettled && keeps(is, writer)}</One>
            {beside.map((one) => <One key={one.version} name={name} text={one.text} other={is} by={one}>{keeps(one.text, one)}</One>)}
            {isSettled && mine !== undefined && (
              <section aria-label="What you wrote">
                <header><b className="change">What you wrote</b><Copy text={mine} /></header>
                <div className="the-text"><Differs pieces={against(mine, is)} /></div>
              </section>
            )}
          </div>
          {isWriting && !isSettled && (
            <label className="its-field">
              <b>One from {several ? "all" : "both"}</b>
              <Grows box={box} autoFocus value={own} set={(text) => setDraft(field === "title" ? text.replace(/\n/g, " ") : text)} maxLength={texts.most} />
            </label>
          )}
          {!isSettled && one && isHeld(one) && <p className="quiet small">{one.label} is said to {one.reads === "holds" ? "hold" : "hold in part"}, and that stays. If the text you keep asks for something else, say anew how true it is.</p>}
        </div>
        <footer>
          <span className={come.length ? "small" : "quiet small"} role="status">{come.length ? `${begun(COUNT[come.length] ?? "some")} more came while you had this open.` : !isSettled && goes}</span>
          {(isSettled ? mine !== undefined : isWriting) && <button type="button" className="plain" onClick={() => (letGo(), isSettled ? close() : (write(false), list.current!.closest<HTMLElement>(".scrolls")!.focus()))}>{draft === undefined ? "Do not write one" : "Let go of what I wrote"}</button>}
          {isSettled ? <button key="close" type="button" onClick={close}>Close</button>
            : come.length ? <button key="look" type="button" className="first" onClick={look}>Show {come.length > 1 ? "them" : "it"}</button>
            : isWriting ? <button key="use" type="submit" className="first" disabled={!made}>Use this one <Keys keys="mod+Enter" /></button>
            : <button key="write" type="button" onClick={() => write(true)}>Write one from {several ? "all of them" : "both"}</button>}
        </footer>
      </form>
    </Dialog>
  );
}

/** Every text there has been, the latest first. `when`: what the line of the history says that led here happened then. */
export function EarlierTexts({ id: asked, field, when, close }: Opened & { when?: string | undefined }) {
  const { store } = useTeam();
  const shown = useShown();
  const id = store.now(asked);
  const [{ texts, more }, setTexts] = useState<{ texts: HadText[]; more: number }>({ texts: [], more: -1 });
  const [failed, setFailed] = useState<string>();
  // Each time it is asked anew, also for the same: `before` for those before that one, and without it from the latest on.
  const [from, setFrom] = useState<{ before?: string }>({});
  // What stands is another once somebody settled or wrote, this page's own act included, which may be on its way still.
  const stands = useTexts(id, field)?.versions.join(" ");
  const stood = useRef(stands);
  useEffect(() => {
    if (stood.current !== stands) setFrom({});
    stood.current = stands;
  }, [stands]);
  const [isReading, setReading] = useState(true);
  const count = useRef(0);
  count.current = texts.length;
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let isGone = false;
    const reads = async () => {
      let { before } = from;
      const least = before ? 0 : count.current;
      const read: HadText[] = [];
      for (;;) {
        const { texts, more } = await ask("texts", { team_ref: store.team_ref, in: placeOf(id) as `items/${string}`, field: fieldAt(id, field), ...(before && { before }) });
        if (isGone) return;
        read.push(...texts);
        // As many as were there: who reads far back stays where they are.
        if (more === 0 || read.length >= least) return setTexts((had) => ({ texts: [...(from.before ? had.texts : []), ...read], more }));
        before = texts.at(-1)!.version;
      }
    };
    setFailed(undefined);
    setReading(true);
    reads().catch((error) => !isGone && setFailed(sentence(error))).finally(() => !isGone && setReading(false));
    return () => void (isGone = true);
  }, [store, id, field, from]);
  // The one that was written or kept then, or else the one that stood then.
  const then = when === undefined ? 0 : Date.parse(when);
  const exact = texts.findIndex(({ at, kept }) => Date.parse(at) === then || (kept && Date.parse(kept.at) === then));
  const found = when === undefined ? 0 : exact >= 0 ? exact : texts.findIndex(({ at, kept }) => Date.parse(kept?.at ?? at) <= then);
  // What each brought is told by the text its writer had, and by the one before it where nobody knows which that was.
  const had = texts.map(({ over }, at) => (over === "" ? "" : over ? texts.find(({ version }) => version === over)?.text : texts[at + 1]?.text));
  const unknown = more > 0 ? had.indexOf(undefined) : -1;
  const seen = unknown < 0 ? texts : texts.slice(0, unknown);
  const isThere = found >= 0 && found < seen.length;
  // One reading at a time: those before the last are asked for once it is known which that is. One that failed is made again.
  const readOn = () => !isReading && setFrom(failed ? { ...from } : { before: texts.at(-1)!.version });
  useEffect(() => {
    if (!isThere && more > 0 && !failed) readOn();
  }, [isThere, more, isReading]);
  const led = useRef(false);
  useLayoutEffect(() => {
    if (!isThere || led.current) return;
    led.current = true;
    if (found > 0) list.current!.children[found]!.scrollIntoView({ block: "start" });
  }, [isThere, found]);
  const name = nameOfText(id, field);
  const label = `Every ${name} it has had`;
  return (
    <Dialog label={label} close={() => (close(), toWhatItIsOf(id))}>
      <div className="in-parts">
        <div className="scrolls" tabIndex={-1} data-first>
          <p className="quiet">{aboutOf(shown, id)}</p>
          <h2>{label}</h2>
          <p className="quiet">What each one brought is underlined.</p>
          {failed && <p role="alert">{failed}</p>}
          {more < 0 && !failed && <p className="quiet" role="status">Reading them…</p>}
          <div className="all-texts one-by-one" ref={list}>
            {seen.map((one, at) => (
              <One key={one.version} name={name} text={one.text} other={had[at]} by={one} end={<>{one.kept && <>, kept by <Who shown={shown} name={one.kept.by} id={one.kept.by_id} isWhole /></>}{at === 0 ? ", on the board" : one.is_beside ? ", not settled yet" : one.not_kept && ", not kept"}</>}><Copy text={one.text} /></One>
            ))}
          </div>
          {more < 0 && failed && <button type="button" onClick={readOn}>Try again</button>}
          {more > 0 && <button type="button" aria-disabled={isReading} onClick={readOn}>Show the {more + texts.length - seen.length} before these</button>}
        </div>
        <footer><span className="space" /><button type="button" onClick={() => (close(), toWhatItIsOf(id))}>Close</button></footer>
      </div>
    </Dialog>
  );
}

export function Copy({ text }: { text: string }) {
  const [did, setDid] = useState<{ text: string; is: "copied" | "refused" }>();
  if (!text) return null;
  // Of another text that stands here since, neither is true.
  const is = did?.text === text ? did.is : undefined;
  const copy = () => navigator.clipboard.writeText(text).then(() => setDid({ text, is: "copied" }), () => setDid({ text, is: "refused" }));
  return <button type="button" title={is === "refused" ? "The browser did not let it be copied. Select it, and copy it yourself." : undefined} onClick={copy}><span aria-live="polite">{is === "copied" ? "Copied" : is === "refused" ? "Not copied" : "Copy"}</span></button>;
}
