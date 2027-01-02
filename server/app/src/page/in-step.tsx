// The page Trello for a board that is here, in trial (work item 760): whether it is in step, what came, what is another here than there and
// what stayed there; how to pause it, and how to bring it back once Brigade was taken off it.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { ask, Failed, isNotLetIn, LOADS, sentence } from "../core/ask.ts";
import { askOf, clockOf, toolOf } from "../core/followed.ts";
import { takesNew } from "../core/goes-there.ts";
import { useTrial } from "./timeline.tsx";
import { filesGo, goingOf, largeAt, TAKES_ALONG, wentStays } from "../core/files-go.ts";
import { allStays, apartName, apartSaid, askedSaid, barOf, cameLine, isAsked, isMeant, standsOf, stayed, unreadSaid, waitSaid } from "../core/in-step.ts";
import { count, tellsOf } from "../core/look.ts";
import { copiesRow } from "../core/copies.ts";
import { nameThere, numbered } from "../core/elsewhere.ts";
import { dayOf } from "../core/project.ts";
import { trialEnded } from "../core/trials.ts";
import type { BoardFollowed, FollowedAnswer } from "../shapes.ts";
import { isArchived } from "../core/archived.ts";
import { Archived } from "./archived.tsx";
import { CopiesRow, Waiting } from "./copies.tsx";
import { Dialog } from "./dialog.tsx";
import { hasHere } from "./elsewhere.tsx";
import { looksForFollowed } from "./followed.tsx";
import { Given, ListName, useFollowed, useNow, useSeen } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { called, ListMark, Writer } from "./looks.tsx";
import { useShown, useTeam, wasAnOwners, When } from "./team.tsx";
import { useOpenItem, useUi } from "./ui.tsx";

/** Asks the server for something of the owner's, and says what became of it. */
export function useAct(done: (failed?: Failed) => void) {
  const { store: { team_ref }, refused } = useTeam();
  const tool = toolOf(useFollowed());
  const [isSent, setSent] = useState(false);
  const [failed, setFailed] = useState<string>();
  const run = async (asks: () => Promise<unknown>) => {
    if (isSent) return;
    setSent(true);
    setFailed(undefined);
    try {
      await asks();
      done();
    } catch (error) {
      if (error instanceof Failed && error.reason === "not_on") return trialEnded(team_ref, tool);
      // The page stays, without what only an owner can press.
      if (wasAnOwners(team_ref, error)) return;
      if (isNotLetIn(error)) return refused(error);
      if (error instanceof Failed && (error.reason === "not_there" || error.reason === "not_shown")) done(error);
      setFailed(sentence(error));
    } finally {
      setSent(false);
      looksForFollowed();
    }
  };
  return { isSent, failed, run };
}

/** What is so, at the top, with what can be done about it. */
export function ItsState({ board, answer, isYours, lets }: { board: BoardFollowed; answer: FollowedAnswer; isYours: boolean; lets: ReactNode }) {
  const { store: { team_ref } } = useTeam();
  const shown = useShown();
  const now = useNow() + clockOf(team_ref);
  const { paused } = board;
  const by = paused && (paused.by === shown.you ? "You" : called(shown, shown.people.find(({ id }) => id === paused.by)?.name));
  const stands = standsOf(board, answer, now, by, isYours);
  const back = useTakesBack(board);
  const ui = useUi();
  const goesOn = useAct(() => undefined);
  const icon = { "in step": "check", asking: "waits", behind: "waits", paused: "waits", cut: "link", barred: "waits" } as const;
  const look = { "in step": "its-state", asking: "its-state is-paused", behind: "its-state is-moving", paused: "its-state is-paused", cut: "its-state is-stopped", barred: "its-state is-moving" };
  return (
    <div className={look[stands.is]}>
      <Icon is={icon[stands.is]} />
      <div>
        <h2 aria-live="polite">{stands.title}</h2>
        <p className={stands.is === "cut" || stands.is === "barred" ? undefined : "quiet small"}>{stands.says}</p>
        {(back.failed ?? goesOn.failed) && <p role="alert">{back.failed ?? goesOn.failed}</p>}
        {isYours && stands.is === "cut" && <p className="acts">{stands.back && (board.tool === "jira"
          // Whoever closed the space may have meant it, so it is shown to be theirs anew.
          ? <button type="button" className="first" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "from-jira", back: board })}>Bring it back…</button>
          : <button type="button" className="first" aria-disabled={back.isSent} onClick={back.brings}>Bring it back</button>)}{lets}</p>}
        {isYours && stands.is === "paused" && <p><button type="button" className="first" aria-disabled={goesOn.isSent} onClick={() => void goesOn.run(() => ask("pause", { ...askOf(team_ref, board), is_paused: false }, AbortSignal.timeout(LOADS)))}>Go on</button></p>}
      </div>
      {board.link && <a className="button" href={board.link} target="_blank" rel="noopener noreferrer">Open it {tellsOf(board).at} <Icon is="out" /></a>}
      {back.dialog}
    </div>
  );
}

/** Brings a board back that was cut off. Where something is to be done on Trello first, a window says what. `isWhole`: it came with its workspace, whose people can see it unless it is private. */
export function useTakesBack({ id, name }: Pick<BoardFollowed, "id" | "name">, isWhole = false): { brings: () => void; isSent: boolean; failed: string | undefined; dialog: ReactNode } {
  const { store: { team_ref } } = useTeam();
  const [helps, setHelps] = useState<string>();
  const { run, isSent, failed } = useAct((failed) => setHelps(failed?.reason));
  const brings = () => void run(() => ask("take-back", { team_ref, board: id }, AbortSignal.timeout(LOADS)));
  return {
    brings, isSent, failed: helps ? undefined : failed,
    dialog: helps && <BringsBack key={helps} board={id} name={name} isToShow={helps === "not_shown"} isWhole={isWhole} says={isWhole && helps === "not_there" ? "Brigade cannot see that board on Trello." : failed} isSent={isSent} again={brings} close={() => setHelps(undefined)} />,
  };
}

/** Has it wait: what changes there meanwhile comes when it goes on. */
export function Pauses({ board }: { board: BoardFollowed }) {
  const { store: { team_ref } } = useTeam();
  const { isSent, failed, run } = useAct(() => undefined);
  return <><button type="button" aria-disabled={isSent} onClick={() => void run(() => ask("pause", { ...askOf(team_ref, board), is_paused: true }, AbortSignal.timeout(LOADS)))}>Pause</button>{failed && <span role="alert"> {failed}</span>}</>;
}

/** Whether what changes here goes there too, and for an owner of the team how that begins and ends. */
export function Changes({ board, isYours, others }: { board: BoardFollowed; isYours: boolean; others: readonly BoardFollowed[] }) {
  const shown = useShown();
  const [asks, setAsks] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const { name, writes, paused, cut } = board;
  // A board that was cut off asks its owner anew once it is back, but for one that is only closed there.
  const isOver = cut !== undefined && cut.is !== "closed";
  const goes = writes && !isOver;
  const waits = goes && (cut ? `While ${name} is closed on Trello nothing goes there. What is changed here meanwhile goes once it is open again.` : paused ? `While ${name} is paused nothing goes there. What is changed here meanwhile goes once it goes on.` : barOf(board) && `They go to ${name} once Brigade may write there again.`);
  const who = (by: string | undefined) => (by === shown.you ? "You" : called(shown, shown.people.find(({ id }) => id === by)?.name) ?? "An owner of the team");
  const files = goingOf(board) === "goes" ? board.files!.goes! : undefined;
  // Files can have a yes of their own, by another owner and on another day.
  const allowed = writes && `${who(writes.by)} allowed it on ${dayOf(writes.since)}${files?.since && (files.by !== writes.by || dayOf(files.since) !== dayOf(writes.since)) ? `, and ${files.by === shown.you ? "you" : who(files.by).replace(/^An owner/, "an owner")} allowed it for files on ${dayOf(files.since)}` : ""}.`;
  const close = () => {
    setAsks(false);
    // The button is another one by then, in the same place, or there is none.
    requestAnimationFrame(() => (button.current ?? heading.current)?.focus());
  };
  return (
    <section aria-label="Changes made here">
      <h3 ref={heading} tabIndex={-1}>{waits ? "Changes made here wait" : goes ? `Changes made here go to ${name}` : "Changes made here stay here"}</h3>
      <p className="quiet">{waits || (goes ? `What is moved, written, assigned or ended here changes its card there too${files ? ", and a file that is added here goes onto it. Everybody who can read that board there reads it." : ", and everybody who can read that board there reads it."} ${allowed}` : writes ? `Nothing goes to Trello while ${name} is cut off, and what is changed here meanwhile stays here. Once the board is back, an owner of the team can let changes go there again.` : "A work item that is moved or commented on here keeps its place on Trello.")}</p>
      {takesNew(board) && <NewWork board={board} isYours={isYours} other={others.find(({ new_work }) => new_work)?.name} />}
      {isYours && (goes || !cut) && <p><button ref={button} type="button" aria-haspopup="dialog" onClick={() => setAsks(true)}>{writes ? "Stop sending changes…" : "Let them go to Trello…"}</button></p>}
      {asks && <LetsThemGo board={board} isToGo={!goes} waits={Boolean(waits || board.held)} isRead={!paused && !cut} close={close} />}
    </section>
  );
}

/** Whether what is made here goes there too, which its owner says apart from what changes here. */
function NewWork({ board, isYours, other }: { board: BoardFollowed; isYours: boolean; /** The board that has it now, and gives it up: a work item has one card. */ other: string | undefined }) {
  const { id, name, new_work } = board;
  const hasFiles = useTrial("files") !== undefined;
  const { store: { team_ref } } = useTeam();
  const [asks, setAsks] = useState(false);
  const row = useRef<HTMLInputElement>(null);
  const sends = (is_on: boolean) => ask("new-work", { team_ref, board: id, is_on }, AbortSignal.timeout(LOADS));
  const stops = useAct(() => undefined);
  const close = () => {
    setAsks(false);
    requestAnimationFrame(() => row.current?.focus());
  };
  const from = new_work ? undefined : other;
  const says = new_work ? "Whoever adds something can still keep it here." : from && isYours ? `New work goes to ${from} now. Turn this on, and it goes to ${name} instead.` : "Whoever adds something can still put it there.";
  if (!isYours) return <p className="quiet">{new_work ? `New work goes there too. ${says}` : `New work ${from ? `goes to ${from}` : "stays here"}. ${says}`}</p>;
  // Turned on it asks first, because others read it then. To stop needs no question: what is there stays there.
  const press = () => (new_work ? void stops.run(() => sends(false)) : setAsks(true));
  return (
    <>
      <label className="switch-row new-work"><span>New work goes there too<span className="quiet small">{says}</span></span><input ref={row} type="checkbox" role="switch" aria-haspopup={new_work ? undefined : "dialog"} aria-disabled={stops.isSent} checked={new_work !== undefined} onChange={press} /></label>
      {stops.failed && <p role="alert">{stops.failed}</p>}
      {asks && <LetsNewGo name={name} files={filesGo(board, hasFiles)} from={from} sends={() => sends(true)} close={close} />}
    </>
  );
}

export function LetsNewGo({ name: called, files: goes, from: had, sends, close }: { name: string; files: ReturnType<typeof filesGo>; from: string | undefined; sends: () => Promise<unknown>; close: () => void }) {
  const { team_name } = useShown();
  // What is read here stays what it was asked.
  const [name] = useState(called);
  const [from] = useState(had);
  const [files] = useState(goes);
  const { isSent, failed, run } = useAct((failed) => failed || close());
  const label = `Let new work go to ${name} too?`;
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      <p>Whatever somebody in {team_name} or their coding session adds from now on gets a card there, unless they keep it here. Everybody who can read {name} reads it{files === "go" && ", with its files"}, and what is written on it later.{files === "unknown" && " Its files go there too if an owner of the team lets files go there."}{from && ` It no longer goes to ${from}.`}</p>
      {failed && <p role="alert">{failed}</p>}
      <div className="acts">
        <button type="button" autoFocus onClick={close}>Not now</button>
        <button type="button" className="first" aria-disabled={isSent} onClick={() => void run(sends)}>Let it go there</button>
      </div>
    </Dialog>
  );
}

export function LetsThemGo({ board, isToGo: now, waits, isRead, close }: { board: BoardFollowed; isToGo: boolean; /** That something can wait here to go there. */ waits: boolean; isRead: boolean; close: () => void }) {
  const { store: { team_ref } } = useTeam();
  const { name: called, files, went } = board;
  const hasFiles = files !== undefined && files.is !== "no";
  // Another owner may press it meanwhile, and what is read here stays what it was asked.
  const [isToGo] = useState(now);
  const [name] = useState(called);
  const [stays] = useState(wentStays(went));
  const [withFiles] = useState(hasFiles);
  const { isSent, failed, run } = useAct((failed) => failed || close());
  const label = isToGo ? `Let changes go to ${name}?` : `Stop sending changes to ${name}?`;
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      {isToGo ? (
        <>
          <p>What is moved, written, assigned or ended here from now on changes its card there too{withFiles && ", and a file that is added here goes onto it"}. Everybody who can read {name} on Trello reads it: also what the team’s coding sessions write, with the name of whoever they work for.</p>
          <p><b>What ends here is archived there.</b> A release that ends many work items archives as many cards.</p>
          <p className="quiet small">What was changed here before now does not go there, and new work stays here.{withFiles && ` ${TAKES_ALONG}`} You can stop it at any time.</p>
        </>
      ) : <><p>What changes here stays here from now on. What went to {tellsOf(board).tool} stays there{isRead && ", and what changes there goes on coming here"}.</p>{stays && <p>{stays}</p>}{waits && <p>What waits here does not go there any more.</p>}</>}
      {failed && <p role="alert">{failed}</p>}
      <div className="acts">
        <button type="button" autoFocus onClick={close}>{isToGo ? "Not now" : "Go on sending them"}</button>
        <button type="button" className="first" aria-disabled={isSent} onClick={() => void run(() => ask("write-back", { ...askOf(team_ref, board), is_on: isToGo, ...(isToGo && withFiles && { with_files: true }) }, AbortSignal.timeout(LOADS)))}>{isToGo ? "Let them go there" : "Stop sending them"}</button>
      </div>
    </Dialog>
  );
}

/** What is to be done on Trello before it can be brought back: what the server missed there. */
function BringsBack({ board, name, isToShow, isWhole, says, isSent, again, close }: { board: string; name: string; /** That it is this team's. */ isToShow: boolean; isWhole: boolean; says: string | undefined; isSent: boolean; again: () => void; close: () => void }) {
  const { answer, failed, isNew, another } = useSeen(close, isToShow);
  const isShown = answer?.boards.some(({ id }) => id === board) ?? false;
  // The name did its work on another board, and this one needs one of its own.
  const isMissed = isToShow && answer !== undefined && !answer.word && !isShown;
  const [wasMissed, setWasMissed] = useState(false);
  useEffect(() => {
    if (isMissed) setWasMissed(true), another();
  }, [isMissed]);
  return (
    <Dialog label={`Bring ${name} back`} close={close}>
      <h2>Bring {name} back</h2>
      {says && !(isToShow && answer && !answer.word) && <p role="alert">{says}</p>}
      {!answer || isMissed ? <p className="quiet" role="status">{failed ?? "Asking Trello…"}</p> : isToShow && answer.word ? (
        <div className="to-do"><p><b>Make a list there with this name, as an admin of the board,</b> so that we know it is still yours. You can archive it once the board is back here.</p><ListName word={answer.word} isNew={isNew} missedOn={wasMissed ? name : undefined} /></div>
      ) : isToShow ? <p role="status"><b>We see that it is yours.</b> Press “Bring it back”.</p> : <div className="to-do"><p><b>Add Brigade to {name} on Trello,</b> as you would a colleague. Its address:</p><Given text={answer.mail_address} />{isWhole && <p className="quiet small or-else">Or, where somebody made the board private, let the whole workspace see it again.</p>}</div>}
      <p className="quiet small">The cards are known, and nothing comes twice.</p>
      <div className="acts">
        <button type="button" onClick={close}>Close</button>
        <button type="button" className="first" aria-disabled={isSent} onClick={again}>Bring it back</button>
      </div>
    </Dialog>
  );
}

export const Its = ({ name, count: many, children }: { name: string; count?: number | undefined; children: ReactNode }) => (
  <section aria-label={name}>
    <h3>{name}{many !== undefined && <span className="quiet"> {count(many)}</span>}</h3>
    {children}
  </section>
);

/** A work item, with what is to say of it under its title. */
function Row({ id, number, title, says, mark, end }: { id: string | undefined; /** What it is called by. */ number: string | undefined; title: string; says: string; mark: ReactNode; end?: ReactNode }) {
  const open = useOpenItem();
  const words = <>{mark}<span className="change"><span className="title">{number !== undefined && <><span className="number">{number}</span> </>}{title}</span><span className="quiet small">{says}</span></span>{end && <span className="end quiet small">{end}</span>}</>;
  return <li>{id ? <a href={open.address(id)} data-id={id} onClick={(event) => open.click(event, id)}>{words}</a> : <div className="room">{words}</div>}</li>;
}

const AT_FIRST = 8;
/** The first of many, and all of them for whoever asks. */
export function Some<T>({ of, last, children }: { of: readonly T[]; /** What always stands, after them. */ last?: ReactNode; children: (one: T) => ReactNode }) {
  const [all, setAll] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  const isShort = !all && of.length > AT_FIRST + 1;
  return (
    <>
      <ul className="lines" ref={list} tabIndex={-1}>{(isShort ? of.slice(0, AT_FIRST) : of).map(children)}{last}</ul>
      {isShort && <button type="button" className="plain more" onClick={() => (setAll(true), list.current?.focus())}>Show all {count(of.length)}<Icon is="open" /></button>}
    </>
  );
}

/** What is another here than there, what came, and what stayed there, each with its board's name before it where they are several. */
export function ItsWork({ boards, came: all = [], isYours, isOne }: { boards: readonly BoardFollowed[]; came: FollowedAnswer["came"]; isYours: boolean; /** No other board is here. */ isOne: boolean }) {
  const shown = useShown();
  const names = new Map(boards.map(({ id, name }) => [id, boards.length > 1 ? `${name}: ` : ""]));
  const on = (board: string): string => names.get(board) ?? "";
  const came = all.filter((one) => names.has(one.board));
  const t = tellsOf(boards[0] ?? {});
  // A roadmap item can have the number of a work item.
  const items = shown.items.filter(({ kind }) => !kind);
  const byNumber = new Map(items.map((item) => [item.number, item]));
  const stays = boards.flatMap((its) => stayed(its.left ?? [], its.files, its).map((one) => ({ ...one, key: `${its.id} ${one.key}`, board: its.id })));
  const archived = boards.filter(isArchived);
  const copied = boards.filter(({ space }) => copiesRow(space?.copies));
  const [seen, setSeen] = useState<string>();
  const isSeen = boards.find(({ id }) => id === seen);
  // One that does not go there says why, and stands there alone.
  const none = boards.flatMap((its) => {
    const { stays: kept = [], files } = its;
    const larges = files?.goes?.items ?? [];
    return [...new Set([...kept, ...larges].map(({ number }) => number))].flatMap((number) => {
      const item = byNumber.get(number);
      if (!item) return [];
      const why = kept.filter((one) => one.number === number && !isMeant(one));
      const asked = why.find(isAsked);
      const large = larges.find((one) => one.number === number);
      const says = [asked ? askedSaid(asked, t) : allStays(why, hasHere(shown, item, its)), large && largeAt(large, files?.goes?.limit)].filter(Boolean).join(" ");
      return says ? [{ item, board: its.id, says, waits: why.some((one) => one.why === "waits"), isUnread: why.some((one) => one.why === "unread") }] : [];
    });
  });
  // In the order of the board, as its items are.
  const places = new Map(items.map(({ id }, nth) => [id, nth]));
  none.sort((a, b) => places.get(a.item.id)! - places.get(b.item.id)!);
  // Those that wait for one answer all say the same.
  const waiting = none.filter(({ waits }) => waits).length;
  const unread = none.filter(({ isUnread }) => isUnread).length;
  const here = none.filter(({ waits, isUnread }) => !isUnread && !(waits && waiting > 1));
  const apart = boards.flatMap(({ id: board, apart: others = [], stays: kept = [] }) => others.filter(({ number }) => !kept.some((one) => one.number === number)).map((one) => ({ one, board })));
  const apart_count = boards.reduce((sum, { apart: others = [], apart_count: many = 0 }) => sum + many - others.length, apart.length);
  const listOf = (id: string) => shown.byId.get(id)?.list;
  const calledBy = ({ id, number }: { id: string; number: number }) => numbered(shown.byId.get(id) ?? { number });
  return (
    <>
      {isSeen && <Waiting board={isSeen} isYours={isYours} close={() => (setSeen(undefined), copied.length === 0 && document.querySelector<HTMLElement>(".page h1")?.focus({ preventScroll: true }))} />}
      {waiting > 1 && <p className="quiet small">{waitSaid(waiting, t)}</p>}
      {unread > 0 && <div className="lost" role="note"><p>{unreadSaid(unread, t)}</p></div>}
      {here.length > 0 && (
        <Its name={`Does not go to ${t.tool}`} count={here.length}>
          <Some of={here}>{({ item, board, says }) => <Row key={`${board} ${item.id}`} id={item.id} number={numbered(item)} title={item.title} says={`${on(board)}${says}`} mark={<ListMark shown={shown} list={item.list} />} />}</Some>
        </Its>
      )}
      {apart.length > 0 && (
        <Its name={apartName(apart.map(({ one }) => one), t)} count={apart_count}>
          <Some of={apart}>{({ one, board }) => <Row key={one.id} {...one} number={calledBy(one)} says={`${on(board)}${apartSaid(one, t)}`} mark={listOf(one.id) ? <ListMark shown={shown} list={listOf(one.id)!} /> : <Icon is="page" />} />}</Some>
          {apart_count > apart.length && <p className="quiet small">And {count(apart_count - apart.length)} more.</p>}
        </Its>
      )}
      {came.length > 0 && (
        <Its name="What came">
          <Some of={came}>{(one) => <Row key={`${one.id} ${one.at} ${one.what}`} {...one} number={calledBy(one)} says={`${on(one.board)}${cameLine(one, nameThere(one.by, one.theirs, shown.people))}`} mark={<Writer shown={shown} name={one.by} id={undefined} theirs={one.theirs} />} end={<When at={one.at} />} />}</Some>
        </Its>
      )}
      {(stays.length > 0 || archived.length > 0 || copied.length > 0) && (
        <Its name="What did not come" count={stays.length + archived.length + copied.length}>
          <Some of={stays} last={[...copied.map((its) => <CopiesRow key={`copies ${its.id}`} board={its} see={() => setSeen(its.id)} />), ...archived.map((its) => <Archived key={its.id} board={its} isYours={isYours} isOne={isOne} />)]}>{({ key, board, card, title, says, isPassword }) => <Row key={key} id={card === undefined ? undefined : byNumber.get(card)?.id} number={card === undefined ? undefined : numbered(byNumber.get(card) ?? { number: card })} title={title || byNumber.get(card!)?.title || ""} says={`${on(board)}${says}`} mark={<Icon is={isPassword ? "lock" : "page"} />} />}</Some>
          {boards.some(({ tool }) => tool === "jira") && <p className="quiet small">Comments{boards.some(({ files }) => files && files.is !== "no") && " and files"} that Jira does not show to Brigade do not come here either, and we cannot count them.</p>}
        </Its>
      )}
    </>
  );
}
