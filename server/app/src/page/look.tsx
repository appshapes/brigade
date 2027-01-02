// A board of another tool as it would look here, in trial (work item 758): its cards drawn by what draws the board, and beside them what does
// not come, who is who and who can read it then. Nothing is written by it, and nothing on it can be opened or moved.

import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { Navigate, useNavigate } from "@tanstack/react-router";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ask, Failed, inTurn, isNotLetIn, LOADS, sentence } from "../core/ask.ts";
import { besideSaid, differs, howMuch } from "../core/differs.ts";
import { CopiesLooked } from "./copies.tsx";
import { arriving, canBeNew, count, differences, goals, guessed, isAlone, isMatched, listsOf, numbersOf, rowsOf, sent, shownOf, tellsOf, whoIsWho, type Rows, type Said } from "../core/look.ts";
import { filesFirst, hangsSaid, linksSaid, staying } from "../core/files-come.ts";
import type { Shown } from "../core/store.ts";
import { isBringing, isNotBringing, toolOf } from "../core/followed.ts";
import { IN_TRIAL, trialEnded } from "../core/trials.ts";
import type { Column } from "../core/view.ts";
import type { BoardThere, EndThere, ListThere, LookAnswer, LookAnswers, PersonThere, SpaceLooked, UnreadThere } from "../shapes.ts";
import { Empty, isPlain, PAGES } from "./bar.tsx";
import { About, ListName, useLong, useMore } from "./board.tsx";
import { isShared } from "../core/in-step.ts";
import { Choose, Pick } from "./dialog.tsx";
import { Icon } from "./icons.tsx";
import { called, ColoursContext, Face, ListMark, PeopleContext } from "./looks.tsx";
import { useOwns } from "./owners.tsx";
import { looksAgain, useShown, useTeam } from "./team.tsx";
import { useFollowed, useFrom } from "./from-trello.tsx";
import { FollowedPage, looksForFollowed, useToBoard } from "./followed.tsx";
import { HasWork } from "./who-is.tsx";
import { NotOn, useTrial } from "./timeline.tsx";
import { useQuery, useUi, useWhere } from "./ui.tsx";
import { peopleOf } from "./waiting.tsx";

type Tool = "trello" | "jira";

export function LookPage({ tool }: { tool: Tool }): ReactNode {
  const { team } = useWhere();
  const { board, workspace } = useQuery();
  const on = useFrom(tool);
  const isOn = useTrial(tool) !== undefined;
  const followed = useFollowed();
  const had = useRef(false);
  // Nothing on this page asks the server again by itself, as the timeline does with each change of the board: that it was turned off is asked for.
  useEffect(() => {
    const timer = setInterval(looksAgain, 60_000);
    return () => clearInterval(timer);
  }, []);
  if (isOn) had.current = true;
  if (!isOn) return had.current ? <NotOn page={tool} /> : <Navigate to="/$team/board" params={{ team }} replace />;
  // A team follows one tool, and what it follows has its page.
  if (followed?.boards.length && toolOf(followed) !== tool) return <Navigate to={`/$team/${toolOf(followed)}`} params={{ team }} search={{}} replace />;
  const of: LookedAt | undefined = typeof board === "string" ? { board } : typeof workspace === "string" ? { workspace } : undefined;
  if (!of) return <FollowedPage tool={tool} />;
  // One that is here, or on its way, is looked at as it is and not as it would be.
  const isHere = followed?.boards.some(({ id }) => id === board);
  if (!on || isHere) return <Navigate to={`/$team/${tool}`} params={{ team }} search={{}} replace />;
  return <Look key={`${team} ${idOf(of)}`} tool={tool} of={of} />;
}

/** One board, or every board of a workspace that is not here. */
type LookedAt = { board: string } | { workspace: string };
const idOf = (of: LookedAt): string => ("board" in of ? of.board : of.workspace);

/** Why the page shows no new look, or a press brought nothing. */
interface Why {
  /** What matters most of it, before the rest. */
  first?: string;
  says: string;
  /** The server refused it, so that nothing was changed. */
  isRefusal?: true;
}

/** What an owner says of a look. `dropped`: of a space of Jira, the statuses that end work which is not going to be done. Without it, as their names say. */
interface Says extends LookAnswers {
  dropped?: string[];
}

interface Asked {
  look?: LookAnswer;
  /** What was said so far, as the look that is shown has it. */
  answers: Says;
  failed?: Why | undefined;
  /** The board is not there for this team any more. */
  isGone?: boolean;
  /** So many cards are read already, of a board that is being read. */
  cards?: number | undefined;
  isAsking: boolean;
  /** Of a workspace: what is said of it, its boards that were read since the page was opened, and those that were not. */
  whole?: Whole;
  /** It was pressed to come, and the server has not answered. */
  isBringing?: boolean;
}

interface Whole {
  is: NonNullable<LookAnswer["workspace"]>;
  seen: BoardThere[];
  unread: UnreadThere[];
}

/** Why a press brought nothing: what comes is what somebody saw. */
const readAgain = (tool: string): Why => ({ first: `It was a while ago that this was read, so it is read from ${tool} again.`, says: "Look at it once more, and then bring it." });

/** The lists here are others than those that it was shown with, and it cannot come so. */
const listsChanged = (name: string): Why => ({ first: "The lists on the board here have changed since you looked, so nothing has come yet.", says: `This is how ${name} would come now. Look at it once more, and then bring it.` });

/** The press was made, and no answer came: the server may have done it. */
const lost = (name: string): Why => ({ says: `No answer came, so this page cannot tell whether ${name} is on its way. It goes on asking. You can press again: nothing comes twice.` });

/** What was said in this tab, by whose it is, of which team and of which board: whoever comes back to the page goes on with it. */
const said = new Map<string, Says>();

/** What is known of a workspace after some boards of it were read: `asked` are those, or none where it was asked for as a whole. */
function wholeThen(was: Whole | undefined, { workspace, beside: { boards }, unread = [] }: LookAnswer, asked: string[] = []): Whole | undefined {
  const is = workspace ?? was?.is;
  if (!is) return undefined;
  const now = new Set([...boards, ...unread].map(({ id }) => id));
  return {
    is,
    seen: [...(was?.seen.filter(({ id }) => !now.has(id)) ?? []), ...boards],
    unread: [...(was?.unread.filter(({ id }) => !now.has(id) && !asked.includes(id)) ?? []), ...unread],
  };
}

/** The look, asked for again with each thing that somebody says of it. One that is refused leaves everything as it was. */
function useLook(tool: Tool, of: LookedAt) {
  const { store: { team_ref }, refused, me } = useTeam();
  const at = idOf(of);
  const isWhole = "workspace" in of;
  const whose = `${me.account.id} ${team_ref} ${at}`;
  const [asked, setAsked] = useState<Asked>({ answers: {}, isAsking: true });
  const [turn] = useState(inTurn);
  /** With what is asked for and not answered yet: two choices one after the other are both kept. */
  const wanted = useRef<Says>(said.get(whose) ?? {});
  const last = useRef<{ asked?: Says | undefined; shown?: Says }>({});
  /** What the server read, so that each choice is drawn from the same board and the other tool is asked once. Another word on what ends work brings other work, and so it is read anew. */
  const readings = useRef<{ ids: string[]; dropped: string }>(undefined);
  /** The boards that are looked at; none yet for a whole workspace, whose boards the server knows. */
  const boards = useRef<string[] | undefined>(isWhole ? undefined : [at]);
  const whole = useRef<Whole>(undefined);
  /** Goes up when other boards are read: what was asked before that is of no use any more. */
  const round = useRef(0);
  /** The look by what was read, or read anew where the server has that no more. */
  const lookNow = useCallback(async ({ dropped, ...answers }: Says, isOver: () => boolean): Promise<LookAnswer | undefined> => {
    const said = { team_ref, ...(tool === "jira" && { tool }), ...(Object.keys(answers).length > 0 && { answers }) };
    const its = round.current;
    while (!isOver() && round.current === its) {
      const by = readings.current?.dropped === String(dropped) ? readings.current.ids : undefined;
      if (by === undefined) setAsked((was) => ({ ...was, cards: was.cards ?? 0 }));
      try {
        const look = await ask("look", { ...said, ...(by ? { readings: by } : boards.current ? { boards: boards.current, ...(dropped && { dropped }) } : { workspace: at }) }, AbortSignal.timeout(LOADS));
        if (!("still_reading" in look)) {
          if (round.current !== its) return undefined;
          if (!by) {
            readings.current = { ids: look.readings, dropped: String(dropped) };
            if (isWhole) whole.current = wholeThen(whole.current, look, boards.current);
            if (isWhole) boards.current = look.beside.boards.map(({ id }) => id);
          }
          return look;
        }
        const { cards } = look.still_reading;
        setAsked((was) => ({ ...was, cards }));
      } catch (error) {
        const isGone = error instanceof Failed && error.reason === "not_seen";
        if (isWhole && isGone && (by ?? boards.current)) {
          // One of its boards is there no more, so the server is asked which there are now.
          readings.current = boards.current = whole.current = undefined;
          continue;
        }
        if (by === undefined || !(error instanceof Failed && error.reason === "read_again")) throw error;
        if (readings.current?.ids === by) readings.current = undefined;
      }
    }
    return undefined;
  }, [team_ref, tool, at, isWhole]);
  const isAway = useRef(false);
  useEffect(() => ((isAway.current = false), () => void (isAway.current = true)), []);
  const toBoard = useToBoard();
  /** `because`: what is said over it until something else is asked for. */
  const send = useCallback((answers: Says, because?: Why) => {
    const isNews = turn();
    wanted.current = last.current.asked = answers;
    setAsked(({ failed: _, isGone: __, ...was }) => ({ ...was, isAsking: true, failed: because }));
    // One that a later choice has overtaken is not asked for again.
    lookNow(answers, () => isAway.current || wanted.current !== answers).then(
      (look) => {
        if (!look || !isNews()) return;
        last.current.shown = answers;
        if (last.current.asked === answers) last.current.asked = undefined;
        // One that comes after a later one was refused is what the page shows, and what the next choice goes on from.
        const isLast = !last.current.asked;
        if (isLast) said.set(whose, (wanted.current = answers));
        setAsked((was) => ({ look, answers, failed: was.failed, isAsking: !isLast, ...(whole.current && { whole: whole.current }) }));
      },
      (error: unknown) => {
        if (error instanceof Failed && error.reason === "not_on") return trialEnded(team_ref, tool);
        if (isNotLetIn(error)) return refused(error);
        if (last.current.asked !== answers) return;
        last.current.asked = undefined;
        // What is shown is what the next choice goes on from, also for whoever comes back.
        if (last.current.shown) said.set(whose, (wanted.current = last.current.shown));
        const isGone = error instanceof Failed && error.reason === "not_seen";
        setAsked((was) => ({ ...was, failed: { says: sentence(error), isRefusal: true }, isGone, cards: undefined, isAsking: false }));
      },
    );
  }, [team_ref, tool, whose, turn, refused, lookNow]);
  useEffect(() => send(wanted.current), [send]);
  const say = useCallback((change: (was: Says) => Says) => send(change(wanted.current)), [send]);
  /** Has these boards of the workspace read anew. Which of them come is for the server to say where nobody did, and the other answers stay. */
  const reads = (these: string[], comes?: string[]) => {
    round.current++;
    readings.current = undefined;
    boards.current = these;
    const { boards: _, ...others } = wanted.current;
    send({ ...others, ...(comes && { boards: comes }) });
  };
  /** Whether a board of the workspace is to come. One that the last look was without is read again. */
  const ticks = (id: string, ticked: string[]) => {
    if (!boards.current?.includes(id)) return reads([...ticked, id], [...ticked, id]);
    say((was) => ({ ...was, boards: ticked.includes(id) ? ticked.filter((one) => one !== id) : [...ticked, id] }));
  };
  /** Brings the board as the page shows it now. One that the server has not any more is read again, and is to be looked at first. */
  const bring = async (look: LookAnswer): Promise<void> => {
    const { left } = look.beside;
    const name = whole.current?.is.name ?? nameOf(look);
    // What ends work is in what was read.
    const { dropped: _, ...shown } = last.current.shown ?? {};
    const files = look.beside.hangs?.files;
    // What the switch showed is the owner's word, also where they left it as it was.
    const answers: LookAnswers = { ...shown, ...(files && files.files > 0 && { files: files.comes }) };
    // Said before it is asked: the answer can be lost, and the board come all the same.
    const these = look.beside.boards.filter(({ comes }) => comes);
    // What is left is said by the board's name, so of two that have one name the first is told of all of it.
    const archivedOf = (name: string) => left.reduce((sum, one) => sum + (one.why === "archived_cards" && one.board === name ? one.count : 0), 0);
    const names = these.map(({ name }) => name);
    for (const [nth, { id, name }] of these.entries()) isBringing(team_ref, id, (look.beside.there && (look.beside.there.finished ?? 0)) ?? (names.indexOf(name) === nth ? archivedOf(name) : 0));
    setAsked(({ failed: _, ...was }) => ({ ...was, isBringing: true }));
    try {
      await ask("bring", { team_ref, ...(tool === "jira" && { tool }), readings: look.readings.filter((_, nth) => look.beside.boards[nth]?.comes), ...(isWhole && { workspace: at, seen: [...(whole.current?.seen ?? []), ...(whole.current?.unread ?? [])].map(({ id }) => id) }), ...(look.beside.shown && { shown: look.beside.shown }), ...(Object.keys(answers).length > 0 && { answers }) }, AbortSignal.timeout(LOADS));
      said.delete(whose);
      looksForFollowed();
      if (!isAway.current) toBoard();
    } catch (error) {
      if (error instanceof Failed && error.code === "unavailable") {
        looksForFollowed();
        return setAsked((was) => ({ ...was, isBringing: false, failed: lost(name) }));
      }
      for (const { id } of these) isNotBringing(team_ref, id);
      if (error instanceof Failed && error.reason === "not_on") return trialEnded(team_ref, tool);
      if (isNotLetIn(error)) return refused(error);
      const isOld = error instanceof Failed && (error.reason === "read_again" || (isWhole && error.reason === "not_seen"));
      const because = isOld ? readAgain(look.beside.tool) : error instanceof Failed && error.reason === "lists_changed" ? listsChanged(name) : undefined;
      setAsked((was) => ({ ...was, isBringing: false, isAsking: !!because, failed: because ?? { says: sentence(error), isRefusal: true } }));
      if (!because) return;
      if (isOld) readings.current = undefined;
      send(wanted.current, because);
    }
  };
  /** The same with what was read thrown away: what stands here or there can have changed since. */
  const anew = () => ((readings.current = undefined), send(wanted.current));
  return { ...asked, say, bring, reads, ticks, anew, again: () => send(wanted.current) };
}

/** How each tool is spoken of before anything of it came. */
const WORDS = {
  workspace: { reading: "Reading the boards on Trello…", cards: "cards", failed: "The boards did not come.", none: "This board cannot come here." },
  trello: { reading: "Reading the board on Trello…", cards: "cards", failed: "The board did not come.", none: "This board cannot come here." },
  jira: { reading: "Reading the space in Jira…", cards: "work items", failed: "The space did not come.", none: "This space cannot come here." },
};

function Look({ tool, of }: { tool: Tool; of: LookedAt }) {
  const { look, answers, failed, isGone, cards, whole, isAsking, isBringing: isSent, say, again, anew, bring, reads, ticks } = useLook(tool, of);
  const ui = useUi();
  const shown = useMemo(() => look && shownOf(look.board), [look]);
  const words = WORDS["workspace" in of ? "workspace" : tool];
  const rows = useMemo(() => look && whole && rowsOf(look.beside, whole.seen, whole.unread, answers), [look, whole, answers]);
  if (!look || !shown) {
    return (
      <div className="page" data-look="">
        <h1 className="said">{PAGES[tool].name}</h1>
        {failed ? <Empty icon="link" title={words.failed}><p className="quiet" role="alert">{failed.says}</p>{isGone && <button type="button" className="first" onClick={() => ui.setOver({ is: `from-${tool}` })}>Look for it</button>}{!isGone && <button type="button" onClick={again}>Ask again</button>}</Empty>
          : <Empty icon="link" title={words.reading}>{cards !== undefined && cards > 0 && <p className="quiet" role="status">{count(cards)} {words.cards} so far.</p>}</Empty>}
      </div>
    );
  }
  if (!rows && !look.beside.boards.some(({ comes }) => comes)) {
    return (
      <div className="page" data-look="">
        <h1 className="said">{PAGES[tool].name}</h1>
        <Empty icon="link" title={words.none}>{differences(look.beside).map(({ what }) => <p key={what}>{what}</p>)}</Empty>
      </div>
    );
  }
  const of_all = whole && rows && { ...whole, rows, reads, ticks };
  return (
    <PeopleContext value={shown.people}>
      <AsBoard look={look} shown={shown} name={whole?.is.name ?? nameOf(look)} />
      <Beside look={look} shown={shown} answers={answers} say={say} failed={failed} isAsking={isAsking} isRead={cards === undefined} isSent={isSent} bring={() => bring(look)} again={anew} whole={of_all} />
    </PeopleContext>
  );
}

const nameOf = ({ beside: { boards, tool } }: LookAnswer): string => boards.find(({ comes }) => comes)?.name ?? tool;

/** How many cards it shows, and how many of them are here since it was brought before. */
function howMany(cards: number, known: number): string {
  if (cards === 1) return `One card. It is ${known > 0 ? "here already" : "not on the board yet"}.`;
  const are = known === 0 ? "None of them is on the board yet." : known >= cards ? "All of them are here already." : known === 1 ? "One of them is here already." : `${count(known)} of them are here already.`;
  return `${count(cards)} cards. ${are}`;
}

function AsBoard({ look, shown, name }: { look: LookAnswer; shown: Shown; name: string }) {
  const root = useRef<HTMLDivElement>(null);
  // A card says the name of its board, as it does on the board here, so two of one name are looked at together.
  const boards = look.beside.boards.filter(({ comes, name }, nth, all) => comes && all.findIndex((one) => one.comes && one.name === name) === nth);
  const [chosen, choose] = useState<string>();
  // One that was taken out since is not to be shown alone.
  const only = boards.length > 1 ? boards.find(({ id }) => id === chosen) : undefined;
  const all = useMemo(() => arriving(shown, look.beside).map((column) => (only ? { ...column, items: column.items.filter(({ board_there: of }) => of === only.name) } : column)), [shown, look, only]);
  useMore(root, all.length, false);
  useLong(root, all.map(({ list }) => list.name).join("\n"), false);
  const cards = all.reduce((sum, { items }) => sum + items.length, 0);
  const known = look.beside.boards.reduce((sum, { comes, known = 0 }) => sum + (comes ? known : 0), 0);
  return (
    <ColoursContext value={look.beside.colours}>
      <div className="board" data-look="">
        <h1 className="said">{name} as it will look here</h1>
        <div className="board-bar look-bar">
          <b>This is how {name} will look here</b>
          {boards.length > 1 && <WhichBoard of={look.beside.boards.filter(({ comes }) => comes).length} boards={boards} only={only?.id} choose={choose} />}
          <span className="quiet count" role={boards.length > 1 ? "status" : undefined}>{look.beside.there ? howMuch(look.beside.there, cards, known) : boards.length > 1 ? (cards === 1 ? "One card" : `${count(cards)} cards`) : howMany(cards, known)}</span>
        </div>
        <div ref={root} className="lists as-columns" style={{ "--lists": all.length } as CSSProperties}>
          {all.map((column) => <Cards key={column.list.key} column={column} shown={shown} isOfMany={boards.length > 1 && !only} />)}
        </div>
      </div>
    </ColoursContext>
  );
}

/** As many boards stand beside each other at most. */
const IN_A_ROW = 5;
const ALL = "";
/** Which of the boards is looked at. They stand in a row, or in a list where there are many or they do not fit in one line. */
function WhichBoard({ of, boards, only, choose }: { /** How many come. */ of: number; boards: BoardThere[]; only: string | undefined; choose: (id: string | undefined) => void }) {
  const row = useRef<HTMLSpanElement>(null);
  const [isTight, setTight] = useState(false);
  const all = `All ${count(of)} boards`;
  const isList = boards.length > IN_A_ROW || isTight;
  const names = boards.map(({ name }) => name).join("\n");
  useLayoutEffect(() => {
    const its = row.current;
    if (!its) return;
    // The row itself stays for its width, also while the list is shown in its place.
    const measures = () => setTight(its.scrollWidth > its.clientWidth + 1);
    const watch = new ResizeObserver(measures);
    watch.observe(its);
    measures();
    return () => watch.disconnect();
  }, [names]);
  return (
    <span className="which-board">
      {boards.length <= IN_A_ROW && (
        <span ref={row} className="row" inert={isTight} data-tight={isTight || undefined}>
          <span className="either" role="group" aria-label="Board">
            <button type="button" aria-pressed={!only} onClick={() => choose(undefined)}>{all}</button>
            {boards.map(({ id, name }) => <button key={id} type="button" aria-pressed={only === id} onClick={() => choose(id)}>{name}</button>)}
          </span>
        </span>
      )}
      {isList && (
        <Choose name="Board" is={<span className="cut">{boards.find(({ id }) => id === only)?.name ?? all}</span>}>
          {(at, close) => (
            <Pick
              label="Which board" hint="Find a board…" at={at} close={close} chosen={only ?? ALL}
              options={[{ key: ALL, name: all }, ...boards.map(({ id, name }) => ({ key: id, name }))]}
              pick={(key) => choose(key || undefined)}
            />
          )}
        </Choose>
      )}
    </span>
  );
}

/** A list and its cards, as the board draws them, and with nothing to press. */
function Cards({ column: { list, items }, shown, isOfMany }: { column: Column; shown: Shown; /** Cards of several boards are in sight. */ isOfMany: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const name = useId();
  const virtual = useVirtualizer({
    count: items.length,
    getScrollElement: () => box.current,
    estimateSize: (at) => 66 + 20 * Math.min(4, Math.ceil(items[at]!.title.length / 26)),
    getItemKey: (at) => items[at]!.id,
    overscan: 4,
  });
  return (
    <section className="column" data-list={list.key} aria-labelledby={name}>
      <header><ListMark shown={shown} list={list.key} /><ListName id={name} name={list.name} count={items.length} /></header>
      {/* Nothing in it takes the focus, so it does itself: a key scrolls it then. */}
      <div className="cards" ref={box} tabIndex={0} role="group" aria-labelledby={name}>
        <ul style={{ height: virtual.getTotalSize() }}>
          {virtual.getVirtualItems().map(({ index, key, start }) => (
            <li key={key} ref={virtual.measureElement} data-index={index} aria-setsize={items.length} aria-posinset={index + 1} style={{ transform: `translateY(${start}px)` }}>
              <div className="card"><About item={items[index]!} from={isOfMany ? items[index]!.board_there : undefined} isChosen={false} under={undefined} waits={undefined} who={called(shown, items[index]!.assignee)} /></div>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

const Sentences = ({ of, files }: { of: Said[]; /** What stands behind the sentence about them. */ files?: ReactNode }) => <>{of.map(({ what, then }) => <li key={`${what} ${then}`}><b>{what}</b> {then}{what === "Files" && files && <> {files}</>}</li>)}</>;

interface Panel {
  look: LookAnswer;
  shown: Shown;
  answers: Says;
  say(change: (was: Says) => Says): void;
}

/** A workspace that is looked at as a whole, with what whoever looks can say of its boards. */
interface WholePanel extends Whole {
  rows: Rows;
  reads: (these: string[]) => void;
  ticks: (id: string, ticked: string[]) => void;
}

/** The boards of the workspace, which of them come, and what becomes of the others. */
function Boards({ is, rows: { title, note, rows, isToChoose, sum, isTooMuch, isUnread }, reads, ticks, tool, isBusy, only }: WholePanel & { tool: string; isBusy: boolean; /** Those that Brigade may only read, by their ids. */ only: readonly string[] }) {
  const locked = rows.filter(({ id, isTicked }) => isTicked && only.includes(id));
  const ticked = rows.filter(({ isTicked }) => isTicked).map(({ id }) => id);
  const again = rows.filter(({ canBeRead }) => canBeRead).map(({ id }) => id);
  // Under the last of those that it is about.
  const last = rows.findLast(({ canBeRead }) => canBeRead)?.id;
  const about = useId();
  return (
    <section>
      <h3 id={about}>{title}</h3>
      {note && <p className="quiet small">{note}</p>}
      <ul className="its-rows" aria-labelledby={about}>
        {rows.map(({ id, name, cards, isFree, isTicked, says: why }) => {
          const says = why ?? (only.includes(id) ? "Brigade may only read it" : undefined);
          const said = <><span><span>{name}</span>{says && <span className="quiet small">{says}</span>}</span>{cards !== undefined && <span className="quiet">{cards === 1 ? "1 card" : `${count(cards)} cards`}</span>}</>;
          return (
            <li key={id}>
              {isToChoose && isFree ? <label><input type="checkbox" checked={isTicked} aria-disabled={isBusy} onChange={() => isBusy || ticks(id, ticked)} /><span className={isTicked ? "box done" : "box"} />{said}</label> : <div data-apart={isToChoose || undefined}>{said}</div>}
              {id === last && (
                <p className="small" data-apart={isToChoose || undefined}>{isUnread && "Take out others, and look again. "}<button type="button" aria-disabled={isBusy} onClick={() => isBusy || reads([...ticked, ...again])}>Look again</button></p>
              )}
            </li>
          );
        })}
      </ul>
      {sum && <p className={isTooMuch ? undefined : "quiet small"} role="status">{sum}</p>}
      {is.is_admin && <p className="notice"><b>Brigade is an admin of {is.name} on {tool}.</b> It could open the private boards there too, and leaves them alone. An ordinary member is enough: an admin of the workspace can make it one there, under Members.</p>}
      {locked.length > 0 && <p><b>Changes made here</b> can go to {tool} too, if you allow it later. For {locked.length === 1 ? locked[0]!.name : `${count(locked.length)} of the boards`}, Brigade has to be added to {locked.length === 1 ? "that board" : "each of them"} first.</p>}
      <p><b>A board that is made there later</b> does not come by itself. It waits for your yes.</p>
      <p><b>Closed boards</b> stay on {tool}.</p>
      <p><b>A private board</b> is not in this list. It shows up once somebody adds Brigade to it on {tool}.</p>
    </section>
  );
}

function Beside({ failed, isAsking, isRead, isSent = false, bring, again, whole, ...panel }: Panel & { /** Has it read over there anew. */ again: () => void; failed: Why | undefined; isAsking: boolean; /** Nothing is being read over there. */ isRead: boolean; isSent: boolean | undefined; bring: () => Promise<void>; whole: WholePanel | undefined }) {
  const { look: { beside, board }, answers } = panel;
  const { team } = useWhere();
  const now = useShown();
  const navigate = useNavigate();
  const [isChoosing, setChoosing] = useState(false);
  const { tool, boards, there } = beside;
  const card = there ? "work item" : "card";
  const come = boards.filter(({ comes }) => comes);
  const [from] = come;
  const name = whole?.is.name ?? from?.name ?? tool;
  // The spaces that this one comes beside.
  const others = (useFollowed()?.boards ?? []).filter(({ id, is }) => there && is !== "leaving" && !come.some((one) => one.id === id));
  const sum = (of: "known" | "cards") => come.reduce((all, one) => all + (one[of] ?? 0), 0);
  // A copy does not stay as it is: what becomes of those is said by itself.
  const [known, cards] = [sum("known") - (beside.copies?.open ?? 0), sum("cards")];
  // Of several boards those are asked about whose place was guessed: lists of one name are one here, which needs no word.
  const goTo = isChoosing || others.length > 0 ? beside.lists : whole ? guessed(beside, answers) : isMatched(beside, answers) ? beside.lists : [];
  const isYours = useOwns();
  const who = whoIsWho(beside, board.you, isYours);
  const joined = listsOf(beside, board);
  const { hangs = {} } = beside;
  const t = tellsOf({ tool: there ? "jira" : "trello" });
  // Where they can come, the part about them says what becomes of them.
  // Of a workspace the list of its boards says which are too large.
  const left = beside.left.filter(({ why }) => !(hangs.files && why === "files") && !(whole && why === "too_many_cards"));
  const turnsOn = <>They can come once “Files” is on for your team. <a href={`/app/${team}/people#${IN_TRIAL}`} onClick={(event) => isPlain(event) && (event.preventDefault(), void navigate({ to: "/$team/people", params: { team: team! }, hash: IN_TRIAL }))}>Turn it on</a></>;
  const first = hangs.files && filesFirst(hangs.files, t);
  const links = linksSaid(hangs);
  // Where no file could come, the links stand among what is different.
  const hung = first ? [...hangsSaid(hangs, t), ...(links ? [links] : [])] : [];
  const doneIn = beside.lists.find(({ id }) => id === "done")?.to;
  const done = board.lists.find(({ key }) => key === doneIn)?.name ?? "Done";
  const comes = first !== undefined && hangs.files!.comes;
  // Also where none could come: then it is said why each of them stays.
  const isToCome = hangs.files !== undefined && hangs.files.comes;
  // With none to come now nobody is asked, and one that is attached later comes.
  const comesLater = isToCome && (first === undefined || comes);
  // Where none is to come, those that stay stand with what is different.
  const stay = hangs.files && !first ? hangsSaid(hangs, t) : [];
  const different = [...(there ? differs(there, { ...beside, left }, done, isToCome ? staying(hangs.files!.stay ?? []) : undefined, others.find(({ space }) => space?.key)?.space?.key) : [...numbersOf(beside, board), ...differences({ ...beside, left }, first ? undefined : links)]), ...stay];
  const isBlocked = isAsking || isSent || come.length === 0 || !!whole?.rows.isTooMuch;
  const readers = now.people.filter(({ id, not_here }) => !not_here && !now.gone.includes(id)).length;
  const goes = useRef<HTMLHeadingElement>(null);
  // The button that opened them is gone, and whoever pressed it goes on at them.
  useEffect(() => void (isChoosing && goes.current?.focus()), [isChoosing]);
  // The button stays in sight while the text is scrolled: whoever presses it at the end of the text is shown what came of it.
  const alert = useRef<HTMLParagraphElement>(null);
  const wasSent = useRef(false);
  useEffect(() => {
    if (wasSent.current && !isSent) alert.current?.scrollIntoView({ block: "center" });
    wasSent.current = isSent;
  }, [isSent]);
  return (
    <aside className="beside look" aria-label="Before it comes">
      <div className="body" aria-busy={isAsking}>
        <h2 className="its-title">Bring {name} here?</h2>
        {there && others.length > 0 ? <p>{besideSaid(there.site, name, others)}</p>
          : there ? <p>Only this space of {there.site} comes here. It follows Jira after that: what changes there changes here. Nothing goes back to Jira unless you allow it later.</p>
          : whole ? <p>Its boards come here as one board. It follows {tool} after that. What changes there changes here, and Brigade changes nothing on {tool} unless you allow it later.</p> : <p>{from?.workspace ? `Only this board of the workspace ${from.workspace} comes here.` : "Only this board comes here."} It follows {tool} after that: what changes there changes here, and Brigade changes nothing on {tool}.</p>}
        {known > 0 && <p>{known === cards ? (known === 1 ? `Its one ${card} is` : `All ${count(known)} of its ${card}s are`) : known === 1 ? `One of its ${card}s is` : `${count(known)} of its ${card}s are`} here already, and {known === 1 ? "stays" : "stay"} as {known === 1 ? "it is" : "they are"}.</p>}
        {failed && <p ref={alert} role="alert">{failed.first && <><b>{failed.first}</b> </>}{failed.says}{failed.isRefusal && " Nothing was changed."}</p>}
        {whole && <Boards {...whole} only={panel.look.only_reads ?? []} tool={tool} isBusy={isAsking || isSent} />}
        {there && beside.copies && <CopiesLooked copies={beside.copies} there={there} isBusy={isAsking || !!isSent} say={panel.say} again={again} />}
        {joined && (
          <section>
            <h3>{joined.title}</h3>
            {joined.isOver && <p className="quiet small">A board here has at most {board.limits.lists} lists. No {card} is lost.</p>}
            <ul className="unfit">
              <Sentences of={joined.said} />
              {joined.isJoined && !isChoosing && goTo.length < beside.lists.length && <li><button type="button" className="plain as-link" onClick={() => setChoosing(true)}>Choose others</button></li>}
            </ul>
          </section>
        )}
        {goTo.length > 0 && (
          <section>
            <h3 ref={goes} tabIndex={-1}>Where each list goes</h3>
            {((whole && !isChoosing) || others.length > 0) && <p className="quiet small">{!whole && !isMatched(beside, {}) ? "None of its lists is here yet. Each comes as a new one, unless you choose one that is here." : "Lists of one name are one here. For the others this is our guess."}</p>}
            <ul className="who-is-who">{goTo.map((list) => <ListRow key={list.id} of={list} on={come.length > 1 ? boards.find(({ id }) => id === list.board)?.name : undefined} {...panel} />)}</ul>
          </section>
        )}
        {beside.people.length > 0 && (
          <section>
            <h3>Who is who</h3>
            {who.same && <p className="quiet small">{who.same}</p>}
            <ul className="who-is-who">{beside.people.map((person) => <PersonRow key={person.id} of={person} isOneOfTwo={isShared(person.shown, beside.people.map(({ shown }) => ({ name: shown })))} {...panel} />)}</ul>
            {beside.people.flatMap(({ id, joins, person_id }) => {
              const into = now.people.find((one) => one.id === person_id)?.name;
              return joins && into ? <p key={id} className="small">With “Bring it here”, everything {joins} did and is assigned to goes to {person_id === board.you ? "you" : called(now, into)}. This cannot be undone.</p> : [];
            })}
            {isYours && !beside.people.some(({ joins }) => joins) && <p className="quiet small">You can change this later on the page {tool}.</p>}
            {who.others && <p className="quiet small">{who.others}</p>}
          </section>
        )}
        {there && there.ends.length > 0 && (
          <section>
            <h3>What ends in Jira</h3>
            <ul className="who-is-who">{there.ends.map((end) => <EndRow key={end.id} of={end} all={there.ends} done={done} say={panel.say} />)}</ul>
            <p className="quiet small" role="status">{!isRead && "Reading the space in Jira again. What comes here can change."}</p>
          </section>
        )}
        {first && (
          <section className="files-come" aria-label="Files come too">
            <label>
              <span><b>Files come too</b><span className="its-files quiet small">{first}</span></span>
              <input type="checkbox" role="switch" checked={comes} aria-disabled={isAsking || isSent} onChange={() => isSent || panel.say((was) => ({ ...was, files: !comes }))} />
            </label>
            {hung.length > 0 && <ul className="unfit"><Sentences of={hung} /></ul>}
          </section>
        )}
        {different.length > 0 && <section><h3>What is different here</h3><ul className="unfit"><Sentences of={different} files={hangs.is_off && turnsOn} /></ul></section>}
        <section>
          <h3>Who can read it then</h3>
          {there ? <ReadThen there={there} readers={readers} team={now.team_name} comes={comesLater} /> : <>
          {come.filter((one) => one.public).map(({ id, name, commenters }) => (
            <p key={id}>
              <b>{name} is public on {tool}.</b> Anybody can read it there{commenters === "anybody" && <>, and anybody with a {tool} account can comment. Comments of people who are not on that board do not come here</>}.
            </p>
          ))}
          <p>
            {whoReads(readers, now.team_name)} {whole ? "That goes for every board that comes, also for later ones, and" : "That goes for the whole board, also"} for what {tool} shows only to some. {comes ? `What is deleted on ${tool} later stays here, but for files: one that is removed there is removed here too. The files lie on Brigade’s server alone.` : `What is deleted on ${tool} later stays here.`}
          </p>
          <p>Your coding sessions read what is written on {tool}. {whole ? "The members of these boards" : `The members of ${name}`} can write there, and so can whoever has the mail address that {tool} gives each of them for it.</p>
          <p>Brigade looks for a password by the word before it, as in “password: …”. One that it does not find comes with its text.{comes && " It does not look into files."}</p>
          <p className="quiet small">{whole ? `Brigade is in that workspace as a member. It reads the boards that you bring, and sees the names of the others that everybody there can see. Take it out there, and it reads nothing more.` : `Brigade is on that ${tool} board or in its workspace, as a member. It sees only the boards and workspaces it was added to. Take it off there, and it reads nothing more.`}</p>
          </>}
        </section>
      </div>
      <footer>
        {/* What comes is what is shown: while a choice is on its way there is nothing to press. */}
        <button type="button" className="first" aria-disabled={isBlocked} onClick={() => isBlocked || void bring()}>Bring it here</button>
        <button type="button" className="plain" onClick={() => void navigate({ to: "/$team/board", params: { team } })}>Not now</button>
      </footer>
    </aside>
  );
}

/** Who can read a space of Jira once it is here, and what of it. */
function ReadThen({ there: { administers }, readers, team, comes }: { there: SpaceLooked; readers: number; team: string; /** Files come too. */ comes: boolean }) {
  return (
    <>
      {administers && <p><b>Brigade has the rights of an admin in this space, and on Jira’s Free plan everybody has them.</b> So we cannot tell whether you look after this one. Bring it only if it is yours to share with {team}.</p>}
      <p>{whoReads(readers, team)} What is deleted in Jira later stays here{comes ? ", but for files: one that is deleted there, or whose comment only some may read later, goes from here too and cannot be put back. On finished work that has left your lists, it stays here. The files lie on Brigade’s server alone." : "."}</p>
      <p>Your coding sessions read what is written in Jira. Whoever can write in that space writes for them too. A work item comes no matter who made it, even a program.</p>
      <p>Brigade looks for a password by the word before it, as in “password: …”. One that it does not find comes with its text.{comes && " It does not look into files."}</p>
      <p className="quiet small">Brigade can open this space, and every other one that everybody on your Jira can open. It reads the work in a space only after a code from Brigade was in its description or its name.</p>
    </>
  );
}
const whoReads = (readers: number, team: string): string =>
  readers === 1 ? "You and your coding sessions, and a copy lies on your computers." : `All ${count(readers)} people in ${team} and their coding sessions, and a copy lies on their computers.`;

/** What one status there, which ends work, is here. `done`: the name of the list for finished work. */
function EndRow({ of, all, done, say }: { of: EndThere; all: EndThere[]; done: string; say: Panel["say"] }) {
  const is = of.is_dropped ? "dropped" : "done";
  return (
    <li>
      <span className="cut" title={of.name}>{of.name}</span>
      <Choose name={`What ${of.name} is here`} is={`is ${is} here`}>
        {(at, close) => (
          <Pick
            label={`What ${of.name} is here`} hint="Done, or dropped?" at={at} close={close} chosen={is}
            options={[{ key: "done", name: "Done here", hint: `stands in ${done} first` }, { key: "dropped", name: "Dropped here", hint: "is off the lists at once" }]}
            pick={(key) => key !== is && say(({ dropped = all.flatMap(({ id, is_dropped }) => (is_dropped ? [id] : [])), ...was }) => ({ ...was, dropped: key === "dropped" ? [...dropped, of.id] : dropped.filter((id) => id !== of.id) }))}
          />
        )}
      </Choose>
    </li>
  );
}

const NEW = "";
function ListRow({ of, on, look, shown, answers, say }: Panel & { of: ListThere; /** Its board there, where there are several. */ on: string | undefined }) {
  const { beside, board } = look;
  const all = goals(board, beside, of, answers);
  const isOwn = isAlone(beside, of);
  const here = board.lists.find(({ key }) => key === of.to);
  const is = !here ? <span className="quiet">does not come</span> : isOwn ? <><Icon is="add" />new here</> : <><ListMark shown={shown} list={here.key} /><span className="cut">{here.name}</span></>;
  return (
    <li>
      {on ? <span className="of-board"><span className="cut" title={of.name}>{of.name}</span><span className="cut quiet small" title={on}>{on}</span></span> : <span className="cut" title={of.name}>{of.name}</span>}
      <Choose name={`Where ${of.name}${on ? ` of ${on}` : ""} goes`} is={is}>
        {(at, close) => (
          <Pick
            label={`Where ${of.name} goes`} hint="Find a list…" at={at} close={close} chosen={isOwn ? NEW : here?.key}
            options={[...(canBeNew(board, beside, of) ? [{ key: NEW, name: "A new list here", mark: <Icon is="add" /> }] : []), ...all.map(({ list: { key, name } }) => ({ key, name, mark: <ListMark shown={shown} list={key} /> }))]}
            pick={(key) => say((was) => ({ ...was, lists: sent(look, was.lists ?? {}, of.id, all.find(({ list }) => list.key === key)?.goes ?? "new") }))}
          />
        )}
      </Choose>
    </li>
  );
}

const NOBODY = "";
/** `isOneOfTwo`: somebody else in the list has the name too. */
function PersonRow({ of, isOneOfTwo, look: { board, beside }, say }: Panel & { of: PersonThere; isOneOfTwo: boolean }) {
  const now = useShown();
  const people = now.people.filter(({ id }) => !now.gone.includes(id));
  const here = of.here ? people.find(({ id }) => id === of.person_id) : undefined;
  const is = !of.here ? <span className="quiet">not in the team</span> : <span className="cut">is {of.person_id === board.you ? "you" : (called(now, here?.name) ?? "somebody of the team")}</span>;
  const isToSay = isOneOfTwo && of.username !== "";
  const has = beside.there?.has[of.id];
  const who = isToSay ? `${of.shown} (${of.username})` : of.shown;
  return (
    <li>
      <Face name={of.shown} id={of.person_id} />
      <span className="who-there" title={of.username ? `${of.shown}, ${of.username}` : of.shown}>{of.shown}{isToSay && <span className="quiet">{beside.there ? ` (${of.username})` : `, @${of.username}`}</span>}{isOneOfTwo && beside.there && <HasWork of={has} />}</span>
      <Choose name={`Who ${who} is`} is={is}>
        {(at, close) => (
          <Pick
            label={`Who ${who} is`} hint="Find somebody…" at={at} close={close} chosen={of.here ? of.person_id : NOBODY}
            options={[
              { key: NOBODY, name: "Not in the team" },
              ...peopleOf(now),
            ]}
            pick={(id) => say((was) => ({ ...was, people: { ...was.people, [of.id]: id } }))}
          />
        )}
      </Choose>
    </li>
  );
}
