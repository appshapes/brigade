// Home: what waits for the person, their own work, what changed, and where the roadmap stands.

import { useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState, useSyncExternalStore, type MouseEvent, type ReactNode } from "react";
import { useNavigate } from "@tanstack/react-router";
import { inShort } from "../core/marks.ts";
import type { Comment, Given, Item, ItemWhole, AnsweredQuestion, OpenQuestion, OwnerTold, ReleaseName } from "../shapes.ts";
import { questions, useAsks } from "./asks.ts";
import { useFocusBack } from "./back.ts";
import { goesToWhatComes, useStaysNear } from "./focus.ts";
import { asksYou, SaysWho } from "./decision.tsx";
import { follow, linesOf, takenIn, type AskedLine } from "../core/asked.ts";
import { textOf } from "../core/decided.ts";
import { backWords, cameOut, notOut, outWords } from "../core/changed.ts";
import { inTool, lastOf, toolName } from "../core/elsewhere.ts";
import { happened, toldInOne, type ToldOfOne } from "../core/followed.ts";
import { boardsWait } from "../core/workspace.ts";
import { givenAsTheirs, givenAsWait, isNewTo, keptBy, placeOn } from "../core/given.ts";
import { numberSaid, toolSaid } from "../core/in-step.ts";
import { ofProject, onProject } from "../core/named.ts";
import { dayOf, labelOf, releaseName, requirementOf } from "../core/project.ts";
import { hadAsks, hasOthers, isBy, isSeen, looked, lookedAt, newSince, opened, see, stateOf, waitsIn } from "../core/own.ts";
import { countsOf, hasEnded, inWords, isLost, isOf, isWork, lastChanged, personNow, roadmapOf, urgentFirst, waitsOf, written } from "../core/view.ts";
import type { Shown } from "../core/store.ts";
import { Empty, isPlain, useSeen, useWhose } from "./bar.tsx";
import { ToldOfOwners, useToldOfOwners } from "./owners.tsx";
import { useDraft } from "./drafts.ts";
import { FilesOnHome, useFilesWait } from "./files-come.tsx";
import { AsksToBring, useFollowed, useFromTrello } from "./from-trello.tsx";
import { useOnce } from "./once.ts";
import { Icon, type IconName } from "./icons.tsx";
import { notesOn, PutAwayButton, useNotesAway, type Note } from "./notes.tsx";
import { ByBrigade, called, Face, ItemMark, ListMark, listName, numbered, Title, waitWords, Who, whose, Writer } from "./looks.tsx";
import { useToRelease } from "./release.tsx";
import { useLastShown, useShown, useTeam, When } from "./team.tsx";
import { useFollows } from "./timeline.tsx";
import { useOpenItem, useReads, useUi, useWhere } from "./ui.tsx";

const CHANGED = 10;
const READS = 10;
/** How long the lines are filled in their order, in milliseconds: a text that cannot be read does not hold back the others for ever. */
const FILLING = 10_000;
const WAITING = 6;

export function HomePage(): ReactNode {
  const shown = useShown();
  const whose = useWhose();
  // When this page was looked at before, and not now: what changed since stays marked while it is open.
  const [since] = useState(() => lookedAt(whose));
  const newest = useRef("");
  const told = useTold();
  const releases = useMemo(() => toldOfReleases(shown), [shown]);
  newest.current = [...shown.items.map(({ updated_at }) => updated_at), ...told.map(({ at }) => at), ...releases.map(({ at }) => at)].reduce((last, at) => (at > last ? at : last), "");
  useEffect(() => {
    // Whichever is earlier, of the last change that was there and of now: a clock that is ahead, here or at a colleague's,
    // would have what comes next count as seen.
    const seen = () => {
      const now = new Date().toISOString();
      looked(whose, newest.current && newest.current < now ? newest.current : now);
    };
    const inSight = () => document.visibilityState === "visible";
    // A page that loads itself anew behind other tabs has shown nobody anything: only what was in sight, or is now, was seen.
    let was = inSight();
    const now = () => {
      if (was || inSight()) seen();
      was = inSight();
    };
    now();
    addEventListener("pagehide", now);
    document.addEventListener("visibilitychange", now);
    return () => {
      now();
      removeEventListener("pagehide", now);
      document.removeEventListener("visibilitychange", now);
    };
  }, [whose]);
  const mine = useMemo(() => shown.items.filter((item) => isOf(item, shown.you) && !item.kind && isWork(item)), [shown]);
  // What came with a board of another tool is that board's one line, and has one of its own from its first change on.
  const changed = useMemo(() => {
    // And so is what a release alone changed, when it came out or was taken back.
    const withIt = new Set(releases.flatMap(({ with_it = [] }) => with_it));
    const items = shown.items.filter((item) => !item.as_it_came && !withIt.has(item.id)).sort(lastChanged).slice(0, CHANGED);
    const lines = [...releases, ...items.map((item) => ({ at: item.updated_at, item })), ...told.map((board) => ({ at: board.at, board }))];
    return lines.sort((a, b) => (a.at < b.at ? 1 : a.at > b.at ? -1 : 0)).slice(0, CHANGED);
  }, [shown, told, releases]);
  const last = useLastShown();
  const waiting = useWaiting();
  const asked = useAskedOfYou();
  const owners = useOwners();
  const own = useToldOfOwners();
  const files = useFilesWait();
  const boards = useBoardsWait();
  const late = waiting.late + asked.late + owners.late + own.late;
  const take = () => (waiting.take(), asked.take(), owners.take(), own.take());
  const opens = useFocusBack();
  // The page reads no more texts than these: every line below what waits says who did it.
  useReads([...new Set([...waiting.reads, ...changed.flatMap((line) => ("item" in line ? [line.item.id] : []))])]);
  // A question on a project asks somebody before there is any work, and an answer comes to whoever asked. Of what else waits, that page shows nothing.
  if (last.items.length === 0 && asked.all.length === 0 && waiting.said.length === 0 && !boards) return <First shown={last}><News late={asked.late + waiting.answered + own.late} take={take} />{own.told.length > 0 && <Part name="Waiting on you" icon="waits" className="whole" count={own.told.length}><ul className="lines"><ToldOfOwners told={own.told} /></ul></Part>}</First>;
  return (
    <div
      className="page home"
      onFocus={({ target }) => opens(target)}
      onClickCapture={({ target, metaKey, ctrlKey, shiftKey }) => {
        // Safari gives a link that is pressed no focus.
        if (!metaKey && !ctrlKey && !shiftKey && (target as Element).closest("a[data-id]")) opens(target as Element);
      }}
    >
      <h1 className="said">Home</h1>
      <Welcome shown={shown} />
      <News late={late} take={take} />
      <div className="home-parts">
        <div>
          <AskedOfYou shown={asked.shown} all={asked.all} owners={owners} told={own.told} files={files} boards={boards} />
          <Waits {...waiting} />
          <Mine shown={shown} items={mine} />
          <Changed lines={changed} since={since} isEmpty={shown.items.length === 0} />
        </div>
        <div>
          <Goals shown={shown} />
        </div>
      </div>
    </div>
  );
}

/** What came while the page is looked at, for whoever wants it now: nothing on the page moves for it. */
export function News({ late, take }: { late: number; take: () => void }) {
  const takes = () => {
    // The button goes with it, and the focus that was on it would be nowhere.
    goesToWhatComes();
    take();
  };
  return (
    <div className="late" role="status">
      {late > 0 && (
        <button type="button" onClick={takes}><Icon is="up" />{late === 1 ? "Something new for you" : `${late} new things for you`}</button>
      )}
    </div>
  );
}

/** What waits on this person: work, and questions that ask them. One that comes while the page is open is announced, as a comment is. */
function useAskedOfYou(): { shown: Shown; all: AskedLine[]; late: number; take: () => void } {
  const { store } = useTeam();
  const shown = useLastShown();
  const all = useMemo(() => {
    const isYou = (id: string) => personNow(shown, id) === shown.you;
    const work = shown.items.filter(isWork).flatMap((item) =>
      waitsOf(shown, item).flatMap((wait) => (!("member" in wait) || wait.question || !wait.member_id || !isYou(wait.member_id) ? [] : [{ id: item.id, words: wait.for ?? "" }])),
    );
    const asked = (shown.asked ?? []).filter((one) => asksYou(shown, one)).map((one) => ({ id: one.in, words: one.question, question: one.version }));
    return [...asked, ...work];
  }, [shown]);
  // Only its project says where a requirement is.
  const isNew = useIsNew();
  const answered = (shown.replies ?? []).filter((one) => personNow(shown, one.to) === shown.you && isNew(keptBy(one.in), one));
  const unread = [...(shown.asked ?? []).filter((one) => asksYou(shown, one)), ...answered].some((one) => placeOn(shown, one.in) === undefined);
  const projects = unread ? (shown.projects ?? []).map(({ id }) => id).join(" ") : "";
  useEffect(() => projects.split(" ").filter(Boolean).forEach((id) => store.ahead(ofProject(id))), [store, projects]);
  const [taken, setTaken] = useState(() => linesOf(all));
  const isAway = document.visibilityState !== "visible";
  const { lines, news } = follow(taken, all, (id) => store.isSending(id.includes("/") ? (placeOn(shown, id) ?? id) : id), (question) => store.isBack(question));
  const isBehind = isAway && (news > 0 || lines.some(({ is }) => is !== "waits"));
  const next = isBehind ? takenIn(taken, all) : lines;
  if (next !== taken) setTaken(next);
  const [, again] = useReducer((times: number) => times + 1, 0);
  useEffect(() => {
    document.addEventListener("visibilitychange", again);
    return () => document.removeEventListener("visibilitychange", again);
  }, []);
  return { shown, all: next.filter(({ is }) => is !== "gone"), late: isBehind ? 0 : news, take: () => setTaken(takenIn(taken, all)) };
}

interface Owners {
  /** How many questions about who is who the line has: none is no line. */
  asks: number;
  /** There were some the last time: the line has its place from the first moment on, and keeps it when there are none now. */
  hasRoom: boolean;
  isLooking: boolean;
}

/** What an owner of the team is asked about who is who. It comes later than the page: into the place that is kept for it, or announced. */
function useOwners(): Owners & { late: number; take: () => void } {
  const asks = useAsks();
  const whose = useWhose();
  const { item: beside } = useWhere();
  const [hasRoom, setRoom] = useState(() => asks === undefined && hadAsks(whose));
  const [isTaken, setTaken] = useState(false);
  const [, again] = useReducer((times: number) => times + 1, 0);
  useEffect(() => {
    document.addEventListener("visibilitychange", again);
    return () => document.removeEventListener("visibilitychange", again);
  }, []);
  const isAway = document.visibilityState !== "visible";
  const to = !!asks && (isTaken || hasRoom || isAway);
  if (to !== isTaken) setTaken(to);
  // The place is given back when nobody looks, and when the page changes its shape for a work item beside it.
  if (hasRoom && asks !== undefined && isAway) setRoom(false);
  const was = useRef(beside);
  useEffect(() => {
    if (was.current !== beside && asks !== undefined) setRoom(false);
    was.current = beside;
  }, [beside, asks]);
  return { asks: to ? asks : 0, hasRoom, isLooking: hasRoom && asks === undefined, late: asks && !to ? 1 : 0, take: () => setTaken(!!asks) };
}

/** Whether something that the person was given is new to them. */
function useIsNew(): (on: string, given: Pick<Given, "version" | "at" | "by_id"> | undefined) => boolean {
  const whose = useWhose();
  const seen = useSeen();
  const { you } = useShown();
  const [since] = useState(() => newSince(whose));
  return (on, given) => !!given && isNewTo(you, seen[on], since, given);
}

const New = () => <span className="fresh-dot"><span className="said">new</span></span>;

/** What cannot go on until the person has done something about it. Nothing stands here when there is none. */
function AskedOfYou({ shown, all, owners: { asks, hasRoom, isLooking }, told, files, boards }: { boards: ReturnType<typeof useBoardsWait>; shown: Shown; all: AskedLine[]; owners: Owners; told: readonly OwnerTold[]; files: ReturnType<typeof useFilesWait> }) {
  const isNew = useIsNew();
  if (all.length === 0 && asks === 0 && !hasRoom && told.length === 0 && files.lines.length === 0 && !boards) return null;
  const isFresh = ({ id, words, question, is }: AskedLine): boolean => {
    if (is !== "waits") return false;
    if (question) return isNew(keptBy(id), shown.asked?.find(({ version }) => version === question));
    const item = shown.byId.get(id);
    return !!item && isNew(id, givenAsWait(item, shown.you, words));
  };
  const waits = asks + told.length + files.waits + (boards ? 1 : 0) + all.filter(({ is }) => is === "waits").length;
  return (
    <Part name="Waiting on you" icon="waits" className="whole" count={isLooking || waits === 0 ? undefined : withNew(waits, all.filter(isFresh).length)}>
      <ul className="lines">
        <ToldOfOwners told={told} />
        {boards && <BoardsWait {...boards} />}
        {files.lines.map((line) => <FilesOnHome key={line.boards.join(" ")} line={line} />)}
        {asks > 0 ? <Ask asks={asks} /> : hasRoom && <AskRoom>{isLooking ? "Looking for questions about who is who…" : waits > 0 ? "No questions about who is who." : "Nothing waits on you."}</AskRoom>}
        {all.map((line) => (line.question ? <Question key={line.key} shown={shown} line={line} version={line.question} fresh={isFresh(line)} /> : <Waited key={line.key} shown={shown} line={line} fresh={isFresh(line)} />))}
      </ul>
    </Part>
  );
}

function Waited({ shown, line: { id, words, is }, fresh }: { shown: Shown; line: AskedLine; fresh: boolean }) {
  const item = shown.byId.get(id);
  return item && (
    <Row item={item} fresh={fresh}>
      <Face name={item.assignee} id={item.assignee_id} />
      <span className="change">
        <Title item={item}><span className="number">{numbered(item)}</span> {item.title}</Title>
        <span className="small cut">{is === "over" ? <span className="quiet">waits on you no longer</span> : words ? <><span className="quiet">for:</span> {words}</> : <span className="quiet">and nobody said for what</span>}</span>
      </span>
      {fresh && <New />}
      <span className="quiet small end">{called(shown, item.assignee) ?? "Nobody's"}</span>
    </Row>
  );
}

/** It goes when somebody else answers, and leaves the focus to its line. */
function Answer({ words, open, took }: { words: string; open: () => void; took: () => void }) {
  return <button ref={useStaysNear<HTMLButtonElement>(took)} type="button" className="end" aria-haspopup="dialog" aria-label={`Answer: ${words}`} onClick={open}>Answer</button>;
}

/** A question that asks them, on whatever it is, and the way to answer it from here. */
function Question({ shown, line: { id: place, words, is }, version, fresh }: { shown: Shown; line: AskedLine; version: string; fresh: boolean }) {
  const ui = useUi();
  const whose = useWhose();
  const { team } = useWhere();
  const navigate = useNavigate();
  // It is gone from the board once it is answered, and its line says so for as long as somebody looks at it.
  const now = shown.asked?.find((one) => one.version === version);
  const [asked, setAsked] = useState<OpenQuestion | undefined>(now);
  if (now && now !== asked) setAsked(now);
  const { store } = useTeam();
  const id = placeOn(shown, place);
  const item = id === undefined ? undefined : shown.byId.get(id);
  const { project, requirement } = (id === undefined ? undefined : onProject(id)) ?? {};
  // What a requirement is called is read with its project, for as long as the line is there.
  useEffect(() => (project ? store.opened(ofProject(project)) : undefined), [store, project]);
  const one = id !== undefined && requirement ? requirementOf(shown.pages, id)?.one : undefined;
  const [isTaken, setTaken] = useState(false);
  const says = (
    <>
      {isTaken && id !== undefined && <SaysWho on={id} version={version} said={() => setTaken(false)} />}
      <Writer shown={shown} name={asked?.by} id={asked?.by_id} />
      <span className="change">
        {item ? <Title item={item}><span className="number">{numbered(item)}</span> {item.title}</Title> : <span className="title">{one ? <><span className="number">{labelOf(one)}</span> {one.title.text}</> : project ? shown.projects?.find((one) => one.id === project)?.name : "A requirement"}</span>}
        <span className="small cut the-asked">
          {is === "over" ? <span className="quiet">asks you no longer</span> : <><Who shown={shown} name={asked?.by} id={asked?.by_id} isPlain /> <span className="quiet">asks{asked?.needed_by && `, by ${dayOf(asked.needed_by, "short")}`}:</span> {words}</>}
        </span>
      </span>
      {fresh && <New />}
    </>
  );
  const answer = is === "waits" && id !== undefined && <Answer words={words} took={() => setTaken(true)} open={() => (opened(whose, keptBy(place), [version]), ui.setOver({ is: "answer", id, version }))} />;
  if (item) return <Row item={item} act={answer} fresh={fresh}>{says}</Row>;
  if (!project) return <li><div className="room">{says}</div></li>;
  const address = `projects/${project}${requirement ? `#${requirement}` : ""}`;
  return (
    <li className={answer ? "has-act" : undefined}>
      <a
        href={`/app/${team}/${address}`} className={fresh ? "fresh" : undefined}
        onClick={(event) => {
          if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
          event.preventDefault();
          void navigate({ href: `/app/${team}/${address}` });
        }}
      >{says}</a>
      {answer}
    </li>
  );
}

/** What somebody else answered to a question of theirs, wherever it stands. It goes once they have opened it. */
function Answered({ shown, one: { in: place, version, at, by, by_id, by_session, words }, isNew }: { shown: Shown; one: AnsweredQuestion; isNew: boolean }) {
  const { team } = useWhere();
  const navigate = useNavigate();
  const ui = useUi();
  const seeks = () => ui.seekAnswer({ in: place, version });
  const { store } = useTeam();
  const id = placeOn(shown, place);
  const item = id === undefined ? undefined : shown.byId.get(id);
  const { project, requirement } = (id === undefined ? undefined : onProject(id)) ?? {};
  useEffect(() => (project ? store.opened(ofProject(project)) : undefined), [store, project]);
  const need = id !== undefined && requirement ? requirementOf(shown.pages, id)?.one : undefined;
  const says = (
    <>
      <Writer shown={shown} name={by} id={by_id} />
      <span className="change">
        {item ? <Title item={item}><span className="number">{numbered(item)}</span> {item.title}</Title> : <span className="title">{need ? <><span className="number">{labelOf(need)}</span> {need.title.text}</> : project ? shown.projects?.find((one) => one.id === project)?.name : "A requirement"}</span>}
        <span className="quiet small cut in-two">{by_session && "A session of "}<Who shown={shown} name={by} id={by_id} isWhole /> {by_session ? "decided what you asked" : "answered you"}: “{inShort(words)}”</span>
      </span>
      {isNew && <New />}
      <span className="quiet small end"><When at={at} /></span>
    </>
  );
  if (item) return <Row item={item} fresh={isNew} isRead={!isNew} seeks={seeks}>{says}</Row>;
  if (!project) return <li><div className="room">{says}</div></li>;
  const address = `projects/${project}${requirement ? `#${requirement}` : ""}`;
  return <li><a href={`/app/${team}/${address}`} className="fresh" onClick={(event) => isPlain(event) && (event.preventDefault(), seeks(), void navigate({ href: `/app/${team}/projects/${project}` }))}>{says}</a></li>;
}

/** One that waits: the last comment on a work item of theirs, or wherever it is one that is for them or an answer to them. */
interface Line {
  /** The work item's id, or for a note or an answer its own name. */
  key: string;
  /** What it is on, unless that is a project or a requirement. */
  item: Item | undefined;
  /** By when it stands among the others of its kind. */
  at: string;
  isNew: boolean;
  last?: Comment;
  note?: Note;
  /** Somebody else's answer to a question of theirs. */
  reply?: AnsweredQuestion;
}
/** What the one line of a work item says: the last comment, or the answer where that is the same or came after it. */
const later = (last: Comment | undefined, reply: AnsweredQuestion | undefined): Pick<Line, "last" | "reply"> => ({
  ...(last && { last }), ...(reply && (!last || last.decision?.version === reply.version || reply.at > last.at) && { reply }),
});
/** What is new stands first, and the newest of each first. */
const inTurn = (a: Pick<Line, "isNew" | "at">, b: Pick<Line, "isNew" | "at">): number => Number(b.isNew) - Number(a.isNew) || (a.at < b.at ? 1 : a.at > b.at ? -1 : 0);

interface Waiting {
  said: Line[];
  /** How many lines the page has room for, whatever comes of them, so that nothing under them moves. */
  room: number;
  isLooking: boolean;
  /** So many are in sight, and the others are folded away until somebody asks for them. */
  most: number;
  unfold: () => void;
}

/**
 * What somebody else is waiting for. The page is there at once and stands still under the pointer: it has room for the lines,
 * which are filled in from the first one on. What comes after that is announced over the page, and taken in when the person
 * asks for it, or is not looking.
 */
function useWaiting(): Waiting & { reads: string[]; late: number; answered: number; take: () => void } {
  const { store } = useTeam();
  const shown = useLastShown();
  const { you } = shown;
  const whose = useWhose();
  const seen = useSeen();
  const { item: beside } = useWhere();
  const [, again] = useReducer((times: number) => times + 1, 0);
  useEffect(() => store.subscribe(again), [store]);

  // The lines on the page, in their order: each stays where it is until nobody waits there any more.
  const [taken, setTaken] = useState<readonly string[]>([]);
  const isTaken = (id: string) => taken.includes(id);
  const [most, setMost] = useState(WAITING);

  // The person's own work items in which a comment may wait. One that ended asks nothing of who has never seen it. The one that is
  // open keeps its line for as long as it is.
  const own = useMemo(() => {
    const isOne = (item: Item) => isOf(item, you) && item.comments > 0 && (!hasEnded(item) || !!seen[item.id]) && !item.id.startsWith("new-");
    return shown.items.filter((item) => isOne(item) && (item.id === beside || !isSeen(item, seen[item.id]))).sort(lastChanged);
  }, [shown, you, seen, beside]);
  // What is for them stands on the board's rows, with everything but its words.
  const away = useNotesAway();
  const notes = useMemo(() => notesOn(shown.items, you, away, seen), [shown, you, away, seen]);
  // An answer to what they asked in the app is theirs wherever it stands, and new until they have opened it: in a browser that is new
  // to them, that is every one since a week before.
  const [since] = useState(() => newSince(whose));
  const replies = useMemo(() => (shown.replies ?? []).flatMap((reply): (Line & { reply: AnsweredQuestion })[] => {
    const item = reply.in.startsWith("items/") ? shown.byId.get(keptBy(reply.in)) : undefined;
    if (personNow(shown, reply.to) !== you || (!item && reply.in.startsWith("items/"))) return [];
    return [{ key: `reply:${reply.version}`, item, at: reply.at, isNew: isNewTo(you, seen[keptBy(reply.in)], since, reply), reply }];
  }), [shown, you, seen, since]);
  // On a work item of their own it has the one line that a comment there has: whichever of the two is the later stands in it.
  const isOwn = ({ item }: Pick<Line, "item">) => !!item && own.includes(item);
  const newestOn = (id: string) => replies.find(({ item, isNew }) => isNew && item?.id === id);
  // All of them are read, ten at a time. One in which nothing waits is out of `own` then, and is not read again until it changes.
  const [atOnce, setAtOnce] = useState(READS);
  const unread = own.filter(({ id }) => !store.whole(id) && !store.isMissing(id));
  const reads = own.filter((item) => store.whole(item.id) || unread.slice(0, atOnce).includes(item));
  // What was there when the page was opened is no news, however late it is read.
  const [atFirst] = useState(() => new Map(own.map((item) => [item.id, stateOf(item, item.comments)])));
  const [notesAtFirst] = useState(() => new Set(notes.map(({ key }) => key)));
  const [repliesAtFirst] = useState(() => new Set(replies.filter((line) => line.isNew && !isOwn(line)).map(({ key }) => key)));
  const isOld = ({ key, item, note }: Line) => (key.startsWith("reply:") ? repliesAtFirst.has(key) : note ? notesAtFirst.has(note.key) : !!item && atFirst.get(item.id) === stateOf(item, item.comments));

  const before = useRef(new Map<string, Pick<Line, "last" | "reply">>());
  const nothing: ItemWhole[] = [];
  // Where a line was that the person put away, for when they take that back.
  const were = useRef(new Map<string, number>());
  const comments = own.flatMap((item): Line[] => {
    const whole = store.whole(item.id);
    if (!whole) return [];
    const last = waitsIn(whole.comments, seen[item.id], you, shown.people);
    const replied = newestOn(item.id)?.reply;
    const line = { key: item.id, item, at: item.updated_at };
    // A comment in the work item that is open is before the person's eyes already, unless its line was there first: that stays
    // under the pointer, though it was seen the moment it was opened, until that work item is left or answered.
    if (item.id === beside) {
      const was = isTaken(item.id) ? before.current.get(item.id) : undefined;
      const had = was && (last ?? was.last);
      const reply = replied ?? was?.reply;
      const at = whole.comments.findLastIndex((one) => (one.at === had?.at && one.text === had.text) || (!!reply && one.decision?.version === reply.version));
      return was && at >= 0 && !whole.comments.slice(at + 1).some((one) => isBy(one, you)) ? [{ ...line, ...later(had, reply), isNew: !!last }] : [];
    }
    if (last || replied) return [{ ...line, ...later(last, replied), isNew: true }];
    nothing.push(whole);
    return [];
  });
  // One that came to the work item that is open is before their eyes, and gets its line when that is left.
  const forYou = notes.filter(({ key, item }) => item.id !== beside || isTaken(key) || notesAtFirst.has(key) || were.current.has(key)).map((note): Line => ({ key: note.key, item: note.item, at: note.at, note, isNew: note.isNew }));
  // One that is open beside the page keeps its line until it is left, as a comment does.
  const answers = replies.filter((line) => !isOwn(line) && (line.item && line.item.id === beside ? isTaken(line.key) : line.isNew));
  const said = [...comments, ...forYou, ...answers].sort(inTurn);

  // The lines in sight are certain before everything is read: whatever is read later is older, and goes to those folded away.
  const [next] = unread;
  const certain = next ? said.filter((line) => (line.key !== line.item?.id ? inTurn(line, { isNew: true, at: next.updated_at }) < 0 : own.indexOf(line.item!) < own.indexOf(next))) : said;
  const isKnown = !next || certain.length > WAITING;
  const isAllRead = !next;
  const all = said.map(({ key }) => key);
  // How many lines there is room for while something is still read: only where others have written more than was seen can one
  // wait. And whether the lines are filled in their order.
  const [room, setRoom] = useState(() => Math.min(own.filter((item) => hasOthers(item, seen[item.id], you) || !!newestOn(item.id)).length + notes.length + repliesAtFirst.size, WAITING));
  const [isFilling, setFilling] = useState(true);
  const lines = taken.flatMap((id) => said.find(({ key }) => key === id) ?? []);
  // One that is put back stands where it stood, and one that they have opened already is no news: neither is announced.
  const quiet = said.filter(({ key, note, isNew }) => note && !isTaken(key) && (were.current.has(key) || (!isNew && !notesAtFirst.has(key)))).map(({ key }) => key);
  const older = said.filter((line) => !isTaken(line.key) && !quiet.includes(line.key) && isOld(line)).map(({ key }) => key);
  const ready = isFilling ? older.filter((id) => certain.some(({ key }) => key === id)) : older;
  // They go where there is room for them, or to those folded away under a line that is there already.
  const joining: string[] = [];
  for (const id of ready) {
    const nth = lines.length + joining.length;
    if (room > 0 && (nth < room || nth >= most)) joining.push(id);
  }
  const news = all.filter((id) => !isTaken(id) && !joining.includes(id) && !quiet.includes(id) && (ready.includes(id) || !older.includes(id)));
  const isFirst = useRef(true);
  useLayoutEffect(() => {
    // What is gone is no more on the page, and is announced when it comes back. So is what came to a line that is folded away.
    const isNews = (id: string) => {
      const at = lines.findIndex(({ key }) => key === id);
      const last = lines[at]?.last;
      return at >= most && !!last && before.current.get(id)?.last?.at !== last.at;
    };
    const isAway = document.visibilityState !== "visible";
    // What is known already is there from the first moment on, and needs no room.
    const isThere = isFirst.current && isKnown;
    isFirst.current = false;
    const to = isThere || isAway ? all : [...taken.filter((id) => all.includes(id) && !isNews(id)), ...joining];
    if (to !== all) {
      taken.forEach((id, at) => id.includes(" ") && !all.includes(id) && were.current.set(id, at));
      for (const id of quiet) to.splice(were.current.get(id) ?? to.length, 0, id);
    }
    for (const id of to) were.current.delete(id);
    before.current = new Map(comments.map((line) => [line.key, line]));
    see(whose, nothing, you, store.isAsRead, shown.people, false);
    if (to.join() !== taken.join()) setTaken(to);
    if (isFilling && isKnown) setFilling(false);
    if (room > 0 && isAllRead && (isAway || isThere)) setRoom(0);
  });
  useEffect(() => {
    if (!isFilling) return;
    const end = setTimeout(() => setFilling(false), FILLING);
    return () => clearTimeout(end);
  }, [isFilling]);
  // Ten that cannot be read, or are slow, do not keep the ones behind them from being read.
  const stuck = unread.length > atOnce ? unread.slice(0, atOnce).map(({ id }) => id).join() : "";
  useEffect(() => {
    if (!stuck) return;
    const more = setTimeout(() => setAtOnce(atOnce + READS), FILLING);
    return () => clearTimeout(more);
  }, [stuck, atOnce]);
  useEffect(() => {
    document.addEventListener("visibilitychange", again);
    return () => document.removeEventListener("visibilitychange", again);
  }, []);
  // The page changes its shape when a work item opens beside it, and gives back the room that nothing came to.
  const was = useRef(beside);
  useEffect(() => {
    if (was.current !== beside && isAllRead) setRoom(0);
    was.current = beside;
  }, [beside]);

  return {
    // A line is there before its words are.
    reads: [...reads.map(({ id }) => id), ...said.filter(({ note }) => note).slice(0, Math.max(most, READS)).flatMap(({ item }) => item?.id ?? [])],
    room,
    isLooking: room > 0 && !isAllRead,
    said: lines,
    // Nothing is announced before the lines in sight are there.
    late: isFilling ? 0 : news.length,
    answered: isFilling ? 0 : said.filter(({ key, reply }) => reply && news.includes(key)).length,
    // What is new stands first, so that nobody has to look for it among what is folded away.
    take: () => {
      setTaken([...news, ...taken]);
      if (most > WAITING) setMost(most + news.length);
    },
    most,
    // What is read after that is folded away again, under a line that has its room.
    unfold: () => {
      setMost(lines.length);
      if (!isAllRead) setRoom(lines.length);
    },
  };
}

function Part({ name, icon, count, to, all, className, children }: { name: string; icon: IconName; className?: string; count?: ReactNode; to?: string; all?: string; children: ReactNode }) {
  const { team } = useWhere();
  const navigate = useNavigate();
  return (
    <section className={className ? `part ${className}` : "part"} aria-label={name}>
      <header>
        <Icon is={icon} />
        <h2>{name} {count !== undefined && <span className="quiet">{count}</span>}</h2>
        {to && (
          <a
            href={`/app/${team}/${to}`} className="quiet-link"
            onClick={(event) => {
              if (!isPlain(event)) return;
              event.preventDefault();
              void navigate({ href: `/app/${team}/${to}` });
            }}
          >{all}</a>
        )}
      </header>
      {children}
    </section>
  );
}

/** Nothing stands here when nobody waits. */
function Waits({ said, room, isLooking, most, unfold }: Waiting) {
  const shown = useShown();
  const { store } = useTeam();
  const count = said.length;
  if (count === 0 && room === 0) return null;
  const inSight = Math.min(said.length, most);
  return (
    <Part name="Comments and answers" icon="empty" className="waits-for" count={isLooking || count === 0 ? undefined : withNew(count, said.filter(({ isNew }) => isNew).length)}>
      <ul className="lines">
        {said.slice(0, most).map(({ item, reply, ...line }) => (reply ? <Answered key={line.key} shown={shown} one={reply} isNew={line.isNew} /> : item && <Said key={line.key} shown={shown} line={{ ...line, item }} all={store.whole(item.id)?.comments} />))}
        {said.length > most ? (
          <li className="last"><button type="button" className="plain more" onClick={unfold}>Show {said.length - most} more<Icon is="open" /></button></li>
        ) : room > 0 && <li className="last quiet small">{isLooking ? "Looking for comments and answers…" : count > 0 ? "Nothing else to read." : "Nothing to read."}</li>}
        {Array.from({ length: Math.max(0, room - inSight) }, (_, nth) => <li key={nth} className="room" aria-hidden="true" />)}
      </ul>
    </Part>
  );
}

const withNew = (count: number, fresh: number): string => (fresh === 0 ? `${count}` : fresh === count ? `${fresh} new` : `${count}, ${fresh} new`);

function Said({ shown, line: { item, last, note, isNew }, all }: { shown: Shown; line: Line & { item: Item }; all: readonly Comment[] | undefined }) {
  const one = last ?? all?.find(({ version }) => version === note?.version);
  const by = one ? one.by : shown.people.find(({ id }) => id === note?.by_id)?.name;
  const isOwn = !!note && note.by_id === shown.you;
  const who = called(shown, by, one?.theirs) ?? "Somebody";
  return (
    <Row item={item} note={note?.key} isRead={!isNew} act={note && <PutAwayButton note={note.key} className="end" what={isOwn ? `your note on ${numbered(item)}` : `the note of ${who} on ${numbered(item)}`} />}>
      <Writer shown={shown} name={by} id={one ? one.by_id : note?.by_id} theirs={one?.theirs} />
      <span className="change">
        <Title item={item}><span className="number">{numbered(item)}</span> {item.title}</Title>
        <span className="quiet small cut">{isOwn ? <b>{one?.session ? "Your session’s note:" : "Your note:"}</b> : <><Who shown={shown} name={by} id={one ? one.by_id : note?.by_id} theirs={one?.theirs} />{note && " for you:"}</>} {one && `“${inShort(textOf(one, all ?? [], (name, id) => whose(shown, name, id)!))}”`}</span>
      </span>
      {isNew && <New />}
      <span className="quiet small end"><When at={one?.at ?? note!.at} /></span>
    </Row>
  );
}

function Ask({ asks }: { asks: number }) {
  const { team } = useWhere();
  const navigate = useNavigate();
  return (
    <li className="asked">
      <a href={`/app/${team}/people`} onClick={(event) => isPlain(event) && (event.preventDefault(), void navigate({ to: "/$team/people", params: { team } }))}>
        <AskWords asks={asks} />
      </a>
    </li>
  );
}
/** Its number is not known while its place is held, and the line breaks sooner with some: it is as high as with the widest of them, which stand in it unseen. */
const AskWords = ({ asks }: { asks: number }) => (
  <><Icon is="people" /><span className="change"><span className="title counted" data-one={questions(1)} data-many={questions(20)}><span>{questions(asks)}</span></span><span className="quiet small">Until you answer, names on the board can read “name not confirmed”.</span></span><span className="end"><Icon is="next" /></span></>
);

/** The place of that line while it is not there: as high as the line is at every width, because the line itself holds it open, unseen. */
function AskRoom({ children }: { children: string }) {
  return <li className="asked as-high"><a aria-hidden="true"><AskWords asks={1} /></a><span className="quiet small">{children}</span></li>;
}

const MINE = 8;

/** The list it is in, or what it waits on: that says more of what can be done with it now. */
function Where({ shown, item }: { shown: Shown; item: Item }) {
  const waits = waitWords(shown, item);
  if (!waits) return <span className="quiet small end">{listName(shown, item.list)}</span>;
  const isAsked = waitsOf(shown, item).some((wait) => isLost(shown, wait));
  return <span className={isAsked ? "warn small end cut waits" : "quiet small end cut waits"} title={`Waits on ${waits}`}><Icon is="waits" /><span className="said">Waits on </span>{waits}</span>;
}

/** The person's own work: what is urgent, or this short list could leave it out; then what somebody else gave them and they have not opened; then what is
    furthest along, for that is what they are at. */
function Mine({ shown, items }: { shown: Shown; items: Item[] }) {
  const lists = shown.lists.filter(({ key }) => items.some(({ list }) => list === key)).reverse();
  const past = items.filter(({ list }) => !shown.lists.some(({ key }) => key === list));
  const isNew = useIsNew();
  const isFresh = (item: Item) => isNew(item.id, givenAsTheirs(item, shown.you));
  // One that is opened keeps its place for as long as the page is there: nothing goes from under the pointer.
  const wasNew = useRef(new Set<string>());
  for (const item of items) if (isFresh(item)) wasNew.current.add(item.id);
  const all = [...lists.flatMap(({ key }) => items.filter(({ list }) => list === key).sort((a, b) => (a.place < b.place ? -1 : 1))), ...past];
  const inTurn = urgentFirst([...all.filter(({ id }) => wasNew.current.has(id)), ...all.filter(({ id }) => !wasNew.current.has(id))]);
  const unseen = inTurn.slice(MINE).filter(isFresh).length;
  const isAllOff = items.length === 0 && shown.items.some((item) => isOf(item, shown.you) && !item.kind && item.stands === "later");
  return (
    <Part name="Your work" icon="mine" count={withNew(items.length, items.filter(isFresh).length)} to={`board${written({ assignee: shown.you })}`} all="On the board">
      {items.length === 0 ? <Empty icon="check" title={isAllOff ? "All your work is put off" : "Nothing is assigned to you"}><p className="quiet">{isAllOff ? "What you take up again stands here." : "What somebody assigns to you stands here."}</p></Empty> : (
        <ul className="lines">
          {inTurn.slice(0, MINE).map((item) => (
            <Row key={item.id} item={item} fresh={isFresh(item)}>
              <ItemMark shown={shown} item={item} /><span className="number">{numbered(item)}</span><Title item={item}>{item.title}</Title>
              {isFresh(item) && <New />}
              <Where shown={shown} item={item} />
            </Row>
          ))}
          {items.length > MINE && <li className="quiet small more">{items.length - MINE} more on the board{unseen > 0 && `, ${unseen} new`}</li>}
        </ul>
      )}
    </Part>
  );
}

/** `act`: a button of its own beside the way to the item. `note`: the comment that the line is of. */
function Row({ item, children, fresh, act, note, isRead, seeks }: { item: Item; children: ReactNode; fresh?: boolean; act?: ReactNode; note?: string | undefined; isRead?: boolean; seeks?: () => void }) {
  const open = useOpenItem();
  const { store } = useTeam();
  const { item: beside } = useWhere();
  return (
    <li className={[act && "has-act", isRead && "is-read"].filter(Boolean).join(" ") || undefined} data-row={note && item.id} data-note={note}>
      <a
        href={open.address(item.id)} data-id={item.id} className={fresh ? "fresh" : undefined} aria-current={beside === item.id || undefined}
        onClick={(event) => (isPlain(event) && seeks?.(), open.click(event, item.id))} onPointerEnter={() => store.ahead(item.id)}
      >{children}</a>
      {act}
    </li>
  );
}

const NONE: ToldOfOne[] = [];
/** What happened to the boards of another tool, for whom that is on. */
function useTold(): ToldOfOne[] {
  const isOn = useFollows();
  const { told = NONE } = useFollowed() ?? {};
  return useMemo(() => (isOn ? toldInOne(told.filter((one) => happened(one))) : NONE), [isOn, told]);
}

/** The boards that wait on Trello for the yes of an owner, and who looks is one. */
function useBoardsWait(): ReturnType<typeof boardsWait> {
  const isYours = useFromTrello();
  const answer = useFollowed();
  return isYours && answer ? boardsWait(answer) : undefined;
}
function BoardsWait({ title, says }: { title: string; says: string }) {
  const { team } = useWhere();
  const navigate = useNavigate();
  return (
    <li className="asked">
      <a href={`/app/${team}/trello`} onClick={(event) => isPlain(event) && (event.preventDefault(), void navigate({ to: "/$team/trello", params: { team: team! } }))}>
        <Icon is="board" /><span className="change"><span className="title">{title}</span><span className="quiet small">{says}</span></span><Icon is="next" />
      </a>
    </li>
  );
}

type ToldOfRelease = Omit<NonNullable<ReleaseName["taken_back"]>, "had_carried"> & { release: ReleaseName; title: string; /** What is said of its work, and in place of a name where nobody is known. */ of: string; there: string };
const toldOfReleases = (shown: Shown): ToldOfRelease[] =>
  (shown.projects ?? []).flatMap(({ releases = [] }) => releases).flatMap((release) => {
    const { taken_back: back, came_out: out } = release;
    const name = releaseName(release);
    return [
      ...(back ? [{ ...back, release, title: notOut(name), of: backWords(shown, back), there: "Taken back" }] : []),
      ...(out ? [{ ...out, release, title: cameOut(name), of: outWords(out), there: "Out" }] : []),
    ];
  });

type ChangedLine = { at: string } & ({ item: Item } | { board: ToldOfOne } | ToldOfRelease);
/** What changed last, one line for each work item, one for a board of another tool and one for a release that came out or was taken back. Those that changed since the last look are marked. */
function Changed({ lines, since, isEmpty }: { lines: ChangedLine[]; since: string | undefined; isEmpty: boolean }) {
  // What came with a board is told of once the server has said what happened to that board.
  const isOn = useFollows();
  const isHeard = useFollowed() !== undefined;
  const { store } = useTeam();
  const shown = useShown();
  const { you } = shown;
  const [, again] = useReducer((times: number) => times + 1, 0);
  useEffect(() => store.subscribe(again), [store]);
  // What the person did is nothing new to them, but what a session of theirs did is. Who it was is known once it is read.
  const isFresh = (item: Item) => {
    const last = lastOf(store.whole(item.id)?.history);
    return since !== undefined && !!last && last.at > since && !last.theirs?.old && !isBy(last, you);
  };
  const isNews = (line: ChangedLine) =>
    "item" in line ? isFresh(line.item) : since !== undefined && line.at > since && ("release" in line ? !isBy(line, you) : personNow(shown, line.board.by) !== you);
  const fresh = lines.filter(isNews).length;
  return (
    <Part name="What changed" icon="comment" count={fresh > 0 ? `${fresh}${fresh === CHANGED ? " or more" : ""} since you last looked` : undefined} to="board?sort=changed&state=all" all="All of it">
      {lines.length > 0 ? <ul className="lines changes">{lines.map((line) => ("item" in line ? <Change key={line.item.id} item={line.item} fresh={isNews(line)} /> : "release" in line ? <ReleaseLine key={line.release.id} line={line} fresh={isNews(line)} /> : <BoardLine key={line.board.id} board={line.board} fresh={isNews(line)} />))}</ul>
        : isEmpty ? <Empty icon="empty" title="The board is empty"><p className="quiet">Add the first work item with C.</p></Empty>
        : (isHeard || !isOn) && <Empty icon="comment" title="Nothing has changed here yet" />}
    </Part>
  );
}

/** A release that came out or was taken back, with what became of its work, which leads to it. */
function ReleaseLine({ line, fresh }: { line: ToldOfRelease; fresh: boolean }) {
  const shown = useShown();
  const to = useToRelease();
  const { release, title, of, there, by, by_id, theirs } = line;
  return (
    <li>
      <a {...to(release.id)} className={fresh ? "fresh" : undefined}>
        <Writer shown={shown} name={by} id={by_id} theirs={theirs} />
        <span className="change">
          <span className="title">{title}</span>
          <span className="quiet small cut">{!by && theirs ? `${there} ${inTool(theirs.tool)}` : <Who shown={shown} name={by} id={by_id} theirs={theirs} />}{of && ` · ${of}`}</span>
        </span>
        {fresh && <New />}
        <span className="quiet small end"><When at={line.at} /></span>
      </a>
    </li>
  );
}

/** A board of another tool, which leads to its page. */
function BoardLine({ board, fresh }: { board: ToldOfOne; fresh: boolean }) {
  const { team } = useWhere();
  const navigate = useNavigate();
  const shown = useShown();
  const by = personNow(shown, board.by);
  const name = shown.people.find(({ id }) => id === by)?.name;
  const page = board.tool === "jira" ? "jira" : "trello";
  return (
    <li>
      <a href={`/app/${team}/${page}`} className={fresh ? "fresh" : undefined} onClick={(event) => isPlain(event) && (event.preventDefault(), void navigate({ to: `/$team/${page}`, params: { team: team! } }))}>
        <Writer shown={shown} name={name} id={by} />
        <span className="change">
          <span className="title">{board.name}, from {toolName(board.tool)}</span>
          <span className="quiet small cut"><Who shown={shown} name={name} id={by} /> {happened(board)}</span>
        </span>
        {fresh && <New />}
        <span className="quiet small end"><When at={board.at} /></span>
      </a>
    </li>
  );
}

function Change({ item, fresh }: { item: Item; fresh: boolean }) {
  // The line stands with what the board says; who did what comes when it is read.
  const { store } = useTeam();
  const shown = useShown();
  const whole = useSyncExternalStore(store.subscribe, () => store.whole(item.id));
  const last = lastOf(whole?.history);
  const comment = whole?.comments.at(-1);
  const what = last && (last.what === "commented" && comment ? `“${inShort(textOf(comment, whole?.comments ?? [], (name, id) => whose(shown, name, id)!))}”` : last.what);
  return (
    <Row item={item} fresh={fresh}>
      <Writer shown={shown} name={last?.by} id={last?.by_id} theirs={last && numberSaid(last) ? undefined : last?.theirs} />
      <span className="change">
        <Title item={item}><span className="number">{numbered(item)}</span> {item.title}</Title>
        <span className="quiet small cut">{last ? (numberSaid(last) ? <ByBrigade did={numberSaid(last)!} /> : toolSaid(last) ?? <><Who shown={shown} name={last.by} id={last.by_id} theirs={last.theirs} /> {what}</>) : whole === undefined ? " " : ""}</span>
      </span>
      {fresh && <New />}
      <span className="quiet small end"><When at={item.updated_at} /></span>
    </Row>
  );
}

const GOALS = 8;

function Goals({ shown }: { shown: Shown }) {
  const { under, parts } = roadmapOf(shown);
  const goals = shown.roadmap.flatMap((id) => shown.byId.get(id) ?? []).filter(isWork);
  return (
    <Part name="Roadmap" icon="goal" count={goals.length} to="roadmap" all="All of it">
      {goals.length === 0 ? <Empty icon="goal" title={parts.later.length > 0 ? "All of the roadmap is put off" : "The roadmap is empty"}><p className="quiet">A roadmap item is a goal with work items under it.</p></Empty> : (
        <ul className="lines goals">
          {goals.slice(0, GOALS).map((item) => {
            const counts = countsOf(under.get(item.id) ?? []);
            const all = (under.get(item.id)?.length ?? 0) - counts.dropped;
            const words = under.has(item.id) ? inWords(counts) : "Nothing under it";
            return (
              <Row key={item.id} item={item}>
                <span className="title">{item.title}</span>
                <span className="far">
                  <progress max={Math.max(1, all)} value={counts.done} aria-label={words} />
                  <span className="quiet small" aria-hidden="true">{words}</span>
                </span>
              </Row>
            );
          })}
        </ul>
      )}
    </Part>
  );
}

/** Nobody is greeted by an address, which stands for the name of whoever has given none. */
const andName = (shown: Shown): string => {
  const [name] = shown.people.find(({ id }) => id === shown.you)?.name.split(" ") ?? [];
  return name && !name.includes("@") ? `, ${name}` : "";
};

/** The first time in, on a board with nothing on it: one thing to do, and nothing else on the page. */
function First({ shown, children }: { shown: Shown; children: ReactNode }) {
  const { store } = useTeam();
  const ui = useUi();
  const { team } = useWhere();
  // What is written here is the title of the new one, which goes on where it is added.
  const [title, setTitle] = useDraft(`${team} new title`);
  // Whoever has read this has been welcomed, whoever puts the first one there.
  const [isAway, putAway] = useOnce("welcome");
  useEffect(() => void (isAway || store.position < 0 || putAway()));
  const isAlone = shown.people.filter(({ gateway }) => !gateway).length === 1;
  return (
    <div className="page first-time">
      {children}
      <section>
        <h1>Welcome{andName(shown)}.<br />{isAlone ? "This is your team’s board." : `This is ${shown.team_name}’s board.`}</h1>
        <p>{isAlone ? "You are the first one here. Begin with one thing that has to be done, and invite the others when there is something for them to see." : "Nothing is on it yet. Begin with one thing that has to be done: everybody in the team sees it at once."}</p>
        <form onSubmit={(event) => { event.preventDefault(); ui.setOver({ is: "add" }); }}>
          <label htmlFor="first-title">What has to be done?</label>
          <span><input id="first-title" type="text" autoComplete="off" placeholder="Send the ferry times by mail" value={title ?? ""} onChange={({ target }) => setTitle(target.value)} /><button type="submit" className="first">Put it on the board</button></span>
        </form>
        <p className="quiet small">A few words are enough. Everything else can come later.</p>
        <AsksToBring of={(where) => <span>Is the work {where} already?</span>} />
      </section>
    </div>
  );
}

const MOST_LISTS = 5;

/** The first time in, on a board with work: what this is, and one place to begin. Put away, it stays away. */
function Welcome({ shown }: { shown: Shown }) {
  const { team } = useWhere();
  const navigate = useNavigate();
  const [isAway, putAway] = useOnce("welcome");
  if (isAway) return null;
  const work = shown.items.filter((item) => !item.kind && isWork(item));
  const lists = shown.lists.filter(({ hidden }) => !hidden);
  const doing = lists.find(({ key }) => key === "doing");
  const under = doing ? work.filter(({ list }) => list === doing.key).length : 0;
  const mine = work.filter((item) => isOf(item, shown.you)).length;
  // The way of a card is over the team's own lists. Of many, the first and the last say it.
  const way = lists.length > MOST_LISTS ? [lists[0]!, undefined, lists.at(-1)!] : lists;
  const [says, to] = mine > 0 ? [mine === 1 ? "See the one that is yours" : `See the ${mine} that are yours`, `board${written({ assignee: shown.you })}`]
    : under > 0 ? [under === 1 ? "See the one under way now" : `See the ${under} under way now`, `board${written({ list: "doing" })}`]
    : ["See the board", "board"];
  const go = (event: MouseEvent) => {
    putAway();
    if (!isPlain(event)) return;
    event.preventDefault();
    void navigate({ href: `/app/${team}/${to}` });
  };
  const close = () => {
    putAway();
    document.getElementById("main")?.focus({ preventScroll: true });
  };
  return (
    <section className="welcome" aria-labelledby="welcome">
      <button type="button" className="quiet-act" aria-label="Put this away" title="Put this away" onClick={close}><Icon is="close" /></button>
      <h2 id="welcome">Welcome to {shown.team_name}{andName(shown)}</h2>
      <p>This is what the team works on. Each card is a work item, one thing to do, and it moves to the right as it gets done.</p>
      <p className="way-of-it">
        {way.map((list, at) => <span key={list?.key ?? "more"}>{at > 0 && <Icon is="next" />}{list ? <><ListMark shown={shown} list={list.key} />{list.name}</> : <><span aria-hidden="true">…</span><span className="said">{lists.length - 2} more</span></>}</span>)}
      </p>
      <a className="button first" href={`/app/${team}/${to}`} onClick={go}>{says}</a>
    </section>
  );
}
