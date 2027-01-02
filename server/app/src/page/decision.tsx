// A question and what was decided: how one is drawn wherever it stands, the form that answers one, and the one that writes a decision
// down. A question that asks whoever reads is answered where it stands, above the description, and everywhere else in a dialog.

import { useEffect, useId, useLayoutEffect, useRef, useState, useSyncExternalStore, type FormEvent, type KeyboardEvent, type ReactNode, type Ref, type RefObject } from "react";
import type { Comment, Decision as Said, DecisionOption, Wait } from "../shapes.ts";
import { isSaidOf, type ActOn } from "../core/acts.ts";
import { byVersion, isDecision, isOpen, outcomeOf, settling, type Decided } from "../core/decisions.ts";
import { ofProject, onProject } from "../core/named.ts";
import { dayOf, labelOf, requirementOf } from "../core/project.ts";
import type { Shown } from "../core/store.ts";
import { isOnePerson, personNow } from "../core/view.ts";
import { useRefusedHere } from "./again.tsx";
import { Keys } from "./commands.tsx";
import { atOf, Dialog, focused, isSend, Pick, type At } from "./dialog.tsx";
import { draftOf, onDraft, putDraft, useChoice, useDraft } from "./drafts.ts";
import { nearOf, staysNear, takes, useStaysNear, useTaken, type Near, type Taken } from "./focus.ts";
import { Grows } from "./grows.tsx";
import { notAsked } from "./elsewhere.tsx";
import { Icon } from "./icons.tsx";
import { called, Face, numbered, signed, waitName, Who, Writer } from "./looks.tsx";
import { Marks } from "./marks.tsx";
import { answerKeys, askKeys, decideKeys, withdrawKey, type Answering, type Asking, type Deciding, type NextOf } from "./stores.ts";
import { useShown, useTeam, When } from "./team.tsx";
import { useUi, useWhere } from "./ui.tsx";
import { askable, askableOf, WhatFor, workFor } from "./waiting.tsx";

export const isYou = (shown: Shown, id: string | undefined): boolean => id !== undefined && personNow(shown, id) === shown.you;
/** Whether a question asks whoever reads. */
export const asksYou = (shown: Shown, one: Pick<Said, "of_id">): boolean => isYou(shown, one.of_id);

// How one is drawn

/** Who wrote it, in which session, and when. `isFirst`: nothing before it on the page has said what a session is. */
function By({ one, does, whom, isFirst = false }: { one: Comment; does: string; whom?: ReactNode; isFirst?: boolean | undefined }) {
  const shown = useShown();
  return (
    <p className="by">
      <Writer shown={shown} name={one.by} id={one.by_id} /><span><Who shown={shown} name={one.by} id={one.by_id} isWhole />{one.session && <span className="quiet"> in {isFirst && "the coding session "}{one.session}</span>} {does}{whom && <> {whom}</>}</span> <span className="quiet"><When at={one.at} /></span>
    </p>
  );
}

const today = (): string => {
  const now = new Date();
  return [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((part) => String(part).padStart(2, "0")).join("-");
};
/** The day that an answer is needed by, which is told louder once it has come. */
function Needed({ by }: { by: string | undefined }) {
  if (!by) return null;
  const now = today();
  return <p className={by <= now ? "needed is-due" : "needed"}>{by < now ? `An answer was needed by ${dayOf(by)}` : by === now ? "An answer is needed today" : `An answer is needed by ${dayOf(by)}`}</p>;
}

/** What is waited on now, in the words of a sentence. */
const waitsWords = (shown: Shown, next: Wait[]): string => next.map((wait) => waitName(shown, wait)).join("; ");

/** Whether who wrote it is whose word it is. What somebody else wrote down for them is told as theirs. */
function isOwnWord(shown: Shown, { by, by_id }: Comment, { given_by, given_by_id }: Said): boolean {
  return given_by === undefined || isOnePerson(shown, { name: given_by, id: given_by_id }, { name: by, id: by_id });
}

/** What was chosen, what was turned down and why, whose word it is and what comes next. */
function Outcome({ by, one, isOver }: { by: Comment; one: Said; isOver: boolean }) {
  const shown = useShown();
  const options = one.options ?? [];
  const isOwn = isOwnWord(shown, by, one);
  const row = (name: string, is: ReactNode, quiet = false) => <div><dt>{name}</dt><dd className={quiet ? "quiet" : undefined}>{is}</dd></div>;
  return (
    <>
      {options.length > 0 && (
        <ul className="became">
          {options.filter(({ chosen }) => chosen).map(({ text, why }) => <li key={text} className="is"><Icon is="check" /><span><b>{text}</b>{why && <span className="because">{why}</span>}</span></li>)}
          {options.filter(({ chosen }) => !chosen).map(({ text, why }) => <li key={text}><Icon is="close" /><span><span className="said">Turned down: </span>{text}{why && <span className="because">{why}</span>}</span></li>)}
        </ul>
      )}
      {one.answer && <blockquote><Marks text={one.answer} level={3} /></blockquote>}
      <dl className="after">
        {one.by_session ? row("Decided by", "the session itself; no person said it") : !isOwn && row("Decided by", <Who shown={shown} name={one.given_by} id={one.given_by_id} isWhole isPlain />)}
        {one.given && row("Decided on", dayOf(one.given))}
        {!!one.links?.length && row("See", one.links.map((link) => <Marks key={link} text={link} level={3} />))}
        {!isOver && row("Next", one.next?.length ? waitsWords(shown, one.next) : one.next ? "Nothing is waited on" : "Nobody said what is waited on", !one.next)}
      </dl>
    </>
  );
}

const OVER: Partial<Record<string, string>> = { replaced: "Something else was decided since", taken_back: "Taken back", settled: "Another answer took its place" };
const STANDS: Partial<Record<string, string>> = {
  withdrawn: "Withdrawn: it need not be answered", ended: "Closed without an answer", apart: "Two answers that are not alike: it is asked again",
};

/** Whether this is drawn, and not said in words: a question, an answer or a decision. */
export const isDrawn = (one: Comment): one is Decided => isDecision(one) && ["question", "answer", "decision"].includes(one.decision.kind);

/**
 * One question or decision among the comments. `all` are the comments it stands among, and `on` what they are of. `isAsked`: the
 * questions that ask whoever reads are open on the page already.
 */
export function Decision({ one, all, on, isAsked = false, isFirst }: { one: Decided; all: readonly Comment[]; on: string; isAsked?: boolean; isFirst?: boolean }) {
  const shown = useShown();
  const { store, act } = useTeam();
  const ui = useUi();
  const { decision } = one;
  const { version, kind, reads = "" } = decision;
  const isBegun = useIsBegun(answerKeys(store.team_ref, on, version));
  const isOwn = isYou(shown, one.by_id);
  if (kind === "question") {
    const waits = isOpen(decision);
    const words = STANDS[reads] ?? (waits ? `Waits for an answer${decision.by ? `, needed by ${dayOf(decision.by)}` : ""}` : settling(decision, all).length > 0 ? "Answered below" : "Answered");
    // What was begun stays in reach, whoever answered meanwhile.
    const can = (waits || isBegun) && !(isAsked && asksYou(shown, decision));
    return (
      <div className="decision">
        <By one={one} does="asked" whom={decision.of && <Who shown={shown} name={decision.of} id={decision.of_id} isWhole />} isFirst={isFirst} />
        <p className="the-question">{decision.question}</p>
        {waits && !(isAsked && asksYou(shown, decision)) && !!decision.options?.length && (
          <ul className="became">
            {decision.options.map(({ text, why, recommended }) => <li key={text} className="put"><i aria-hidden="true" /><span>{text}{recommended && <span className="advised">recommended</span>}{why && <span className="because">{why}</span>}</span></li>)}
          </ul>
        )}
        <div className={waits ? "stands waits" : "stands"}>
          <Icon is={waits ? "waits" : reads === "withdrawn" ? "back" : "check"} />{words}<span className="space" />
          {isOwn && reads === "open" && <button type="button" className="plain" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "withdraw", id: on, version, at: atOf(event) })}>Withdraw the question</button>}
          {can && <ToAnswer open={() => ui.setOver({ is: "answer", id: on, version })} took={(place) => takes({ on, version, place })}>{waits ? "Answer it" : "Go on with your answer"}</ToAnswer>}
        </div>
      </div>
    );
  }
  const over = OVER[reads];
  const to = byVersion(all, decision.to)?.decision;
  const canBack = (isOwn || isYou(shown, decision.given_by_id)) && (reads === "stands" || reads === "apart");
  return (
    <div className={over ? "decision over" : "decision"}>
      <By one={one} does={kind === "answer" ? "answered" : "decided"} isFirst={isFirst} />
      {over && <p className="stands no-more"><Icon is="back" />{over}</p>}
      {reads === "apart" && <p className="stands waits apart"><Icon is="waits" />Another {kind} is not like this one</p>}
      {decision.question ? <p className="the-question">{decision.question}</p> : to?.question && <p className="quiet to-it">{to.question}</p>}
      <Outcome by={one} one={decision} isOver={!!over || reads === "apart"} />
      {canBack && <div className="stands"><span className="space" /><button type="button" className="plain" onClick={({ currentTarget }) => (staysNear(nearOf(currentTarget)), act({ do: "take-back-decision", id: on, version }))}>Take it back</button></div>}
    </div>
  );
}

/** It goes when somebody else answers, and leaves the focus to the question. */
function ToAnswer({ open, took, children }: { open: () => void; took: (place: HTMLElement | null) => void; children: ReactNode }) {
  return <button ref={useStaysNear<HTMLButtonElement>(took)} type="button" className="plain" aria-haspopup="dialog" onClick={open}>{children}</button>;
}

// What it waits on once it is decided

const NEXT: [NextOf["is"], string][] = [["nothing", "Nothing"], ["person", "Somebody"], ["item", "A work item"]];

/** What was chosen, unless it is somebody who went since: then nothing is said, and it is asked again. */
const nextNow = (shown: Shown, next: NextOf | undefined): NextOf | undefined => (next?.wait && "member" in next.wait && !askable(shown, next.wait.member_id) ? undefined : next);

const waitsOn = (next: NextOf | undefined): Wait[] | undefined => next && (next.wait ? [next.wait] : []);

/** Says what is waited on now. It may be left unsaid, and whoever says it can take that off again. */
function Next({ next, set, pick }: { next: NextOf | undefined; set: (next: NextOf | undefined) => void; pick: (picking: Picking | undefined) => void }) {
  const shown = useShown();
  const id = useId();
  const wait = next?.wait;
  return (
    <div className="its-field">
      <span id={id}>What does it wait on now?</span>
      <div className="either" role="group" aria-labelledby={id}>
        {NEXT.map(([is, words]) => (
          <button
            key={is} type="button" className="plain" aria-pressed={next?.is === is} {...(is !== "nothing" && next?.is !== is && { "aria-haspopup": "dialog" as const })}
            onClick={(event) => (next?.is === is ? set(undefined) : is === "nothing" ? set({ is }) : pick({ is, at: atOf(event) }))}
          >{words}</button>
        ))}
      </div>
      {wait && next.is !== "nothing" && (
        <button type="button" className="waited" aria-haspopup="dialog" onClick={(event) => pick({ is: next.is as "person", at: atOf(event) })}>
          {"member" in wait ? <><Face name={wait.member} id={wait.member_id} />{called(shown, wait.member)} <span className="quiet">for: {wait.for}</span></> : waitName(shown, wait)}
        </button>
      )}
    </div>
  );
}

interface Picking {
  is: "person" | "item";
  at: At;
  /** Who was picked, once only what for is left to say. */
  person?: string;
}

/** Stands beside the form and not in it: what it sends is its own. */
function PickNext({ picking, pick, set, on }: { picking: Picking | undefined; pick: (picking: Picking | undefined) => void; set: (next: NextOf) => void; on: string }) {
  const shown = useShown();
  const ui = useUi();
  const [words, setWords] = useState("");
  // Who goes while it is said what for is waited on no more: it is asked again whom.
  const isAgain = picking?.person !== undefined && !askable(shown, picking.person);
  useEffect(() => {
    if (isAgain) pick({ is: picking!.is, at: picking!.at });
  }, [isAgain]);
  if (!picking) return null;
  const { is, at, person } = picking;
  const close = () => (setWords(""), pick(undefined));
  if (is === "item") {
    const under = shown.byId.get(on)?.roadmap;
    const options = workFor(shown, words, (one) => !!under && one.roadmap === under, (one) => one.id === on);
    return <Pick label="Which work item is waited on now?" hint="Wait on a work item…" at={at} close={close} words={setWords} options={options} pick={(item) => (set({ is, wait: { item } }), close())} />;
  }
  if (person === undefined) return <Pick key="who" label="Who is waited on now?" hint="Wait on somebody…" digits at={at} close={close} options={askableOf(shown)} under={notAsked(shown, () => (close(), ui.setOver(undefined)))} pick={(person) => pick({ is, at, person })} />;
  const who = askable(shown, person);
  return who && <WhatFor key="for" label={`What is waited for from ${person === shown.you ? "you" : called(shown, who.name)}`} at={at} close={close} send={(words) => set({ is, wait: { member: who.name, member_id: person, for: words } })} />;
}

// The answer

const hasText = (key: string): boolean => !!draftOf(key)?.text.trim();
/** Whether somebody began to answer it here and has not sent that. */
function useIsBegun({ is, own, why }: ReturnType<typeof answerKeys>): boolean {
  const [choice] = useChoice<Answering>(is);
  const isWritten = useSyncExternalStore(onDraft, () => hasText(own) || hasText(why));
  return isWritten || choice?.option !== undefined || !!choice?.next;
}

/** Who said it: a session that wrote it down for somebody did not. */
const giverOf = ({ by, by_id, decision }: Decided): { name: string | undefined; id: string | undefined } =>
  decision.by_session || decision.given_by === undefined ? { name: by, id: by_id } : { name: decision.given_by, id: decision.given_by_id };

/** Whose word it is and what they did, and who wrote it where that is somebody else. `isFirst`: nothing before it has said what a session is. */
function Giver({ one, does, isFirst, children }: { one: Decided; does: ReactNode; isFirst: boolean; children?: ReactNode }) {
  const shown = useShown();
  const isOwn = isOwnWord(shown, one, one.decision);
  const { name, id } = giverOf(one);
  return (
    <p className="by">
      <Writer shown={shown} name={name} id={id} /><span><Who shown={shown} name={name} id={id} isWhole /> {does}{!isOwn && <span className="quiet">, written by <Who shown={shown} name={one.by} id={one.by_id} isWhole isPlain none="somebody else" />{one.session && <> in {isFirst && "the coding session "}{one.session}</>}{children && ","}</span>}{children} <span className="quiet at"><When at={one.at} /></span></span>
    </p>
  );
}

/**
 * The answers that were given apart and are not alike, for whoever is to say which it is. `isGone`: some of them are decisions, and
 * the board takes no answer over those. `isBegun`: there is an answer that was not sent, because one of these came meanwhile.
 */
function Apart({ settled, isGone, isBegun, at }: { settled: Decided[]; isGone: boolean; isBegun: boolean; at?: Ref<HTMLDivElement> }) {
  const shown = useShown();
  const first = settled.find((one) => one.session && !isOwnWord(shown, one, one.decision));
  const [several, all] = settled.length === 2 ? ["two", "both"] : ["several", "all"];
  const hasOwn = settled.some(({ by_id, decision }) => isYou(shown, decision.given_by_id ?? by_id));
  return (
    <div ref={at} className="meanwhile" role="status" tabIndex={-1}>
      {isGone ? <p>What was decided since does not agree, and no answer takes the place of a decision. Take back the one that does not hold, or have a session write down one in their place.</p>
        : <p>It has {several} answers that are not alike. {hasOwn ? "Your next answer" : "Yours"} takes the place of {all}.</p>}
      {settled.map((one) => (
        <Giver
          key={one.decision.version} one={one} isFirst={one === first}
          does={one.decision.kind === "withdrawn" ? "withdrew it" : one.decision.kind === "ended" ? "closed it" : <>{one.decision.kind === "decision" ? "decided" : "answered"}: <b>{outcomeOf(one.decision)}</b></>}
        />
      ))}
      {isBegun && <p className="quiet">What you wrote is still here. {isGone ? "Copy what you need of it." : "Send it again if yours takes their place."}</p>}
    </div>
  );
}

/** What became of the question while somebody wrote their answer. What they wrote is there still. */
function Meanwhile({ question, settled, at }: { question: Decided; settled: Decided[]; at: Ref<HTMLDivElement> }) {
  const shown = useShown();
  const last = settled.at(-1);
  const kind = last?.decision.kind;
  if (kind === "decision" || (!last && question.decision.reads !== "withdrawn")) {
    return <div ref={at} className="meanwhile" role="status" tabIndex={-1}><p><b>Something else was decided meanwhile</b>{last && <>: {outcomeOf(last.decision)}</>}. Nothing can be answered here any more. What you wrote is still here: copy what you need of it.</p></div>;
  }
  const next = last?.decision.next;
  return (
    <div ref={at} className="meanwhile" role="status" tabIndex={-1}>
      {last && <Giver one={last} isFirst does={kind === "withdrawn" ? "withdrew it" : kind === "ended" ? "closed it" : "answered it"}> meanwhile</Giver>}
      {kind === "answer" && <p><b>{outcomeOf(last!.decision)}</b>{next && (next.length > 0 ? `, and it waits on ${waitsWords(shown, next)}` : ", and nothing is waited on")}.</p>}
      {kind === "withdrawn" && <p>{last!.decision.why}</p>}
      <p className="quiet">What you wrote is still here. Send it again if {kind === "answer" ? "yours takes its place" : "it is to be answered all the same"}.</p>
    </div>
  );
}

/** For so long after an answer was stopped no other is sent, in milliseconds: nobody has read anything by then. */
const A_LOOK = 600;

/** Answers a question: one of its options or words of one's own, why, and what is waited on now. */
function AnswerForm({ question, all, on, sent, opener }: { question: Decided; all: readonly Comment[]; on: string; sent?: () => void; opener?: Near | undefined }) {
  const { act, store } = useTeam();
  const shown = useShown();
  const { version, options = [] } = question.decision;
  const keys = answerKeys(store.team_ref, on, version);
  const isBegun = useIsBegun(keys);
  const [{ option, next: chosen, over: seen, isTold } = {}, choose] = useChoice<Answering>(keys.is);
  const next = nextNow(shown, chosen);
  const [own = "", setOwn] = useDraft(keys.own);
  const [why = "", setWhy] = useDraft(keys.why);
  const [picking, pick] = useState<Picking>();
  const [isStopped, stop] = useState(false);
  const stoppedAt = useRef(-Infinity);
  const form = useRef<HTMLFormElement>(null);
  const notice = useRef<HTMLDivElement>(null);
  const name = useId();
  const isOwn = option === "";
  const settled = settling(question.decision, all);
  const waits = isOpen(question.decision);
  const over = (question.decision.settled ?? []).map(({ version }) => version);
  // A decision took its place, here or, where it is not among these, elsewhere: the board takes no answer to it.
  const isGone = settled.length < over.length || settled.some(({ decision }) => decision.kind === "decision") || (!waits && over.length === 0 && question.decision.reads !== "withdrawn");
  const isReady = !isGone && option !== undefined && (!isOwn || !!own.trim());
  const change = (change: Answering) => {
    const { option: is, next: on } = { option, next, ...change };
    choose(is === undefined && !on ? undefined : { ...(is !== undefined && { option: is }), ...(on && { next: on }), over: seen ?? over, ...(isTold && { isTold }) });
  };
  // What came since they began and was not shown to them as such.
  const had = seen?.map(store.now);
  const isNew = !!had && over.some((one) => !had.includes(store.now(one)));
  // Who was told that somebody else had answered looks for that answer: once it is here they have been shown it, and nothing after it.
  useEffect(() => {
    if (isTold && isNew) choose({ ...(option !== undefined && { option }), ...(next && { next }), over });
  });
  const clear = () => {
    choose(undefined);
    setOwn(undefined);
    setWhy(undefined);
  };
  const send = (event: FormEvent | KeyboardEvent) => {
    event.preventDefault();
    // The second click of two, or a key that is held, says nothing about what the first one was stopped for.
    if (performance.now() - stoppedAt.current < A_LOOK) return notice.current?.focus();
    if (!isReady || ("repeat" in event && event.repeat)) return;
    // Something came while they wrote, and they may not have looked up: it is shown to them first, and the next one goes.
    if (isNew) {
      choose({ option, ...(next && { next }), over });
      stop(true);
      stoppedAt.current = performance.now();
      return notice.current?.focus();
    }
    const said: Pick<ActOn<"answer-decision">, "options" | "answer"> = isOwn ? { answer: own.trim() } : { options: [{ text: option, chosen: true, ...(why.trim() && { why: why.trim() }) }] };
    const on_ = waitsOn(next);
    clear();
    staysNear(opener ?? nearOf(form.current!));
    sent?.();
    act({ do: "answer-decision", id: on, version, ...(over.length > 0 && { over }), ...said, ...(on_ && { next: on_ }) });
  };
  const isApart = question.decision.reads === "apart";
  if (isApart && isGone && !isBegun) return <Apart settled={settled} isGone isBegun={false} />;
  return (
    <>
      <form
        ref={form} className="answering" onSubmit={send}
        onKeyDown={(event) => {
          if (isSend(event)) return send(event);
          const target = event.target as HTMLElement;
          if (event.key === "Escape" && !target.closest("dialog")) {
            event.preventDefault();
            target.closest<HTMLElement>(".beside, [data-texts]")?.focus();
          }
          if (target.matches("textarea") || event.metaKey || event.ctrlKey || event.altKey) return;
          const picked = options[Number(event.key) - 1];
          if (picked && /^[1-9]$/.test(event.key)) (event.preventDefault(), event.currentTarget.querySelectorAll<HTMLInputElement>('input[type="radio"]')[Number(event.key) - 1]!.focus(), change({ option: picked.text }));
        }}
      >
        {isApart && <Apart settled={settled} isGone={isGone} isBegun={isBegun && (isStopped || isGone)} at={notice} />}
        <fieldset>
          <legend className="said">Your answer</legend>
          {options.map(({ text, why, recommended }, nth) => (
            <label key={text}>
              <input type="radio" name={`${name} is`} data-first={(option === undefined ? nth === 0 : option === text) || undefined} checked={option === text} onChange={focused(() => change({ option: text }))} /><span className="dot-of" />
              <span><b>{text}</b>{recommended && <span className="advised">recommended</span>}{why && <span className="because">{why}</span>}</span><kbd aria-hidden="true">{nth + 1}</kbd>
            </label>
          ))}
          <label><input type="radio" name={`${name} is`} data-first={isOwn || options.length === 0 || undefined} checked={isOwn} onChange={focused(() => change({ option: "" }))} /><span className="dot-of" /><span><b>{options.length > 0 ? "Something else" : "In your own words"}</b></span></label>
        </fieldset>
        {isOwn && <Grows rows={2} aria-label="Your answer in your own words" placeholder="Your answer" maxLength={shown.limits.decision} value={own} set={setOwn} />}
        {option !== undefined && (
          <>
            {!isOwn && <label className="its-field">Why <span className="quiet">if you like</span><Grows rows={1} placeholder="Whoever reads it later will want to know" maxLength={shown.limits.option} value={why} set={setWhy} /></label>}
            <Next next={next} set={(next) => change({ next })} pick={pick} />
          </>
        )}
        {!waits && <Meanwhile question={question} settled={settled} at={notice} />}
        <footer>
          <span className="quiet small">{question.session ? <>Your answer goes to the session <b>{question.session}</b>, and is on the board.</> : "Your answer is on the board."}</span>
          <span className="space" />
          {(!waits || isGone) && isBegun && <button type="button" className="plain" onClick={() => (staysNear(opener ?? nearOf(form.current!)), clear(), sent?.())}>Let go of what I wrote</button>}
          <button type="submit" className="first" disabled={!isReady}>Answer <Keys keys="mod+Enter" /></button>
        </footer>
      </form>
      <PickNext picking={picking} pick={pick} set={(next) => change({ next })} on={on} />
    </>
  );
}

/** The questions that ask whoever reads, answered where they stand; and one that somebody answered while they wrote. */
export function AsksYou({ on, comments }: { on: string; comments: readonly Comment[] }) {
  const shown = useShown();
  return comments.filter(isDecision).filter(({ decision }) => decision.kind === "question" && asksYou(shown, decision)).map((one) => <OneAsked key={one.decision.version} one={one} all={comments} on={on} />);
}

function OneAsked({ one, all, on }: { one: Decided; all: readonly Comment[]; on: string }) {
  const { store } = useTeam();
  const ui = useUi();
  const { version, question, by } = one.decision;
  const isBegun = useIsBegun(answerKeys(store.team_ref, on, version));
  const card = useRef<HTMLElement>(null);
  const isWanted = ui.writing?.id === on && ui.writing.what === "answer";
  const isThere = isOpen(one.decision) || (isBegun && !settling(one.decision, all).some(({ decision }) => isSaidOf(decision.version)));
  useLayoutEffect(() => {
    // Of several it is the first that is gone to.
    if (!isWanted || !card.current || card.current.parentElement?.querySelector(".asks-you") !== card.current) return;
    card.current.querySelector<HTMLElement>("[data-first]")?.focus();
    ui.write(undefined);
  }, [isWanted, isThere, ui]);
  if (!isThere) return null;
  return (
    <Card at={card} took={(place) => takes({ on, version, place })}>
      <By one={one} does="asks" whom="you" />
      <h2>{question}</h2>
      {isOpen(one.decision) && <Needed by={by} />}
      <AnswerForm question={one} all={all} on={on} />
    </Card>
  );
}

/** A component of its own, because it has to know where it stood before it is taken away. */
function Card({ at, took, children }: { at: RefObject<HTMLElement | null>; took: (place: HTMLElement | null) => void; children: ReactNode }) {
  return <section ref={useStaysNear(took, at)} className="asks-you" aria-label="A question for you">{children}</section>;
}

/** What had the focus went because of somebody else: whoever hears the page is told who it was. Of what they did themselves they hear nothing. */
export function SaysWho() {
  const taken = useTaken();
  const [said, say] = useState<{ of: Taken; words: string }>();
  return (
    <>
      <p className="said" role="status">{said && said.of === taken ? said.words : ""}</p>
      {taken && <WhoTook key={taken.nth} {...taken} say={(words) => say({ of: taken, words })} />}
    </>
  );
}

function WhoTook({ on, version, place, say }: Taken & { say: (words: string) => void }) {
  const shown = useShown();
  const { store } = useTeam();
  const all = useCommentsOf(on);
  const question = all && byVersion(all, version)?.decision;
  const last = question && settling(question, all).at(-1);
  const item = onProject(on) ? undefined : shown.byId.get(on);
  const isOver = question?.reads === "withdrawn" || (!!all && !question) || (!onProject(on) && (!item || item.stands !== "lists"));
  const words = last ? (isYou(shown, last.by_id) ? "" : `${last.session ? "A session of " : ""}${last.by ? signed(shown, last.by, last.by_id, called(shown, last.by), last.theirs) : "Somebody"} answered this question.`)
    : isOver ? "What you were on is gone." : undefined;
  // What they do themselves, and a page or a panel that they left, is no news to them. The panel is the same one for what comes next in it.
  const { item: beside } = useWhere();
  const isLeft = !place?.isConnected || (place.matches(".beside") && (beside === undefined || store.now(beside) !== store.now(on)));
  const isTheirs = store.isSending(on);
  const isOut = useRef(false);
  useEffect(() => {
    isOut.current ||= isTheirs || isLeft;
    if (words && !isOut.current) say(words);
    isOut.current ||= words !== undefined;
  }, [words, isTheirs, isLeft]);
  return null;
}

// What opens for one

type Opened = { id: string; at?: At | undefined; close: () => void };

/** The comments of a work item, a project or a requirement, read for as long as this is there; nothing until they are. */
function useCommentsOf(id: string): readonly Comment[] | undefined {
  const { store } = useTeam();
  const { project, requirement } = onProject(id) ?? {};
  useEffect(() => store.opened(project ? ofProject(project) : id), [store, id, project]);
  useEffect(() => (requirement ? store.openedWhole(id) : undefined), [store, id, requirement]);
  return useSyncExternalStore(store.subscribe, () => (requirement ? store.wholeRequirement(id)?.comments : project ? store.shown?.pages.get(project)?.comments : store.whole(id)?.comments));
}

/** What something is called that a decision stands on. */
export function aboutOf(shown: Shown, id: string): string {
  const { project, requirement } = onProject(id) ?? {};
  const found = requirement && requirementOf(shown.pages, id)?.one;
  if (found) return `${labelOf(found)}  ${found.title.text}`;
  if (project) return shown.projects?.find((one) => one.id === project)?.name ?? "";
  const item = shown.byId.get(id);
  return item ? `${numbered(item)}  ${item.title}` : "";
}

export function AnswerDialog({ id: asked, version, close }: Opened & { version: string }) {
  const shown = useShown();
  const { store } = useTeam();
  const id = store.now(asked);
  const all = useCommentsOf(id);
  const one = all && byVersion(all, version);
  const [opener] = useState(() => nearOf(document.activeElement ?? document.body));
  return (
    <Dialog key={one ? "one" : "none"} label="Answer a question" close={close} wide>
      <p className="quiet">{aboutOf(shown, id)}</p>
      {!one ? <p role="status">{all ? "The board has no such question any more." : "Reading the question…"}</p> : (
        <div className="asks-in">
          <By one={one} does={one.decision.of ? "asks" : "asks for a decision"} whom={asksYou(shown, one.decision) ? <b>you</b> : one.decision.of && <Who shown={shown} name={one.decision.of} id={one.decision.of_id} isWhole />} />
          <h2 className="the-question">{one.decision.question}</h2>
          {isOpen(one.decision) && <Needed by={one.decision.by} />}
          <AnswerForm question={one} all={all} on={id} sent={close} opener={opener} />
        </div>
      )}
    </Dialog>
  );
}

/** Withdraws a question. Whoever was asked hears why. */
export function WithdrawDialog({ id: asked, version, at, close }: Opened & { version: string }) {
  const { store, act } = useTeam();
  const shown = useShown();
  const id = store.now(asked);
  const [opener] = useState(() => nearOf(document.activeElement ?? document.body));
  const [why = "", setWhy] = useDraft(withdrawKey(store.team_ref, id, version));
  const refused = useRefusedHere({ is: "withdraw", id, version });
  const send = (event: FormEvent | KeyboardEvent) => {
    event.preventDefault();
    if (!why.trim()) return;
    refused.again();
    setWhy(undefined);
    staysNear(opener);
    close();
    act({ do: "withdraw-decision", id, version, why: why.trim() });
  };
  return (
    <Dialog label="Withdraw the question" close={close} tells={refused.tells} as="picker" at={at}>
      <p className="about-it">{aboutOf(shown, id)}</p>
      {refused.why}
      <form className="what-for" onSubmit={send} onKeyDown={(event) => isSend(event) && send(event)}>
        <label>Why does it need no answer any more?<Grows rows={2} autoFocus required maxLength={shown.limits.option} value={why} set={setWhy} /></label>
        <button type="submit" className="first" disabled={!why.trim()}>Withdraw it</button>
      </form>
    </Dialog>
  );
}

/** A line of the form: what it is stands before it, whether something is written in it or not. */
function Row({ name, is, mayBe, draft, ...rest }: { name: string; is?: "check" | "close"; mayBe?: true; draft: string; placeholder: string; maxLength: number; autoFocus?: boolean; required?: boolean }) {
  const [text = "", set] = useDraft(draft);
  return <label className="its-row"><span className="its-name">{is && <Icon is={is} />}{name}{mayBe && <span className="quiet"> if you like</span>}</span><Grows rows={1} {...rest} value={text} set={set} /></label>;
}

/** Writes down what was decided where nobody had asked on the board. */
export function DecideDialog({ id: asked, close }: Opened) {
  const { store, act } = useTeam();
  const shown = useShown();
  const { limits } = shown;
  const id = store.now(asked);
  const keys = decideKeys(store.team_ref, id);
  const refused = useRefusedHere({ is: "decide", id }, "This was not written down.");
  const [{ not = 0, next: chosen } = {}, choose] = useChoice<Deciding>(keys.is);
  const next = nextNow(shown, chosen);
  const [picking, pick] = useState<Picking>();
  // Why something was turned down says nothing without what that was.
  const isReady = useSyncExternalStore(onDraft, () => hasText(keys.question) && hasText(keys.chosen) && !Array.from({ length: not }).some((_, nth) => hasText(keys.why_not(nth)) && !hasText(keys.not(nth))));
  const added = useRef(false);
  const change = (change: Partial<Deciding>) => {
    const { not: count, next: on } = { not, next, ...change };
    choose(count === 0 && !on ? undefined : { not: count, ...(on && { next: on }) });
  };
  const send = (event: FormEvent | KeyboardEvent) => {
    event.preventDefault();
    if (!isReady) return;
    const text = (key: string) => draftOf(key)?.text.trim() ?? "";
    const why = (key: string) => (text(key) ? { why: text(key) } : {});
    const turned = Array.from({ length: not }, (_, nth): DecisionOption => ({ text: text(keys.not(nth)), ...why(keys.why_not(nth)) })).filter(({ text }) => text);
    const said = { question: text(keys.question), options: [{ text: text(keys.chosen), chosen: true as const, ...why(keys.why) }, ...turned] };
    const on = waitsOn(next);
    refused.again();
    for (const key of [keys.question, keys.chosen, keys.why, ...Array.from({ length: not }, (_, nth) => [keys.not(nth), keys.why_not(nth)]).flat()]) putDraft(key, undefined);
    choose(undefined);
    close();
    act({ do: "add-decision", id, ...said, ...(on && { next: on }) });
  };
  return (
    <Dialog label="Write down a decision" close={close} tells={refused.tells} wide>
      <form className="composer decides" onSubmit={send} onKeyDown={(event) => isSend(event) && send(event)}>
        <div className="scrolls">
          <p className="quiet">{aboutOf(shown, id)}</p>
          <h2>Write down a decision</h2>
          {refused.why}
          <Row name="The question" draft={keys.question} autoFocus required placeholder="What was to be decided?" maxLength={limits.decision} />
          <div className="its-one is">
            <Row name="Decided" is="check" draft={keys.chosen} required placeholder="What you decided" maxLength={limits.option} />
            <Row name="Why" mayBe draft={keys.why} placeholder="What speaks for it" maxLength={limits.option} />
          </div>
          {Array.from({ length: not }, (_, nth) => (
            <div key={nth} className="its-one">
              <Row name="Turned down" is="close" draft={keys.not(nth)} autoFocus={added.current && nth === not - 1} placeholder="What you decided against" maxLength={limits.option} />
              <Row name="Why not" mayBe draft={keys.why_not(nth)} placeholder="What speaks against it" maxLength={limits.option} />
            </div>
          ))}
          {not < limits.options - 1 && <button type="button" className="plain more" onClick={() => ((added.current = true), change({ not: not + 1 }))}><Icon is="add" />{not > 0 ? "Add another that you turned down" : "Add what you turned down"}</button>}
          <Next next={next} set={(next) => change({ next })} pick={pick} />
        </div>
        <footer>
          <span className="quiet small">It is written down as your word.</span><span className="space" />
          <button type="submit" className="first" disabled={!isReady}>Write it down <Keys keys="mod+Enter" /></button>
        </footer>
      </form>
      <PickNext picking={picking} pick={pick} set={(next) => change({ next })} on={id} />
    </Dialog>
  );
}

/** Puts a question to somebody: what is to be decided, whom it asks, and what they can choose from. */
export function AskDialog({ id: asked, close }: Opened) {
  const { store, act } = useTeam();
  const shown = useShown();
  const { limits } = shown;
  const id = store.now(asked);
  const keys = askKeys(store.team_ref, id);
  const refused = useRefusedHere({ is: "ask", id }, "This was not asked.");
  const [{ options = 0, recommended, of } = {}, choose] = useChoice<Asking>(keys.is);
  const [at, pick] = useState<At>();
  // Somebody can go between the choice and the sending.
  const person = askable(shown, of);
  const all = Array.from({ length: options }, (_, nth) => nth);
  // Why something is an option says nothing without what that is.
  const isReady = useSyncExternalStore(onDraft, () => hasText(keys.question) && !all.some((nth) => hasText(keys.why(nth)) && !hasText(keys.option(nth)))) && !!person;
  const added = useRef(false);
  const change = (change: Partial<Asking>) => {
    const next = { options, recommended, of, ...change };
    choose(next.options === 0 && !next.of ? undefined : next);
  };
  const send = (event: FormEvent | KeyboardEvent) => {
    event.preventDefault();
    if (!isReady) return;
    const text = (key: string) => draftOf(key)?.text.trim() ?? "";
    const put = all.map((nth): DecisionOption => ({ text: text(keys.option(nth)), ...(text(keys.why(nth)) && { why: text(keys.why(nth)) }), ...(nth === recommended && { recommended: true as const }) })).filter(({ text }) => text);
    const question = text(keys.question);
    refused.again();
    for (const key of [keys.question, ...all.flatMap((nth) => [keys.option(nth), keys.why(nth)])]) putDraft(key, undefined);
    choose(undefined);
    close();
    act({ do: "add-decision", id, question, of: { person_id: person.id }, ...(put.length > 0 && { options: put }) });
  };
  const others = askableOf(shown).filter((one) => one.key !== shown.you);
  const about = useId();
  const name = person && called(shown, person.name);
  return (
    <Dialog label="Ask for a decision" close={close} tells={refused.tells} wide>
      <form className="composer decides asking" onSubmit={send} onKeyDown={(event) => isSend(event) && send(event)}>
        <div className="scrolls">
          <p className="quiet">{aboutOf(shown, id)}</p>
          <h2>Ask for a decision</h2>
          {refused.why}
          <Row name="The question" draft={keys.question} autoFocus required placeholder="What is to be decided?" maxLength={limits.decision} />
          <div className="its-row">
            <span className="its-name">Whom you ask</span>
            <div className="whom">
              <button type="button" className="waited" aria-haspopup="dialog" aria-describedby={about} onClick={(event) => pick(atOf(event))}><span className="said">Whom you ask: </span>{person ? <><Face name={person.name} id={person.id} />{name}</> : <><Icon is="mine" />Choose somebody…</>}</button>
              <p id={about} className="quiet small">{`It stands on ${name ? `${name}’s` : "their"} Home until they answer. It is not sent to Slack or mail. The whole team can read it.`}</p>
            </div>
          </div>
          {all.map((nth) => (
            <div key={nth} className="its-one">
              <div className="its-top">
                <Row name={`Option ${nth + 1}`} draft={keys.option(nth)} autoFocus={added.current && nth === options - 1} placeholder="What they can choose" maxLength={limits.option} />
                <button type="button" className="plain one-word advise" data-other={nth === recommended ? "Recommend" : "Recommended"} aria-pressed={nth === recommended} aria-label={`Recommend option ${nth + 1}`} onClick={() => change({ recommended: nth === recommended ? undefined : nth })}>{nth === recommended ? "Recommended" : "Recommend"}</button>
              </div>
              <Row name="Why" mayBe draft={keys.why(nth)} placeholder="What speaks for it, or against it" maxLength={limits.option} />
            </div>
          ))}
          {options < limits.options && <button type="button" className="plain more" onClick={() => ((added.current = true), change({ options: options + 1 }))}><Icon is="add" />{options > 0 ? "Add another option" : "Add an option to choose from"}</button>}
        </div>
        <footer>
          <span className="quiet small">The answer comes to your Home.</span><span className="space" />
          <button type="submit" className="first" disabled={!isReady}>Ask <Keys keys="mod+Enter" /></button>
        </footer>
      </form>
      {at && <Pick label="Whom you ask" hint="Ask whom?" digits at={at} close={() => pick(undefined)} options={others} under={notAsked(shown, () => (pick(undefined), close()))} chosen={of} pick={(of) => change({ of })} />}
    </Dialog>
  );
}
