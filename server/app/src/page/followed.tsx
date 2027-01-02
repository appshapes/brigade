// The page Trello, in trial (work item 759), and the page Jira (work item 834): the board or the space whose work is here, who brought it and
// how to let go of it.

import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { useNavigate } from "@tanstack/react-router";
import { ask, Failed, inTurn, isNotLetIn, LOADS, sentence } from "../core/ask.ts";
import { ofArchived } from "../core/archived.ts";
import { wentStays } from "../core/files-go.ts";
import { againIn, askOf, clockOf, failureOf, heardFollowed, howFar, isNews, known, LATER, nextIn, notHeard, onFollowed, stopsBy, toolOf } from "../core/followed.ts";
import { barSaid, isCut, numbersSaid } from "../core/in-step.ts";
import { wereCopies } from "../core/copies.ts";
import { count, tellsOf } from "../core/look.ts";
import { dayOf } from "../core/project.ts";
import { trialEnded } from "../core/trials.ts";
import type { BoardFollowed, FollowedAnswer } from "../shapes.ts";
import { Empty, PAGES } from "./bar.tsx";
import { Dialog } from "./dialog.tsx";
import { FilesThere } from "./files-come.tsx";
import { BringAnother } from "./from-jira.tsx";
import { AsksToBring, useFollowed, useFrom } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { ToJira } from "./to-jira.tsx";
import { Changes, ItsState, ItsWork, Pauses } from "./in-step.tsx";
import { WhoIsWho } from "./who-is.tsx";
import { Several } from "./workspace.tsx";
import { called } from "./looks.tsx";
import { useOwns } from "./owners.tsx";
import { useShown, useTeam, wasAnOwners } from "./team.tsx";
import { useFollows } from "./timeline.tsx";
import { useQuery, useWhere } from "./ui.tsx";

/** Asks the server at once what is followed. */
const wakes = new Set<() => void>();
export const looksForFollowed = (): void => {
  for (const wake of wakes) wake();
};

/** Keeps what is followed up to date, and says over the page that a board is on its way. */
export function Follows(): ReactNode {
  const isOn = useFollows();
  const { store } = useTeam();
  const { team_ref } = store;
  const answer = useFollowed();
  const tool = toolOf(answer);
  const theirs = known(useShown());
  const { page, team } = useWhere();
  const { board } = useQuery();
  const isYours = useFrom(tool);
  const navigate = useNavigate();
  const isWatched = useRef(false);
  const isItsPage = page === tool && board === undefined;
  isWatched.current = isItsPage;
  useEffect(() => {
    if (!isOn) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let [next, failures] = [LATER, 0];
    const over = new AbortController();
    const turn = inTurn();
    // Nobody looks at a page that is behind others: it is asked for when somebody comes back to it.
    const waits = () => {
      clearTimeout(timer);
      timer = document.hidden ? undefined : setTimeout(() => void asks(), next);
    };
    const asks = async () => {
      clearTimeout(timer);
      const isLast = turn();
      try {
        const answer = await ask("followed", { team_ref }, AbortSignal.any([over.signal, AbortSignal.timeout(20_000)]));
        if (over.signal.aborted || !isLast()) return;
        failures = 0;
        next = nextIn(answer, isNews(team_ref, answer), next === LATER ? 0 : next, isWatched.current);
        for (const said of heardFollowed(team_ref, answer)) store.say(said, false, true);
      } catch (error) {
        if (over.signal.aborted) return;
        if (error instanceof Failed && error.reason === "not_on") return trialEnded(team_ref, "trello"), trialEnded(team_ref, "jira");
        notHeard(team_ref, sentence(error));
        next = againIn(error instanceof Failed ? error.wait : undefined, failures++);
      }
      waits();
    };
    const turned = () => (document.hidden ? clearTimeout(timer) : void asks());
    const wake = () => void asks();
    wakes.add(wake);
    document.addEventListener("visibilitychange", turned);
    wake();
    return () => {
      document.removeEventListener("visibilitychange", turned);
      wakes.delete(wake);
      over.abort();
      clearTimeout(timer);
    };
  }, [isOn, store, team_ref, theirs]);
  const coming = isOn && !isItsPage ? answer?.boards.filter((one) => one.is === "arriving" && (isYours || !stopsBy(one)?.isStopped)) : undefined;
  // Of one that is here the owner alone is told, when it does not go on without them.
  const cut = isOn && isYours && !isItsPage ? answer?.boards.filter(isCut) : undefined;
  const all = answer?.is_whole && answer.workspace ? answer.workspace : undefined;
  const see = (words: string) => <button type="button" onClick={() => void navigate({ to: `/$team/${tool}`, params: { team: team! } })}>{words}</button>;
  // Of several one line says it, and the page of the tool says it of each.
  const goes = (coming ?? []).filter((one) => !stopsBy(one)?.isStopped);
  const isMany = goes.length > 1;
  const t = tellsOf({ tool });
  const here = answer?.boards.filter(({ is }) => is === "here").length ?? 0;
  const cuts = cut && cut.length > 1 ? cut : undefined;
  return [
    isMany && <div key="on their way" className="state-bar is-quiet"><p><span role="status">{all && goes.length + answer!.boards.filter(({ is, since }) => is === "here" && since === goes[0]!.since).length === answer!.boards.length ? `${all} is on its way from ${t.tool}.` : `${count(goes.length)} ${t.board}s are on their way from ${t.tool}.`}</span> {count(here)} of {count(answer!.boards.length)} {t.board}s {here === 1 ? "is" : "are"} here.</p></div>,
    cuts && <div key="cut" className="state-bar"><p><span role="status">{count(cuts.length)} {t.board}s are not read from {t.tool} any more.</span> The page {t.tool} says why.</p>{see("See to it")}</div>,
    ...[...(coming ?? []).filter((one) => !isMany || !goes.includes(one)), ...(cuts ? [] : (cut ?? []))].map((one) => {
    if (one.is === "here") {
      const [what, then] = barSaid(one, Date.now() + clockOf(team_ref), all !== undefined);
      return <div key={one.id} className="state-bar"><p><span role="status">{what}</span> {then}</p>{see("See to it")}</div>;
    }
    const stops = stopsBy(one);
    // Only whoever can do something about it is told, and where.
    if (stops?.isStopped) return <div key={one.id} className="state-bar"><p><span role="status">{one.name} stopped on its way from {PAGES[tool].name}.</span> {stops.is}</p>{see("See what to do")}</div>;
    return <div key={one.id} className="state-bar is-quiet"><p><span role="status">{one.name} is on its way from {PAGES[tool].name}.</span> {howFar(one)} {stops?.is}</p></div>;
    }),
  ];
}

export function FollowedPage({ tool }: { tool: "trello" | "jira" }): ReactNode {
  const answer = useFollowed();
  const { store: { team_ref } } = useTeam();
  const failed = useSyncExternalStore(onFollowed, () => failureOf(team_ref));
  const isYours = useFrom(tool);
  const owner = useOwns();
  const [leaves, setLeaves] = useState<string>();
  const top = useRef<HTMLHeadingElement>(null);
  useEffect(looksForFollowed, []);
  // The button that opened the dialog goes with the board, and whoever pressed it goes on at the page.
  const isGone = useRef(false);
  // As it is by now, and none when somebody let go of it in another tab.
  const leaving = isYours ? answer?.boards.find(({ id, is }) => id === leaves && is !== "leaving") : undefined;
  useEffect(() => {
    if (leaves !== undefined && !leaving) (isGone.current = true), setLeaves(undefined);
    if (leaves === undefined && isGone.current) (isGone.current = false), top.current?.focus();
  }, [leaves, leaving]);
  // What only an owner can press goes with their place or with the last board, and the focus that was on it would be nowhere.
  const can = isYours && !!answer?.boards.some(({ is }) => is !== "leaving");
  const owned = useRef(can);
  useEffect(() => {
    // Safari gives a button that is clicked no focus, and the page has it instead.
    const at = document.activeElement;
    if (owned.current && !can && (at === document.body || at?.id === "main")) top.current?.focus({ preventScroll: true });
    owned.current = can;
  }, [can]);
  if (!answer) return <div className="page"><h1 className="said">{PAGES[tool].name}</h1><p className="quiet" role="status">{failed ? `${failed} This page goes on asking.` : `Asking what is here from ${PAGES[tool].name}…`}</p></div>;
  const { boards, workspace } = answer;
  const let_go = tool === "jira" ? (answer.let_go_jira ?? 0) : answer.let_go;
  const { name, one } = { trello: { name: "Trello", one: "board" }, jira: { name: "Jira", one: "space" } }[tool];
  const of = `${let_go === 1 ? "One work item here is" : `${count(let_go)} work items here are`} from`;
  return (
    <div className="page trello">
      <h1 ref={top} tabIndex={-1} className="said">{name}</h1>
      {boards.length === 0 ? (
        <>
          <Empty icon="link" title={`No ${one} from ${name} comes here.`}>{let_go > 0 && <p className="quiet">{of} one that this team has let go of.</p>}{!owner && <p className="quiet">An owner of your team can bring one.</p>}</Empty>
          <AsksToBring of={(where) => <span>Is some of the work {where}?</span>} />
        </>
      ) : boards.length > 1 || answer.is_whole ? <Several answer={answer} isYours={isYours} /> : boards.map((board) => <One key={board.id} board={board} isLast={board.id === boards.findLast(({ is }) => is === "here")?.id} answer={answer} workspace={workspace} letGo={isYours ? () => setLeaves(board.id) : undefined} />)}
      {boards.length > 0 && let_go > 0 && !answer.is_whole && <p className="quiet small">{of} {tool === "jira" ? "a space in Jira" : "a Trello board"} that this team has let go of.</p>}
      {leaving && <LetGo board={leaving} close={() => setLeaves(undefined)} gone={() => ((isGone.current = true), setLeaves(undefined))} />}
    </div>
  );
}

function One({ board, answer, workspace, letGo, isLast }: { board: BoardFollowed; isLast: boolean; answer: FollowedAnswer; workspace: string; letGo: (() => void) | undefined }) {
  const shown = useShown();
  const { name, link, by, since, is, cards } = board;
  const t = tellsOf(board);
  const from = workspace && (board.tool === "jira" ? `, from ${workspace}` : `, from the workspace ${workspace}`);
  const who = by === shown.you ? "You" : (called(shown, shown.people.find(({ id }) => id === by)?.name) ?? "Somebody of the team");
  const day = dayOf(since);
  const stops = stopsBy(board);
  const lets = letGo && <button type="button" aria-haspopup="dialog" onClick={letGo}>Let go of it…</button>;
  if (is === "here") return <Here isLast={isLast} board={board} answer={answer} lets={lets} end={<>{who} brought it here on {day}{from}. {cards === 1 ? "One work item is" : `${count(cards)} work items are`} from it{board.anew && (cards === 1 ? ", with a new number" : ", with new numbers")}{ofArchived(board)}.{wereCopies(board)}</>} />;
  // Where that is what helps, it stands beside the reason.
  const isBeside = stops?.isStopped && !stops.isForOperator;
  return (
    <section className="followed" aria-label={name}>
      <div className={stops?.isStopped ? "its-state is-stopped" : "its-state is-moving"}>
        <Icon is={stops?.isStopped ? "link" : "waits"} />
        <div>
          <h2 aria-live="polite">{is === "leaving" ? `${name} is being let go of` : stops?.isStopped ? `${name} stopped on its way` : `${name} is on its way`}</h2>
          {is === "arriving" && <p className="quiet small">{howFar(board)} {!stops && "It goes on by itself, also when you close this page."}</p>}
          {stops && <p><b>{stops.is}</b> {stops.isStopped && !stops.isForOperator && !letGo ? "An owner of your team can see to it." : stops.then}</p>}
          {isBeside && lets && <p>{lets}</p>}
        </div>
        {link && <a className="button" href={link} target="_blank" rel="noopener noreferrer">Open it {t.at} <Icon is="out" /></a>}
      </div>
      {is !== "leaving" && (
        <>
          {cards > 0 && <StaysHere at={t.at} />}
          <p className="quiet small">{who} brought it here on {day}{from}.</p>
          {!isBeside && lets && <p>{lets}</p>}
        </>
      )}
    </section>
  );
}

function StaysHere({ at }: { at: string }) {
  return (
    <section aria-label="Changes made here">
      <h3>Changes made here stay here</h3>
      <p className="quiet">A work item that is moved or commented on here keeps its place {at}.</p>
    </section>
  );
}

/** One that is here: how it stands, what there is to tell, and how it is paused or let go of. */
function Here({ board, answer, lets, end, isLast }: { board: BoardFollowed; /** The people are those of all boards, and stand once. */ isLast: boolean; answer: FollowedAnswer; lets: ReactNode; end: ReactNode }) {
  const isYours = !!lets;
  const isWaiting = isCut(board);
  const t = tellsOf(board);
  // One time for all of them, with the first whose cards keep theirs.
  const says = board.id === answer.boards.find((one) => one.is === "here" && !one.anew)?.id;
  const numbers = says && numbersSaid(answer.numbers_from ?? [], !board.renumbered, t);
  return (
    <section className="followed" aria-label={board.name}>
      <ItsState board={board} answer={answer} isYours={isYours} lets={lets} />
      <ItsWork boards={[board]} came={answer.came} isYours={isYours} isOne={answer.boards.filter(({ is }) => is === "here").length === 1} />
      {isLast && <WhoIsWho tool={toolOf(answer)} has={board.space?.has} isYours={isYours} canChange={isYours && answer.boards.every(({ is }) => is === "here")} />}
      <FilesThere board={board} isYours={isYours} />
      {board.tool === "jira" ? <ToJira board={board} isYours={isYours} /> : <Changes board={board} isYours={isYours} others={answer.boards.filter((one) => one !== board)} />}
      <p className="quiet small">{end}{numbers && <> {numbers}</>}</p>
      {isYours && !isWaiting && <p className="acts">{!board.paused && <Pauses board={board} />}{lets}{board.tool === "jira" && <BringAnother inRow />}</p>}
    </section>
  );
}

function LetGo({ board, close, gone }: { board: BoardFollowed; close: () => void; gone: () => void }) {
  const { name, is, cards, waits_for, went, held, cut, tool } = board;
  const t = tellsOf(board);
  const { store: { team_ref }, refused } = useTeam();
  const { items } = useShown();
  const [isSent, setSent] = useState(false);
  const [failed, setFailed] = useState<string>();
  const lets = async () => {
    setSent(true);
    setFailed(undefined);
    try {
      await ask("let-go", askOf(team_ref, board), AbortSignal.timeout(LOADS));
      looksForFollowed();
      gone();
    } catch (error) {
      if (error instanceof Failed && error.reason === "not_on") return close(), trialEnded(team_ref, tool === "jira" ? "jira" : "trello");
      if (wasAnOwners(team_ref, error)) return close();
      if (isNotLetIn(error)) return close(), refused(error);
      setSent(false);
      setFailed(sentence(error));
    }
  };
  const kept = tool === "jira" ? "key" : "number";
  const stay = cards === 1 ? `The one work item stays here, with its comments and its ${kept}` : `All ${count(cards)} work items stay here, with their comments and their ${kept}s`;
  return (
    <Dialog label={`Let go of ${name}?`} close={close}>
      <h2>Let go of {name}?</h2>
      <p>The board here and the {t.board} {t.at} go their own ways from now on. {is === "arriving" ? `What is here by now stays here, and the rest does not come. Nothing ${t.at} changes.` : `${stay}, and nothing ${t.at} changes.`}</p>
      {waits_for !== undefined && <p>Trello has not said yet whether <b>{[waits_for, items.find(({ kind, number }) => !kind && number === waits_for)?.title].filter(Boolean).join(" ")}</b> got a card there. Mostly it does within a few minutes. If you let go now, Brigade does not find out any more, and you have to look on {name} yourself.</p>}
      {wentStays(went) && <p>{wentStays(went)}</p>}
      <p className="quiet small">{tool === "jira" ? `Brigade reads nothing more in that space.${held === "gone" || cut ? "" : " It can still open it, until somebody takes that away in Jira."}` : "Brigade stays on Trello where it was added, until somebody takes it off there."} If you bring {name} here again, Brigade finds the {t.card}s that are here already.</p>
      {failed && <p role="alert">{failed}</p>}
      <div className="acts">
        <button type="button" autoFocus onClick={close}>Keep it</button>
        <button type="button" className="first" aria-disabled={isSent} onClick={() => isSent || void lets()}>Let go of it</button>
      </div>
    </Dialog>
  );
}

/** Goes to the board once one is on its way, where its cards show up. */
export function useToBoard(): () => void {
  const { team } = useWhere();
  const navigate = useNavigate();
  return () => void navigate({ to: "/$team/board", params: { team } });
}
