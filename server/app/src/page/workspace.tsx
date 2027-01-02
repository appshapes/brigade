// The page Trello where a team follows several boards (work item 764), and the page Jira with several spaces (work item 839), in trial: how they stand
// together, a line for each, and one window for each thing that an owner says board by board. Of a space the yes for changes stands in its row.

import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { useNavigate } from "@tanstack/react-router";
import { ask, LOADS } from "../core/ask.ts";
import { askOf, clockOf } from "../core/followed.ts";
import { filesGo, TAKES_ALONG, wentStays } from "../core/files-go.ts";
import { takesNew, usualOf } from "../core/goes-there.ts";
import { numbersSaid } from "../core/in-step.ts";
import { count, tellsOf } from "../core/look.ts";
import { dayOf, listed } from "../core/project.ts";
import { allStand, goesLater, goesThere, namesOf, readersSaid, type AllStand, type BoardRow } from "../core/workspace.ts";
import type { BoardFollowed, FollowedAnswer, PersonId } from "../shapes.ts";
import { Choose, Dialog, Pick } from "./dialog.tsx";
import { FilesThere } from "./files-come.tsx";
import { BringAnother } from "./from-jira.tsx";
import { Given, useNow, useSeen } from "./from-trello.tsx";
import { Icon, type IconName } from "./icons.tsx";
import { useTrial } from "./timeline.tsx";
import { Its, ItsWork, LetsNewGo, Some, useAct, useTakesBack } from "./in-step.tsx";
import { called } from "./looks.tsx";
import { useShown, useTeam, When } from "./team.tsx";
import { ToJira } from "./to-jira.tsx";
import { useUi, useWhere } from "./ui.tsx";
import { hasOf, WhoIsWho } from "./who-is.tsx";

/** Asks the same for each board. Each is asked for, also when the server refuses it for one of them. */
export async function forEach(boards: readonly string[], asks: (board: string) => Promise<unknown>): Promise<void> {
  const all = await Promise.allSettled(boards.map(asks));
  const failed = all.find((one) => one.status === "rejected");
  if (failed) throw failed.reason;
}

/** What a person of the team is called, "You" for whoever looks. */
function useNameOf(): (id: PersonId) => string {
  const shown = useShown();
  return (id) => (id === shown.you ? "You" : (called(shown, shown.people.find((one) => one.id === id)?.name) ?? "Somebody of the team"));
}

export function Several({ answer, isYours }: { answer: FollowedAnswer; isYours: boolean }): ReactNode {
  const { store: { team_ref } } = useTeam();
  const nameOf = useNameOf();
  const now = useNow() + clockOf(team_ref);
  const stand = allStand(answer, now, nameOf, isYours);
  const { boards, workspace, is_whole, is_admin, mail_address } = answer;
  const { tool } = boards[0]!;
  const t = tellsOf({ tool });
  const isJira = tool === "jira";
  const here = boards.filter(({ is }) => is === "here");
  const [leaves, setLeaves] = useState<readonly string[]>();
  const button = useRef<HTMLButtonElement>(null);
  const canLeave = boards.some(({ is }) => is !== "leaving");
  const first = boards.reduce((a, b) => (Date.parse(b.since) < Date.parse(a.since) ? b : a), boards[0]!);
  const numbers = here.some(({ anew }) => !anew) ? numbersSaid(answer.numbers_from ?? [], !here.some(({ renumbered }) => renumbered), t) : undefined;
  const pauses = useAct(() => undefined);
  const canPause = here.filter(({ paused, cut }) => !paused && !cut).map(({ id }) => id);
  return (
    <section className="followed" aria-label={is_whole && workspace ? workspace : `The ${t.board}s from ${t.tool}`}>
      <AllState stand={stand} tool={tool} link={is_whole ? answer.link : undefined} isYours={isYours} />
      {is_whole && is_admin && isYours && <p className="quiet small is-admin"><b>Brigade is an admin of {workspace} on Trello.</b> It could open the private boards there too, and leaves them alone. An ordinary member is enough: an admin of the workspace can make it one there, under Members.</p>}
      <Its name={isJira ? "Spaces" : "Boards"} count={stand.rows.length}>
        <Some of={stand.rows}>{(row) => <Line key={row.id} row={row} tool={tool} isWhole={is_whole === true} isAlone={!is_whole || !answer.link} letGo={() => setLeaves([row.id])} />}</Some>
        {isJira && isYours && <BringAnother />}
      </Its>
      <ItsWork boards={here} came={answer.came} isYours={isYours} isOne={here.length === 1} />
      <WhoIsWho tool={isJira ? "jira" : "trello"} has={hasOf(here)} isYours={isYours} canChange={isYours && here.length === boards.length} />
      {here.some(({ files }) => files) && (
        <section aria-label="Files" className="files-of-many">
          <h3>Files</h3>
          {here.map((board) => <FilesThere key={board.id} board={board} isYours={isYours} isOfMany />)}
        </section>
      )}
      {isJira ? <SpacesChanges answer={answer} isYours={isYours} /> : <Changes answer={answer} isYours={isYours} />}
      <p className="quiet small its-origin">
        {is_whole ? `${nameOf(first.by)} brought it here on ${dayOf(first.since)}.` : listed([...new Set(boards.map(({ by }) => nameOf(by)))]).concat(` brought them here${workspace && (isJira ? `, from ${workspace}` : `, from the workspace ${workspace}`)}.`)}
        {is_whole && mail_address && ` Brigade is in the workspace as ${mail_address}.`}{numbers && ` ${numbers}`}
      </p>
      {isYours && (
        <p className="acts">
          {canPause.length > 0 && <button type="button" aria-disabled={pauses.isSent} onClick={() => void pauses.run(() => forEach(canPause, (id) => ask("pause", { ...askOf(team_ref, { id, tool }), is_paused: true }, AbortSignal.timeout(LOADS))))}>Pause</button>}
          {canLeave && <button ref={button} type="button" aria-haspopup="dialog" onClick={() => setLeaves([])}>Let go of {t.tool}…</button>}
        </p>
      )}
      {pauses.failed && <p role="alert">{pauses.failed}</p>}
      {isYours && leaves && <LetGoOf answer={answer} at={leaves} close={() => (setLeaves(undefined), requestAnimationFrame(() => button.current?.focus()))} />}
    </section>
  );
}

const LOOK: Record<AllStand["is"], [icon: IconName, look: string]> = {
  "in step": ["check", "its-state"], asking: ["waits", "its-state is-paused"], moving: ["waits", "its-state is-moving"], behind: ["waits", "its-state is-moving"],
  barred: ["waits", "its-state is-moving"], paused: ["waits", "its-state is-paused"], stopped: ["link", "its-state is-stopped"],
};
function AllState({ stand: { title, says, is, paused }, tool, link, isYours }: { stand: AllStand; tool: BoardFollowed["tool"]; link: string | undefined; isYours: boolean }) {
  const { store: { team_ref } } = useTeam();
  const { isSent, failed, run } = useAct(() => undefined);
  const [icon, look] = LOOK[is];
  return (
    <div className={look}>
      <Icon is={icon} />
      <div>
        <h2 aria-live="polite">{title}</h2>
        {says && <p className="quiet small">{says}</p>}
        {failed && <p role="alert">{failed}</p>}
        {isYours && is === "paused" && paused.length > 0 && <p><button type="button" className="first" aria-disabled={isSent} onClick={() => void run(() => forEach(paused, (id) => ask("pause", { ...askOf(team_ref, { id, tool }), is_paused: false }, AbortSignal.timeout(LOADS))))}>Go on</button></p>}
      </div>
      {link && <a className="button" href={link} target="_blank" rel="noopener noreferrer">Open it on Trello <Icon is="out" /></a>}
    </div>
  );
}

const MARKS: Record<BoardRow["is"], IconName> = { here: "board", waits: "waits", stopped: "link", left: "board" };
/** One board. Its name opens it there. */
function Line({ row: { id, name, link, says, is, at, act }, tool, isWhole, isAlone, letGo }: { row: BoardRow; tool: BoardFollowed["tool"]; /** It came with its workspace. */ isWhole: boolean; /** No workspace stands over it that can be opened there. */ isAlone: boolean; letGo: () => void }) {
  const { store: { team_ref } } = useTeam();
  const { team } = useWhere();
  const navigate = useNavigate();
  const line = useRef<HTMLAnchorElement>(null);
  // The button that was pressed is gone then, and whoever pressed it goes on at the board.
  const leaves = useAct((failed) => failed || requestAnimationFrame(() => line.current?.focus()));
  const back = useTakesBack({ id, name }, isWhole);
  const ui = useUi();
  // Whoever closed a space may have meant it, so it is shown to be theirs anew.
  const brings = tool === "jira" ? () => ui.setOver({ is: "from-jira", back: { id, name } }) : back.brings;
  const looks = <button type="button" className={act === "says" ? "first" : undefined} aria-label={`See how it looks here: ${name}`} onClick={() => void navigate({ to: "/$team/trello", params: { team: team! }, search: { board: id } })}>See how it looks here</button>;
  const goes = useAct(() => undefined);
  const failed = leaves.failed ?? back.failed ?? goes.failed;
  return (
    <li>
      <div className={`room its-board is-${is}`}>
        <Icon is={MARKS[is]} />
        <span className="change">
          <span className="title">{link ? <a ref={line} href={link} target="_blank" rel="noopener noreferrer" title={`Open ${name} ${tellsOf({ tool }).at}`}>{name}{isAlone && <> <Icon is="out" /></>}</a> : name}</span>
          <span className="quiet small">{says}</span>
          {failed && <span role="alert" className="small">{failed}</span>}
        </span>
        {act ? (
          <span className="acts">
            {act === "says" && <button type="button" aria-label={`Leave it there: ${name}`} aria-disabled={leaves.isSent} onClick={() => void leaves.run(() => ask("leave-there", { team_ref, boards: [id] }, AbortSignal.timeout(LOADS)))}>Leave it there</button>}
            {(act === "says" || act === "look") && looks}
            {act === "back" && <button type="button" aria-label={`Bring it back: ${name}`} aria-haspopup={tool === "jira" ? "dialog" : undefined} aria-disabled={back.isSent} onClick={brings}>Bring it back…</button>}
            {act === "go on" && <button type="button" aria-label={`Go on: ${name}`} aria-disabled={goes.isSent} onClick={() => void goes.run(() => ask("pause", { ...askOf(team_ref, { id, tool }), is_paused: false }, AbortSignal.timeout(LOADS)))}>Go on</button>}
            {(act === "let go" || act === "back") && <button type="button" className={act === "back" ? "plain" : undefined} aria-haspopup="dialog" aria-label={`Let go of it: ${name}`} onClick={letGo}>Let go of it…</button>}
          </span>
        ) : at && <span className="end quiet small"><When at={at} /></span>}
      </div>
      {back.dialog}
    </li>
  );
}

/** To which of `all` of them changes go, in the heading that says so. */
const whereTo = (goes: readonly BoardFollowed[], all: number, board: string): string =>
  goes.length === 1 ? goes[0]!.name : goes.length < all ? `${count(goes.length)} of ${count(all)} ${board}s` : all === 2 ? `both ${board}s` : `all ${count(all)} ${board}s`;

/** Whether what changes here goes to the spaces of Jira: each has a yes and statuses of its own, in its row. */
function SpacesChanges({ answer, isYours }: { answer: FollowedAnswer; isYours: boolean }) {
  const here = answer.boards.filter(({ is }) => is === "here");
  const goes = here.filter(goesThere);
  return (
    <section aria-label="Changes made here">
      <h3>{goes.length > 0 ? `Changes made here go to ${whereTo(goes, answer.boards.length, "space")}` : "Changes made here stay here"}</h3>
      <p className="quiet">{goes.length > 0
        ? "What is moved, commented on, ended or opened again here changes its work item there too, and everybody who can read that space there reads it."
        : `A work item that is moved or commented on here keeps its place in Jira.${isYours ? " You can let the changes go there too, for each space." : ""}`}</p>
      {here.length > 0 && <ul className="lines changes-of-many">{here.map((board) => <ToJira key={board.id} board={board} isYours={isYours} isOfMany />)}</ul>}
    </section>
  );
}
/** Whether what changes here goes there, which an owner says for each board by itself. */
function Changes({ answer, isYours }: { answer: FollowedAnswer; isYours: boolean }) {
  const nameOf = useNameOf();
  const [asks, setAsks] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const here = answer.boards.filter(({ is }) => is === "here");
  if (here.length === 0) {
    return <section aria-label="Changes made here"><h3>Changes made here stay here</h3><p className="quiet">A work item that is moved or commented on here keeps its place on Trello.</p></section>;
  }
  const goes = here.filter(goesThere);
  // Each has a yes of its own, so the day is said where it is one for all of them, or for the few.
  const yes = new Map<string, string[]>();
  for (const { name, writes } of goes) {
    const key = `${nameOf(writes!.by)} allowed it on ${dayOf(writes!.since)}`;
    yes.set(key, [...(yes.get(key) ?? []), name]);
  }
  // For those nothing goes now, and it goes by the same yes once it can.
  const later = goes.filter(goesLater);
  const isNow = later.length < goes.length;
  const waits = later.length === 0 ? "" : ` What is for ${listed(later.slice(0, 3).map(({ name }) => name).concat(later.length > 3 ? `${count(later.length - 3)} more` : []))} waits until ${later.length === 1 ? "it goes" : "they go"} on.`;
  const allowed = yes.size === 1 ? `${[...yes.keys()][0]}.` : goes.length <= 3 ? [...yes].map(([who, names]) => `${who} for ${listed(names)}.`).join(" ") : "";
  return (
    <section aria-label="Changes made here">
      <h3>{goes.length > 0 ? (isNow ? `Changes made here go to ${whereTo(goes, answer.boards.length, "board")}` : "Changes made here wait") : "Changes made here stay here"}</h3>
      <p className="quiet">{goes.length > 0
        ? `What is moved, written, assigned or ended here changes its card there too, and everybody who can read that board there reads it.${waits} ${allowed}`
        : `A work item that is moved or commented on here keeps its place on Trello.${isYours ? " You can let the changes go there too, for each board." : ""}`}</p>
      {isYours && <p><button ref={button} type="button" aria-haspopup="dialog" onClick={() => setAsks(true)}>{goes.length > 0 ? "Choose the boards…" : "Let them go to Trello…"}</button></p>}
      {here.some(takesNew) && <NewWork boards={here} isYours={isYours} />}
      {asks && isYours && <LetsThemGo answer={answer} close={() => (setAsks(false), requestAnimationFrame(() => button.current?.focus()))} />}
    </section>
  );
}

const STAYS = "";
/** To which board what is made here goes, where it goes to any: a work item has one card. */
function NewWork({ boards, isYours }: { boards: readonly BoardFollowed[]; isYours: boolean }) {
  const { store: { team_ref } } = useTeam();
  const hasFiles = useTrial("files") !== undefined;
  const [asks, setAsks] = useState<BoardFollowed>();
  const row = useRef<HTMLDivElement>(null);
  const stops = useAct(() => undefined);
  const usual = usualOf(boards);
  const says = usual ? "Whoever adds something can still keep it here." : "Whoever adds something can still put it there.";
  if (!isYours) return <p className="quiet">New work {usual ? `goes to ${usual.name}` : "stays here"}. {says}</p>;
  // One that Brigade may only read is no choice, but for the one that has it.
  const can = boards.filter((board) => board === usual || (takesNew(board) && !board.only_reads && !board.writes?.bar));
  const sends = (board: string, is_on: boolean) => ask("new-work", { team_ref, board, is_on }, AbortSignal.timeout(LOADS));
  const picks = (key: string) => {
    const to = can.find(({ id }) => id === key);
    if (to === usual) return;
    // That others read it then is asked first. That it stays here needs no question.
    if (to) setAsks(to);
    else if (usual) void stops.run(() => sends(usual.id, false));
  };
  return (
    <>
      <div ref={row} className="new-work of-many">
        <span>New work<span className="quiet small">{says}</span></span>
        <Choose name="Where new work goes" is={<span className="cut">{usual ? `goes to ${usual.name}` : "stays here"}</span>}>
          {(at, close) => (
            <Pick
              label="Where new work goes" hint="Find a board…" at={at} close={close} chosen={usual?.id ?? STAYS}
              options={[{ key: STAYS, name: "Stays here" }, ...can.map(({ id, name }) => ({ key: id, name: `Goes to ${name}` }))]}
              pick={picks}
            />
          )}
        </Choose>
      </div>
      {stops.failed && <p role="alert">{stops.failed}</p>}
      {asks && <LetsNewGo key={asks.id} name={asks.name} files={filesGo(asks, hasFiles)} from={usual?.name} sends={() => sends(asks.id, true)} close={() => (setAsks(undefined), requestAnimationFrame(() => row.current?.querySelector("button")?.focus()))} />}
    </>
  );
}

/** A box for each board in a window, with what is said of it. */
export function Ticks({ rows, first }: { rows: readonly { id: string; name: string; says: string; isTicked: boolean; /** It cannot be ticked now. */ isLocked?: boolean; tick: () => void }[]; first: RefObject<HTMLInputElement | null> }) {
  const at = rows.findIndex(({ isLocked }) => !isLocked);
  return (
    <ul className="its-rows">
      {rows.map(({ id, name, says, isTicked, isLocked, tick }, nth) => {
        const words = <span>{name}{says && <span className="quiet small">{says}</span>}</span>;
        return <li key={id}>{isLocked ? <div><Icon is="lock" />{words}</div> : <label><input ref={nth === at ? first : undefined} type="checkbox" checked={isTicked} onChange={tick} /><span className={isTicked ? "box done" : "box"} />{words}</label>}</li>;
      })}
    </ul>
  );
}
const without = <T,>(all: readonly T[], one: T): T[] => (all.includes(one) ? all.filter((other) => other !== one) : [...all, one]);

/** Asks to which boards changes go. It looks again while it is open, so that one to which Brigade is added meanwhile can be ticked. */
function LetsThemGo({ answer: { boards, workspace, is_whole }, close }: { answer: FollowedAnswer; close: () => void }) {
  const { store: { team_ref } } = useTeam();
  const { team_name } = useShown();
  const { answer: seen, failed: unseen } = useSeen(close);
  const here = boards.filter((one) => one.is === "here" && (!one.cut || goesThere(one)));
  const went = here.filter(goesThere).map(({ id }) => id);
  // What whoever looks wants of a board that they pressed: it stays so, also when it is done meanwhile, here or by another owner.
  const [wants, setWants] = useState<ReadonlyMap<string, boolean>>(new Map());
  const isTicked = (id: string): boolean => wants.get(id) ?? went.includes(id);
  const [isToBegin] = useState(went.length === 0);
  const { isSent, failed, run } = useAct((failed) => failed || close());
  const first = useRef<HTMLInputElement>(null);
  const read = new Map(seen?.here?.map((one) => [one.id, one]));
  const isLocked = ({ id, only_reads }: BoardFollowed): boolean => !went.includes(id) && !!(read.has(id) ? read.get(id)!.only_reads : only_reads);
  const locked = here.filter(isLocked);
  const begins = here.filter((one) => !isLocked(one) && !went.includes(one.id) && isTicked(one.id));
  const ends = here.filter(({ id }) => went.includes(id) && !isTicked(id));
  const withFiles = (board: BoardFollowed): boolean => board.files !== undefined && board.files.is !== "no";
  const sends = () => run(async () => {
    const on = (board: string, is_on: boolean, with_files = false) => ask("write-back", { team_ref, board, is_on, ...(with_files && { with_files }) }, AbortSignal.timeout(LOADS));
    await forEach([...begins, ...ends].map(({ id }) => id), (id) => {
      const begun = begins.find((one) => one.id === id);
      // Where another of them is refused the window stays, and this one is done.
      return on(id, begun !== undefined, begun !== undefined && withFiles(begun));
    });
  });
  const label = isToBegin ? "Let changes made here go to Trello?" : "Which boards do changes made here go to?";
  const isNone = here.length === locked.length;
  const isBlocked = isSent || begins.length + ends.length === 0;
  const does = begins.length > 0 && ends.length > 0 ? "Change it" : ends.length > 0 ? `Stop sending them to ${namesOf(ends)}` : begins.length > 0 ? `Let them go to ${namesOf(begins)}` : isToBegin ? "Let them go there" : "Change it";
  const stay = ends.reduce((sum, { went = 0 }) => sum + went, 0);
  useEffect(() => void first.current?.focus(), [isNone]);
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      <p>Each board has its own readers, so each has its own yes. When somebody in {team_name} or their coding session moves, writes or finishes work of a board you tick, its card on Trello changes too. Everybody who can read that board there reads it then.</p>
      <Ticks first={first} rows={here.map((board) => {
        const says = isLocked(board) ? "Brigade may only read it" : readersSaid(read.get(board.id)?.readers, workspace);
        return { id: board.id, name: board.name, says, isTicked: isTicked(board.id), isLocked: isLocked(board), tick: () => setWants((was) => new Map(was).set(board.id, !isTicked(board.id))) };
      })} />
      {unseen && <p className="quiet small" role="status">{unseen} This window goes on asking.</p>}
      {locked.length > 0 && seen && (
        <div className="to-add">
          <p><b>To let changes go to {namesOf(locked)},</b> add Brigade to {locked.length === 1 ? "that board" : "each of them"} on Trello. Then you can tick {locked.length === 1 ? "it" : "them"} here. Its address:</p>
          <Given text={seen.mail_address} />
          <p className="quiet small">Or an admin of {locked.length === 1 ? "that board" : "such a board"} turns on “Workspace editing” there. Then everybody in {(is_whole && workspace) || "the workspace"} can change it too.</p>
        </div>
      )}
      {!isNone && ends.length > 0 && <p className="quiet small">What went to Trello stays there. What waits here to go to {ends.length === 1 ? ends[0]!.name : "one of them"} does not go any more.{stay > 0 && ` ${wentStays(stay)}`}</p>}
      {!isNone && (ends.length === 0 || begins.length > 0) && <p className="quiet small">On Trello it stands under the name Brigade. What ends here is archived there.{begins.some(withFiles) && ` A file that is added here goes onto its card too. ${TAKES_ALONG}`} What was written here until now stays here.</p>}
      {failed && <p role="alert">{failed}</p>}
      <div className="acts stay">
        <button type="button" autoFocus={isNone} onClick={close}>{isNone ? "Close" : isToBegin ? "Not now" : "Leave it as it is"}</button>
        {!isNone && <button type="button" className="first" aria-disabled={isBlocked} onClick={() => isBlocked || void sends()}>{does}</button>}
      </div>
    </Dialog>
  );
}

/** Lets go of some boards, or of all. `at`: those that are ticked at first. */
function LetGoOf({ answer: { boards, is_whole }, at, close }: { answer: FollowedAnswer; at: readonly string[]; close: () => void }) {
  const t = tellsOf(boards[0]!);
  const isJira = t.tool === "Jira";
  const { store: { team_ref } } = useTeam();
  const { items } = useShown();
  const all = boards.filter(({ is }) => is !== "leaving");
  const [pressed, setPressed] = useState(at);
  const ticked = all.filter(({ id }) => pressed.includes(id));
  const { isSent, failed, run } = useAct((failed) => failed || close());
  const first = useRef<HTMLInputElement>(null);
  useEffect(() => void first.current?.focus(), []);
  const isAll = ticked.length === all.length;
  const isBlocked = isSent || ticked.length === 0;
  const coming = ticked.filter(({ is }) => is === "arriving");
  const waiting = ticked.flatMap(({ waits_for: number, name }) => (number === undefined ? [] : [{ number, name, title: items.find(({ kind, number: its }) => !kind && its === number)?.title }]));
  const stays = wentStays(ticked.reduce((sum, { went = 0 }) => sum + went, 0));
  const which = ticked.length === 1 ? ticked[0]!.name : "them";
  const label = `Let go of which ${t.board}s?`;
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      <p>Their work stays here, with its comments and its {isJira ? "keys" : "numbers"}, and nothing {t.at} changes. Nothing follows it any more.</p>
      <Ticks first={first} rows={all.map(({ id, name, cards }) => ({ id, name, says: cards === 1 ? "1 work item" : `${count(cards)} work items`, isTicked: pressed.includes(id), tick: () => setPressed((was) => without(was, id)) }))} />
      {coming.length > 0 && <p>{listed(coming.map(({ name }) => name))} {coming.length === 1 ? "is" : "are"} on the way still. What is here by now stays here, and the rest does not come.</p>}
      {waiting.map(({ number, name, title }) => <p key={number}>Trello has not said yet whether <b>{[number, title].filter(Boolean).join(" ")}</b> got a card there. Mostly it does within a few minutes. If you let go now, Brigade does not find out any more, and you have to look on {name} yourself.</p>)}
      {stays && <p>{stays}</p>}
      {ticked.length > 0 && <p className="quiet small">{isJira ? `Brigade reads nothing more in ${ticked.length === 1 ? ticked[0]!.name : "those spaces"}. It can still open ${ticked.length === 1 ? "it" : "them"}, until somebody takes that away in Jira.` : !isAll ? "The others go on." : is_whole ? "Brigade stays in the workspace until somebody takes it out there." : "Brigade stays on Trello where it was added, until somebody takes it off there."}{isJira && !isAll && ` The other space${all.length - ticked.length === 1 ? " goes" : "s go"} on as before.`} Bring {which} again, and it finds the {t.card}s that are here already.</p>}
      {failed && <p role="alert">{failed}</p>}
      <div className="acts stay">
        <button type="button" onClick={close}>Keep them all</button>
        <button type="button" className="first" aria-disabled={isBlocked} onClick={() => isBlocked || void run(() => forEach(ticked.map(({ id }) => id), (id) => ask("let-go", askOf(team_ref, { id, tool: boards[0]!.tool }), AbortSignal.timeout(LOADS))))}>{ticked.length === 0 ? "Let go" : isAll && ticked.length > 1 ? "Let go of all of them" : `Let go of ${namesOf(ticked, t.board)}`}</button>
      </div>
    </Dialog>
  );
}
