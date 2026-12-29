// One requirement on its project's page: what it asks for, how true it is, and what can be done with it.

import { Fragment, memo, useEffect, useId, useLayoutEffect, useRef, useState, useSyncExternalStore, type FormEvent, type ReactNode } from "react";
import type { Cause, DecisionLine, Mark, Project, Requirement, Since as SinceWhen, Still, Work } from "../shapes.ts";
import { ask } from "../core/ask.ts";
import { isSaidOf, oneLine, type ActOn } from "../core/acts.ts";
import { isBare, isOver, lineWords, outcomeOf } from "../core/lines.ts";
import { bareId, ofProject, ofRequirement, onProject } from "../core/named.ts";
import { causeWords, confirming, dayOf, goingOf, isAskedAsDone, labelOf, listed, promised, releaseName, releasesOf, requirementOf, sinceWords, standingOf, toConfirm, underHeadings, type Standing } from "../core/project.ts";
import { opened } from "../core/own.ts";
import { countsOf, inWords, isOnePerson, isUrgent, roadmapOf } from "../core/view.ts";
import type { Shown, Store } from "../core/store.ts";
import { TwoTexts } from "./beside.tsx";
import { inSight } from "./asks.ts";
import { useWhose } from "./bar.tsx";
import { useRefusedHere } from "./again.tsx";
import { Keys } from "./commands.tsx";
import { atOf, Dialog, focused, isSend, Pick, type At as Place, type Option } from "./dialog.tsx";
import { choose, chosen, draftOf, useDraft, useDraftOf, writtenOn } from "./drafts.ts";
import { Grows } from "./grows.tsx";
import { Icon } from "./icons.tsx";
import { isUnkept, keyOf } from "./keeping.ts";
import { called, ItemMark, numbered, signed, standWord, Urgent, whose } from "./looks.tsx";
import { Marks } from "./marks.tsx";
import { Story, Write, type Sought } from "./story.tsx";
import { markKeys } from "./stores.ts";
import { listedOf, ReleaseLink, ReleaseLinks } from "./release.tsx";
import { useShown, useTeam, type Team } from "./team.tsx";
import { IsKept, Text, type At } from "./text.tsx";
import { useOpenItem, useUi, type Ui } from "./ui.tsx";

export const READS: Record<Standing, string> = {
  holds: "Holds", in_part: "In part", not_yet: "Not yet", no_longer: "No longer", awaits: "Awaits", dropped: "Dropped", replaced: "Replaced", unsaid: "Not said",
};
/** The same where there is room to say what it awaits. */
export const inFull = (is: Standing): string => (is === "awaits" ? "Awaits a release" : READS[is]);
/** How many stand so, as the counts say it. */
export const countWords = (is: Standing, count: number): string =>
  `${count} ${is === "holds" ? (count === 1 ? "holds" : "hold") : is === "awaits" ? (count === 1 ? "awaits a release" : "await a release") : READS[is].toLowerCase()}`;
/** Whether an edit of it has to say what is another: its wording, or what it asks for. */
export const isHeld = ({ reads }: Requirement): boolean => reads === "holds" || reads === "in_part";

/** How true a requirement is, as a sign that is told from the others with no colour too. */
export function Sign({ is }: { is: Standing }) {
  return (
    <svg className={`sign ${is}`} viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="8" cy="8" r="6.25" className="ring" />
      {(is === "holds" || is === "awaits") && <path d="m5.2 8.2 2 2 3.7-4.1" className="drawn" />}
      {is === "in_part" && <path d="M8 3.6a4.4 4.4 0 0 0 0 8.8Z" className="full" />}
      {is === "no_longer" && <path d="M5 8h6" className="drawn" />}
      {is === "dropped" && <path d="m5.9 5.9 4.2 4.2m0-4.2-4.2 4.2" className="drawn" />}
      {is === "replaced" && <path d="M5 8h5.6M8.6 5.9 10.8 8l-2.2 2.1" className="drawn" />}
      {is === "unsaid" && <path d="M6.4 6.5a1.65 1.65 0 1 1 2.3 1.5c-.5.25-.7.5-.7 1M8 11.2h.01" className="drawn" />}
    </svg>
  );
}

// What can be done with one

interface Act {
  name: string;
  keys: string;
  run(): void;
}

/**
 * What can be done with a requirement now: its menu and the keys are both made of this.
 * `isHere`: its own row is on the page, where its texts and its comments are written and where it stands among the others.
 */
export function actsOn({ store, act }: Pick<Team, "store" | "act">, ui: Ui, asked: string, isHere = true): Act[] {
  const id = store.now(asked);
  const found = requirementOf(store.shown?.pages, id);
  if (!found) return [];
  const { one, all } = found;
  const over = (what: "edit" | "heading" | "plan" | "back") => () => ui.setOver({ is: "requirement", id, what });
  const beside = underHeadings(all).find(({ requirements }) => requirements.includes(one))!.requirements;
  const at = beside.indexOf(one);
  const named = (of: Requirement | undefined) => of && ofRequirement(found.project, of.id);
  const [before, after] = [named(beside[at - 1]), named(beside[at + 1])];
  return [
    { name: "Say how true it is", keys: "s", run: () => ui.setOver({ is: "mark", id }) },
    ...(one.doubt ? [{ name: "It is still so", keys: "Shift+Y", run: () => void act({ do: "same-requirement", id }) }] : []),
    ...(!isHere && !isHeld(one) ? [] : [{ name: "Edit it", keys: "e", run: isHeld(one) ? over("edit") : () => ui.write({ id, what: "edit" }) }]),
    ...(isHere ? [{ name: "Comment", keys: "m", run: () => ui.write({ id, what: "comment" }) }] : []),
    { name: "Put a roadmap item to it", keys: "p", run: over("plan") },
    { name: "Put it under a heading", keys: "t", run: over("heading") },
    ...(before && isHere ? [{ name: "Move up", keys: "Alt+ArrowUp", run: () => void act({ do: "place-requirement", id, place: { before } }) }] : []),
    ...(after && isHere ? [{ name: "Move down", keys: "Alt+ArrowDown", run: () => void act({ do: "place-requirement", id, place: { after } }) }] : []),
    ...(answersOf(one).length > 0 ? [{ name: "Take an answer back", keys: "Shift+Z", run: over("back") }] : []),
    { name: "Copy its address", keys: "y", run: () => void navigator.clipboard.writeText(addressOf(store, id)) },
  ];
}

const addressOf = (store: Store, id: string): string => `${location.origin}/app/${store.team_ref}/projects/${onProject(id)!.project}#${bareId(id)}`;

// Its row

/** A decision that somebody pressed, and the place it stands in. */
export interface Wanted extends Sought {
  in: string;
}

export const RequirementRow = memo(function RequirementRow({ project, one, heading, want, wanted, got }: { project: Project; one: Requirement; heading?: string | undefined; want: (line: DecisionLine) => void; wanted?: Wanted; got: () => void }) {
  const { store, act } = useTeam();
  const ui = useUi();
  const id = ofRequirement(project.id, one.id);
  const [at, setAt] = useState<At>();
  const [isOpen, setOpen] = useState(false);
  useLayoutEffect(() => {
    if (wanted) setOpen(true);
  }, [wanted]);
  const writing = ui.writing?.id === id ? ui.writing.what : undefined;
  // At once, and not after the page is drawn: the next key may be there already.
  useLayoutEffect(() => {
    if (!writing) return;
    if (writing === "edit") setAt({ field: "title" });
    else setOpen(true);
    if (writing === "edit") ui.write(undefined);
  }, [writing, ui]);
  const held = isHeld(one);
  // Somebody said that it holds while a text of it was being written: that goes on to its end, and is asked about then.
  const drafts = [["title", useDraftOf(keyOf(store, id, "title"))], ["description", useDraftOf(keyOf(store, id, "description"))]] as const;
  const isAsked = held && !at && drafts.some(([field, draft]) => (draft?.edit !== undefined || draft?.refused) && isUnkept(field, draft));
  const { mark, served_by = [] } = one;
  const standing = standingOf(project, one);
  const over = served_by.filter(({ stands }) => stands === "done");
  const limits = store.projectLimits;
  const mark_ = (of?: Mark) => (event: React.MouseEvent) => ui.setOver({ is: "mark", id, of: of?.version, at: atOf(event) });
  const replaces = project.requirements.find((other) => other.id === one.replaces);
  const by = project.requirements.filter((other) => one.replaced_by?.includes(other.id));
  const title = (title: string) => <h3>{title}</h3>;
  const text = (text: string) => (text ? <Marks text={text} level={4} /> : null);
  return (
    <li>
      {heading !== undefined && <h2>{heading}</h2>}
      <div className="need" role="group" id={one.id} data-requirement={id} data-texts tabIndex={-1} aria-label={[one.label || (one.id.startsWith("new-") && "New"), one.title.text].filter(Boolean).join(": ")}>
        <div className="front">
          <button type="button" className="plain how-true" aria-haspopup="dialog" title="Say how true it is (S)" onClick={mark_()}><Sign is={standing} />{READS[standing]}</button>
          <a href={`#${one.id}`} className="label">{one.label || (one.id.startsWith("new-") ? "new" : "no label")}</a>
        </div>
        <div>
          {held && !at ? <>{title(one.title.text)}<TwoTexts id={id} field="title" /><TwoTexts id={id} field="description" />{text(one.text.text)}</> : (
            <>
              <Text id={id} field="title" text={one.title.text} at={at} setAt={setAt} label={`Title of ${labelOf(one)}`} limit={limits?.title}>{title}</Text>
              <TwoTexts id={id} field="title" />
              <TwoTexts id={id} field="description" />
              <Text id={id} field="description" text={one.text.text} at={at} setAt={setAt} label={`Text of ${labelOf(one)}`} limit={limits?.requirement_text} hasEdit={false}>{text}</Text>
              <IsKept id={id} />
            </>
          )}
          {isAsked && (
            <Question words={<><b>What you wrote is not on the board yet.</b> Meanwhile {labelOf(one)} was said to be true{one.reads === "in_part" && " in part"}, so say whether it still asks for the same.</>}>
              <button type="button" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "requirement", id, what: "edit" })}>Look at your text</button>
            </Question>
          )}
          {mark?.is === "in_part" && (
            <dl>
              <div><dt>Does</dt><dd>{mark.does}</dd></div>
              <div><dt>Does not</dt><dd>{mark.does_not}</dd></div>
            </dl>
          )}
          {promised(project, one).map((mark) => <p key={mark.version} className="quiet">{READS[mark.is === "does_not_hold" ? "not_yet" : mark.is]} with {listed(releasesOf(project, mark.since).map((one) => `${releaseName(one)}${one.dropped ? " (dropped)" : ""}`))}: said for a release, not confirmed.</p>)}
          {one.doubt && (
            <Question words={<><b>In doubt since {dayOf(one.doubt.since)}</b>, after {listedOf(one.doubt.after.map((cause) => <Caused project={project} by={cause} />))}. That may have changed it. Is it still so?</>}>
              <button type="button" onClick={() => act({ do: "same-requirement", id })}>Yes, it is still so</button>
              <button type="button" className="plain" aria-haspopup="dialog" onClick={mark_()}>No, say how it is</button>
            </Question>
          )}
          {toConfirm(project, one).map((mark) => (
            <Question key={mark.version} words={<><b><ReleaseLinks all={releasesOf(project, mark.since)} /> {releasesOf(project, mark.since).length === 1 ? "is" : "are"} out.</b> Is it so{mark.is === "in_part" && <> that it does “{mark.does}” and does not “{mark.does_not}”</>}?</>}>
              <button type="button" onClick={() => act(confirming(id, mark))}>{mark.is === "holds" ? "Yes, it holds" : "Yes, it is so"}</button>
              <button type="button" className="plain" aria-haspopup="dialog" onClick={mark_(mark)}>No, say how it is</button>
            </Question>
          ))}
          {isAskedAsDone(project, one) && (
            <Question words={<>{listed(over.map(({ number }) => String(number)))} {over.length === 1 ? "is" : "are"} done, and nobody has said whether this holds. Does it?</>}>
              <button type="button" onClick={() => act({ do: "mark-requirement", id, is: "holds" })}>Yes, it holds</button>
              <button type="button" className="plain" aria-haspopup="dialog" onClick={mark_()}>No, say how it is</button>
            </Question>
          )}
          <div className="under-it">
            {one.served_by?.map((work) => <Of key={work.id} work={work} />)}
            {one.broken_by?.map((work) => <Of key={work.id} work={work} breaks />)}
            {replaces && <a href={`#${replaces.id}`} className="quiet small">Replaces {labelOf(replaces)}</a>}
            {by.map((other) => <a key={other.id} href={`#${other.id}`} className="quiet small">{one.reads === "replaced" ? "Replaced by" : "Will be replaced by"} {labelOf(other)}</a>)}
            {mark && <Since project={project} mark={mark} same={one.same} />}
            {one.decisions?.map((line) => <Line key={`${line.in} ${line.version}`} project={project} line={line} want={want} />)}
            {one.decided_in && <DecidedIn all={one.decided_in} />}
            {goingOf(one).length > 0 && <p className="quiet small">An answer is being taken back.</p>}
          </div>
          <div className="acts">
            {!one.served_by && (one.reads === "unsaid" || one.reads === "not_yet" || one.reads === "no_longer") && (
              <button type="button" className="plain" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "requirement", id, what: "plan", at: atOf(event) })}>Plan it<span className="said">: {labelOf(one)}</span></button>
            )}
            <button type="button" className="plain" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>{one.comments === 0 ? "Comment" : one.comments === 1 ? "1 comment" : `${one.comments} comments`}<span className="said"> on {labelOf(one)}</span></button>
            <button type="button" className="plain" onClick={() => (held ? ui.setOver({ is: "requirement", id, what: "edit" }) : setAt({ field: "title" }))}>Edit<span className="said"> {labelOf(one)}</span></button>
            <button type="button" className="plain" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "requirement", id, what: "all", at: atOf(event) })}>More<span className="said"> for {labelOf(one)}</span></button>
          </div>
          {isOpen && <Comments id={id} one={one} isAsked={writing === "comment"} {...(wanted && { sought: wanted })} found={got} />}
        </div>
      </div>
    </li>
  );
});

const outIn = (project: Project, { since }: Mark): string => listed(releasesOf(project, since).map(releaseName));

/** What put it in doubt. A release that came out opens from there. */
function Caused({ project, by }: { project: Project; by: Cause }) {
  const words = causeWords(project, by);
  const out = by.cause === "released" ? project.releases.find(({ id }) => id === by.release) : undefined;
  return out ? <><ReleaseLink one={out} />{words.slice(releaseName(out).length)}</> : words;
}

export function Question({ words, children }: { words: ReactNode; children: ReactNode }) {
  return <div className="lost" role="note"><p>{words}</p>{children}</div>;
}

function Since({ project, mark, same }: { project: Project; mark: Mark; same: Requirement["same"] }) {
  const shown = useShown();
  const words = sinceWords(project, mark);
  return (
    <span className="quiet small">
      {words[0]!.toUpperCase() + words.slice(1)}{mark.by && `, said by ${whose(shown, mark.by, mark.by_id)}`}{same && `; still so on ${dayOf(same.at)}, said ${isOnePerson(shown, { name: same.by, id: same.by_id }, { name: mark.by, id: mark.by_id }) ? "again" : `by ${whose(shown, same.by, same.by_id)}`}`}
    </span>
  );
}

/** A work item or a roadmap item that serves a requirement, or breaks it, as the board has it now. */
function Of({ work, breaks }: { work: Work; breaks?: boolean }) {
  const shown = useShown();
  const open = useOpenItem();
  const item = shown.byId.get(work.id);
  const { title } = item ?? work;
  const counts = item?.kind && countsOf(roadmapOf(shown).under.get(item.id) ?? []);
  const words = item && (standWord(item) ?? (counts ? inWords(counts) : undefined));
  return (
    <a href={open.address(work.id)} data-id={work.id} className={breaks ? "of-goal breaks" : "of-goal"} onClick={(event) => open.click(event, work.id)}>
      {item ? <ItemMark shown={shown} item={item} /> : <Icon is="goal" />}
      {breaks && <b>Broken by</b>}<span className="number">{numbered(item ?? work)}</span> <span className="cut">{title}</span>{item && isUrgent(item) && <Urgent />}
      {words && <span className="quiet small">{words}</span>}
    </a>
  );
}

/** A decision under what it is about, and a press on it goes to where it stands in whole. */
function Line({ project, line, want }: { project: Project; line: DecisionLine; want: (line: DecisionLine) => void }) {
  const shown = useShown();
  const open = useOpenItem();
  const [kind, on] = line.in.split("/") as [string, string];
  const [outcome, isNone] = [outcomeOf(line), isBare(line)];
  const waits = line.kind === "question" && (line.reads === "open" || line.reads === "apart");
  const isGone = isOver(line);
  const words = (
    <>
      <Icon is={waits ? "waits" : isGone ? "back" : "ruled"} />
      <span>
        <b>{outcome && !isNone ? outcome : line.question}</b>
        <span className="quiet small">{[lineWords(line, (name, id) => whose(shown, name, id) ?? "somebody"), !waits && (isNone ? outcome : outcome && line.question)].filter(Boolean).join(" · ")}</span>
      </span>
    </>
  );
  const className = isGone ? "ruled over" : "ruled";
  if (kind === "items") return <a href={open.address(on)} data-id={on} className={className} onClick={(event) => open.click(event, on)}>{words}</a>;
  const isShown = kind === "requirements" ? project.requirements.some(({ id }) => id === on) : on === project.id;
  return isShown ? <button type="button" className={className} onClick={() => want(line)}>{words}</button> : <span className={className}>{words}</span>;
}

/** How many decisions the work for it has, which stand on that work. */
function DecidedIn({ all }: { all: NonNullable<Requirement["decided_in"]> }) {
  const shown = useShown();
  const open = useOpenItem();
  return (
    <p className="quiet small">
      Decided in the work for it: {all.map(({ item, count }, nth) => (
        <Fragment key={item}>{nth > 0 && ", "}<a href={open.address(item)} data-id={item} onClick={(event) => open.click(event, item)}>{count === 1 ? "1 decision" : `${count} decisions`} on {numbered(shown.byId.get(item) ?? { number: 0 })}</a></Fragment>
      ))}
    </p>
  );
}

function Comments({ id, one, isAsked, sought, found }: { id: string; one: Requirement; isAsked: boolean; sought?: Sought; found: () => void }) {
  const { store, act } = useTeam();
  const ui = useUi();
  const box = useRef<HTMLTextAreaElement>(null);
  useEffect(() => store.openedWhole(id), [store, id]);
  const whole = useSyncExternalStore(store.subscribe, () => store.wholeRequirement(id));
  // What somebody answered here is no news at Home once its words are there to read.
  const mine = useWhose();
  const place = `requirements/${one.id}`;
  const answers = (useShown().replies ?? []).filter((one) => one.in === place).map(({ version }) => version).join(" ");
  const isThere = !!whole;
  useEffect(() => (isThere ? inSight(() => opened(mine, place, answers.split(" ").filter(Boolean))) : undefined), [mine, place, answers, isThere]);
  useLayoutEffect(() => {
    if (!isAsked) return;
    box.current!.focus();
    ui.write(undefined);
  }, [isAsked, ui]);
  return (
    <div className="its-comments">
      {!whole && !one.id.startsWith("new-") && <p className="quiet" role="status">Reading them…</p>}
      {whole && <Story on={id} comments={whole.comments} history={whole.history} had={whole.had} {...(sought && { sought })} found={found} />}
      <Write on={id} label={`Comment on ${labelOf(one)}`} draft={`${store.team_ref} ${id} comment`} most={store.projectLimits?.comment} box={box} send={(text) => act({ do: "comment-requirement", id, text })} />
    </div>
  );
}

// What opens for one

type Opened = { id: string; at?: Place | undefined; close: () => void };

export function RequirementOver({ id: asked, what, at, close }: Opened & { what: "all" | "edit" | "heading" | "plan" | "back" }) {
  const team = useTeam();
  const shown = useShown();
  const ui = useUi();
  const id = team.store.now(asked);
  const found = requirementOf(shown.pages, id);
  if (!found) return null;
  const { one, all, project } = found;
  const common = { about: `${one.label}  ${one.title.text}`, at, close };
  if (what === "edit") return <Edit id={id} one={one} close={close} />;
  if (what === "back") return <TakeBack id={id} one={one} project={shown.pages.get(project)!} close={close} />;
  if (what === "all") {
    const acts = actsOn(team, ui, id);
    return <Pick {...common} label={`What to do with ${labelOf(one)}`} hint="Do what?" options={acts.map(({ name, keys }): Option => ({ key: name, name, hint: <Keys keys={keys} /> }))} pick={(name) => acts.find((one) => one.name === name)?.run()} />;
  }
  if (what === "heading") {
    const headings = [...new Set(all.flatMap(({ heading }) => heading ?? []))];
    const make = (words: string): Option | undefined => {
      const name = oneLine(words).slice(0, team.store.projectLimits?.heading);
      return name && !headings.includes(name) ? { key: name, name, mark: <Icon is="add" />, hint: "new heading" } : undefined;
    };
    return (
      <Pick
        {...common} label={`The heading of ${labelOf(one)}`} hint="Under which heading?" options={[...headings.map((name) => ({ key: name, name })), { key: "", name: "No heading" }]} chosen={one.heading ?? ""} make={make}
        pick={(heading) => heading !== (one.heading ?? "") && team.act({ do: "place-requirement", id, heading })}
      />
    );
  }
  const goals = shown.roadmap.flatMap((goal) => shown.byId.get(goal) ?? []);
  const mine = goals.filter(({ in_project }) => in_project === project);
  const option = (group: string) => (item: (typeof goals)[number]): Option => ({
    key: item.id, name: `${numbered(item)} ${item.title}`, group, mark: <Icon is="goal" />, ...(item.serves?.includes(one.id) && { hint: "serves it: take it off" }),
  });
  return (
    <Pick
      {...common} label={`What serves ${labelOf(one)}`} hint="Which roadmap item serves it?"
      options={[
        { key: "new", name: "Add a roadmap item for it", group: "New", mark: <Icon is="add" /> },
        ...mine.map(option("Of this project")), ...goals.filter((goal) => !mine.includes(goal)).map(option("Others")),
      ]}
      pick={(key) => {
        if (key === "new") return ui.setOver({ is: "add", roadmap: true, serves: id });
        const serves = shown.byId.get(key)?.serves?.includes(one.id);
        team.act({ do: "serves", id: key, add: serves ? [] : [id], remove: serves ? [id] : [] });
      }}
    />
  );
}

/** What the page goes by of what was answered, the last first: that it is still so, how true it is, and what is said for a release to come. */
function answersOf(one: Requirement): (Mark | Still)[] {
  const { mark, same, coming = [] } = one;
  const going = goingOf(one);
  const isWith = !!mark && going.includes(mark.version);
  return [...(same && !isWith ? [same] : []), ...coming, ...(mark ? [mark] : [])].filter(({ version }) => version && !going.includes(version));
}
const SAID: Record<Mark["is"], string> = { holds: "it holds", in_part: "it holds in part", does_not_hold: "it does not hold", dropped: "it is dropped" };

/** Says that an answer was taken back already, and by whom, where the history tells: nobody waits long for a name. */
function sayWhoTook(store: Store, shown: Shown, one: Requirement, from: number): void {
  const say = (by?: string) => store.say(by ? `${by} has already taken the answer on ${labelOf(one)} back.` : `The answer on ${labelOf(one)} has already been taken back.`, false);
  ask("requirement", { team_ref: store.team_ref, id: one.id }, AbortSignal.timeout(3000)).then(({ requirement: { history } }) => {
    const took = history.findLast(({ at, what }) => /^took back (?!a decision)/.test(what) && Date.parse(at) >= from);
    say(took?.by_id === shown.you ? undefined : took?.by && signed(shown, took.by, took.by_id, called(shown, took.by)));
  }, () => say());
}

/** One that was given in error counts for nothing, and the question that it settled is asked again. */
function TakeBack({ id, one, project, close }: { id: string; one: Requirement; project: Project; close: () => void }) {
  const { store, act } = useTeam();
  const shown = useShown();
  const by = (said: Still | Mark) => `${whose(shown, said.by, said.by_id) || "somebody"} on ${dayOf(said.at)}`;
  const words = (said: Still | Mark) => {
    if (!("is" in said)) return "that it is still so";
    const releases = releasesOf(project, said.since);
    return `that ${SAID[said.is]}${!said.confirmed && releases.length > 0 ? ` with ${listed(releases.map(releaseName))}` : ""}`;
  };
  // They may change while this is open, by somebody else or by what the server says of one's own. One's own that has just been
  // answered has another version, and is the same one. Where the board tells of it before the answer has said which it is, it
  // counts as another: to guess would leave the key on one that they did not mean, and what is taken back stays so.
  const answers = answersOf(one);
  const [stood] = useState(answers);
  const nameOf = ({ version }: Mark | Still) => stood.find((was) => store.now(was.version!) === store.now(version!))?.version ?? version;
  const isOther = answers.map(nameOf).join() !== stood.map(({ version }) => version).join();
  // The focus that was on one that went goes to what changes nothing: a key that was meant for it takes no other one back.
  const leave = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    if (isOther && !document.activeElement?.closest("dialog button")) leave.current?.focus();
  });
  // With none left it closes, and says who was first. What was one's own and never came to the board nobody took back.
  const last = useRef(answers);
  useLayoutEffect(() => {
    if (answers.length > 0) last.current = answers;
  });
  const isGone = answers.length === 0;
  useEffect(() => {
    if (!isGone) return;
    close();
    const went = last.current.filter(({ version }) => !isSaidOf(store.now(version!)));
    if (went.length > 0) sayWhoTook(store, shown, one, Math.min(...went.map(({ at }) => Date.parse(at))));
    // Once: what is said is of the moment it went.
  }, [isGone]);
  return (
    <Dialog label={`Take an answer on ${labelOf(one)} back`} close={close}>
      <h2>Take an answer on {labelOf(one)} back</h2>
      <p>It counts for nothing from then on, and stays in the history. What was said before it counts again, and what it had settled is asked again.</p>
      <p role="status">{isOther && "This has changed since you opened it. It stands like this now."}</p>
      <ul className="answers">
        {answers.map((said, nth) => (
          <li key={nameOf(said)}>
            <p><b>{words(said)[0]!.toUpperCase() + words(said).slice(1)}</b><br /><span className="quiet">said by {by(said)}{said === one.mark && one.same && `. With it goes every “still so” said of it, the last by ${by(one.same)}`}</span></p>
            <button type="button" data-first={nth === 0 || undefined} aria-label={`Take it back: ${words(said)}`} onClick={() => (act({ do: "take-back-mark", id, version: said.version! }), close())}>Take it back</button>
          </li>
        ))}
      </ul>
      <div className="acts"><button ref={leave} type="button" onClick={close}>Leave it</button></div>
    </Dialog>
  );
}

/** The texts of one that holds: another wording leaves its mark, and another demand is another requirement in its place. */
function Edit({ id, one, close }: { id: string; one: Requirement; close: () => void }) {
  const { store, act } = useTeam();
  // What it is held against is the text that this one was begun on, which somebody may have changed since.
  const [title, setTitle, titleWas] = useDraft(`${store.team_ref} ${id} title`, one.title.text);
  const [text, setText, textWas] = useDraft(`${store.team_ref} ${id} description`, one.text.text);
  const [is, was] = [{ title: oneLine(title ?? one.title.text), text: (text ?? one.text.text).trim() }, { title: title === undefined ? one.title.text : titleWas, text: text === undefined ? one.text.text : textWas }];
  const isSame = is.title === was.title && is.text === was.text;
  const done = (how: "wording" | "demand") => () => {
    if (!is.title || isSame) return;
    act({
      do: "edit", id, [how]: true,
      ...(is.title !== was.title && { title: { was: was.title, is: is.title } }), ...(is.text !== was.text && { description: { was: was.text, is: is.text } }),
    });
    setTitle(undefined);
    setText(undefined);
    close();
  };
  return (
    <Dialog label={`Edit ${labelOf(one)}`} close={close} wide>
      <div className="composer">
        <h2>Edit {labelOf(one)}</h2>
        <Grows autoFocus className="title" aria-label="Title" maxLength={store.projectLimits?.title} value={title ?? one.title.text} set={(text) => setTitle(text.replace(/\n/g, " "))} />
        <Grows rows={4} aria-label="Text" placeholder="**Bold**, - lists and links work" maxLength={store.projectLimits?.requirement_text} value={text ?? one.text.text} set={setText} />
        <p>{labelOf(one)} is said to be true{one.reads === "in_part" && " in part"}. Does it still ask for the same?</p>
        <footer>
          <button type="button" className="first" disabled={isSame || !is.title} onClick={done("wording")}>The same, in other words</button>
          <button type="button" disabled={isSame || !is.title} onClick={done("demand")}>Something else: make it a new requirement</button>
        </footer>
        <p className="quiet small">A new requirement takes the place of {labelOf(one)} once it holds. Until then both stand here.</p>
      </div>
    </Dialog>
  );
}

const MARKS: [Mark["is"], name: string, says: string][] = [
  ["holds", "It holds", "all of it is true"], ["in_part", "In part", "some of it is true"],
  ["does_not_hold", "It does not hold", "none of it is true"], ["dropped", "Dropped", "it is not asked for any more"],
];
type From = "now" | "date" | "before" | "release";
const FROM: [From, words: string][] = [["now", "today"], ["date", "another day"], ["before", "before all this"]];

/** Says how true a requirement is, and since when. */
export function MarkDialog({ id: asked, of, ...rest }: Opened & { of?: string | undefined }) {
  const { store } = useTeam();
  const shown = useShown();
  const id = store.now(asked);
  // It may be asked for away from its project's page.
  useEffect(() => store.opened(ofProject(onProject(id)!.project)), [store, id]);
  const found = requirementOf(shown.pages, id);
  const project = found && shown.pages.get(found.project);
  if (!project) return null;
  // What was said for a release that is out is answered by what names that release, and stays asked else.
  const open = toConfirm(project, found.one);
  const said = open.find(({ version }) => version === of) ?? open[0];
  // What was being answered for a release that nobody is asked about any more is found here, or it would be nowhere.
  const asks = open.map(({ since }) => releaseOf(since));
  const { does, does_not } = markKeys(store.team_ref, id);
  const left = [does, does_not].some(hasText) ? undefined : [does, does_not].flatMap((key) => writtenOn(`${key} `)).find((release) => !asks.includes(release));
  return <MarkIt id={id} one={found.one} of={said && { mark: said, name: outIn(project, said), isAsked: said.version === of }} left={left} {...rest} />;
}

const hasText = (key: string): boolean => !!draftOf(key)?.text.trim();
const releaseOf = (since: SinceWhen | undefined): string | undefined => (since && "releases" in since ? since.releases.join() : undefined);

type Chosen = Partial<Pick<ActOn<"mark-requirement">, "is" | "since" | "corrects">>;

/** What was said for a release that is out, and whether it is the answer to that which somebody came to give. */
interface Of {
  mark: Mark;
  name: string;
  isAsked: boolean;
}

function MarkIt({ id, one, of, left, at, close }: Opened & { one: Requirement; of: Of | undefined; left: string | undefined }) {
  const { act, store } = useTeam();
  // What was refused, or not sent, is there again.
  // Somebody else's answer meanwhile does not make this one of another release.
  const [release] = useState(of);
  const said = release?.mark;
  const [draft] = useState(release?.isAsked ? releaseOf(said?.since) : left);
  const keys = markKeys(store.team_ref, id, draft);
  const [had] = useState(() => chosen<Chosen>(keys.is));
  const [is, setIs] = useState<Mark["is"] | undefined>(had.is ?? (release?.isAsked || !one.mark ? said : one.mark)?.is);
  const was = said?.is === "in_part" && (release?.isAsked || !one.mark) ? said : one.mark;
  const [does = was?.does ?? "", setDoes] = useDraft(keys.does, was?.does);
  const [not = was?.does_not ?? "", setNot] = useDraft(keys.does_not, was?.does_not);
  const [from, setFrom] = useState<From>(() => {
    // What is said of a release counts from when that came out, and so not at all where something was said since.
    if (release?.isAsked || (said && !one.mark && !had.is)) return "release";
    if (!had.since) return "now";
    return "before" in had.since ? "before" : "date" in had.since ? "date" : JSON.stringify(had.since) === JSON.stringify(said?.since) ? "release" : "now";
  });
  const [date, setDate] = useState(had.since && "date" in had.since ? had.since.date : "");
  /** The mark that was wrong when it was said, whatever somebody else says meanwhile. One on its way has no name yet. */
  const [corrects, setCorrects] = useState(had.corrects !== undefined && had.corrects === one.mark?.version ? had.corrects : undefined);
  const name = useId();
  const refused = useRefusedHere({ is: "mark", id }, undefined, draft);
  const isReady = !!is && (is !== "in_part" || (!!does.trim() && !!not.trim())) && (from !== "date" || isPast(date));
  const since: SinceWhen | undefined = from === "date" ? { date } : from === "before" ? { before: true } : from === "release" ? said?.since : undefined;
  useEffect(() => choose(keys.is, { is, since, corrects } as Chosen), [keys.is, is, JSON.stringify(since), corrects]);
  const leave = () => {
    if (!hasText(keys.does) && !hasText(keys.does_not)) {
      setDoes(undefined);
      setNot(undefined);
      choose(keys.is, undefined);
    }
    close();
  };
  const send = (event: FormEvent | React.KeyboardEvent) => {
    event.preventDefault();
    if (!isReady) return;
    refused.again();
    setDoes(undefined);
    setNot(undefined);
    choose(keys.is, undefined);
    close();
    act({
      do: "mark-requirement", id, is, ...(is === "in_part" && { does: does.trim(), does_not: not.trim() }),
      ...(since && { since }),
      ...(corrects && { corrects }),
    }, { draft });
  };
  const most = store.projectLimits?.mark;
  return (
    <Dialog label={`How true ${labelOf(one)} is`} close={leave} tells={refused.tells} as="picker" at={at}>
      <p className="about-it">{one.label}  {one.title.text}</p>
      {refused.why}
      <form className="mark-it" onSubmit={send} onKeyDown={(event) => isSend(event) && send(event)}>
        <fieldset>
          <legend className="said">How true is it?</legend>
          {MARKS.map(([key, words, says], nth) => (
            <label key={key}><input type="radio" name={`${name} is`} data-first={(is ? is === key : nth === 0) || undefined} checked={is === key} onChange={focused(() => setIs(key))} /><Sign is={key === "does_not_hold" ? "no_longer" : key} />{words} <span className="quiet small">{says}</span></label>
          ))}
        </fieldset>
        {is === "in_part" && (
          <>
            <label>What it does<Grows rows={2} required maxLength={most} value={does} set={setDoes} /></label>
            <label>What it does not<Grows rows={2} required maxLength={most} value={not} set={setNot} /></label>
          </>
        )}
        <div className="since">
          <span aria-hidden="true">Since</span>
          <fieldset className="either">
            <legend className="said">Since when?</legend>
            {[...(release ? [["release", release.name] as const] : []), ...FROM].map(([key, words]) => <label key={key}><input type="radio" name={`${name} since`} checked={from === key} onChange={focused(() => setFrom(key))} />{words}</label>)}
          </fieldset>
        </div>
        {from === "date" && (
          <label>The day, as {today()}<input type="text" inputMode="numeric" autoComplete="off" autoFocus required maxLength={10} aria-invalid={date.length === 10 && !isPast(date)} value={date} onChange={({ target }) => setDate(target.value.trim())} /></label>
        )}
        {one.mark?.version && <label className="tick"><input type="checkbox" checked={!!corrects} onChange={focused((isOn) => setCorrects(isOn ? one.mark?.version : undefined))} /><span className={corrects ? "box done" : "box"} />What was said before was wrong when it was said</label>}
        <button type="submit" className="first" disabled={!isReady}>Say so</button>
      </form>
    </Dialog>
  );
}
/** By the clock that the server goes by. */
const today = (): string => new Date().toISOString().slice(0, 10);
const isPast = (day: string): boolean => {
  const at = Date.parse(`${day}T00:00:00Z`);
  return day.length === 10 && !Number.isNaN(at) && new Date(at).toISOString().startsWith(day) && day <= today();
};
/** Adds a requirement to a project. What is written is kept until it is sent. */
export function AddRequirement({ project, heading: given, close }: { project: string; heading?: string | undefined; close: () => void }) {
  const { act, store } = useTeam();
  const shown = useShown();
  const page = shown.pages.get(project);
  const draft = `${store.team_ref} ${ofProject(project)} new`;
  const [title, setTitle] = useDraft(`${draft} title`);
  const [text, setText] = useDraft(`${draft} description`);
  const headings = [...new Set((page?.requirements ?? []).flatMap(({ heading }) => heading ?? []))];
  // It is kept with the texts, and goes with them.
  const [heading, putHeading] = useState(() => given ?? (title?.trim() || text?.trim() ? chosen<{ heading: string }>(draft).heading : undefined) ?? "");
  const setHeading = (heading: string) => (putHeading(heading), choose(draft, { heading }));
  const refused = useRefusedHere({ is: "add-requirement", project });
  const add = (event: FormEvent | React.KeyboardEvent) => {
    event.preventDefault();
    const name = oneLine(title ?? "");
    if (!name) return;
    refused.again();
    act({ do: "add-requirement", project: ofProject(project), title: name, ...(text?.trim() && { text: text.trim() }), ...(oneLine(heading) && { heading: oneLine(heading) }) });
    setTitle(undefined);
    setText(undefined);
    choose(draft, undefined);
    close();
  };
  const most = store.projectLimits;
  return (
    <Dialog label="Add a requirement" close={close} tells={refused.tells} wide>
      <form className="composer" onSubmit={add} onKeyDown={(event) => isSend(event) && add(event)}>
        <h2>Add a requirement{page && ` to ${page.name}`}</h2>
        {refused.why}
        <Grows autoFocus required className="title" aria-label="Title" placeholder="What is to be true?" maxLength={most?.title} value={title ?? ""} set={(text) => setTitle(text.replace(/\n/g, " "))} />
        <Grows rows={3} aria-label="Text" placeholder="More about it…" maxLength={most?.requirement_text} value={text ?? ""} set={setText} />
        <label className="under-heading">Under the heading<input type="text" autoComplete="off" placeholder="none" maxLength={most?.heading} value={heading} onChange={({ target }) => setHeading(target.value)} /></label>
        {headings.length > 0 && (
          <div className="headings" role="group" aria-label="The headings there are">
            {headings.map((name) => <button key={name} type="button" className="plain" aria-pressed={heading === name} onClick={() => setHeading(heading === name ? "" : name)}>{name}</button>)}
          </div>
        )}
        <footer>
          <span className="quiet small">What you write is kept until you add it.</span><span className="space" />
          <button type="submit" className="first">Add the requirement <Keys keys="mod+Enter" /></button>
        </footer>
      </form>
    </Dialog>
  );
}
