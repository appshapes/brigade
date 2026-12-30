// The page Trello, in trial (work item 759): the board whose work is here, who brought it and how to let go of it.

import { useEffect, useState, useSyncExternalStore, type ReactNode } from "react";
import { useNavigate } from "@tanstack/react-router";
import { ask, Failed, inTurn, isNotLetIn, LOADS, sentence } from "../core/ask.ts";
import { followedOf, heardFollowed, howFar, isMoving, known, onFollowed } from "../core/followed.ts";
import { count } from "../core/look.ts";
import { dayOf } from "../core/project.ts";
import { trialEnded } from "../core/trials.ts";
import type { BoardFollowed, FollowedAnswer } from "../shapes.ts";
import { Empty } from "./bar.tsx";
import { Dialog } from "./dialog.tsx";
import { AsksForTrello, useFromTrello } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { called } from "./looks.tsx";
import { useShown, useTeam } from "./team.tsx";
import { useTrial } from "./timeline.tsx";
import { useQuery, useWhere } from "./ui.tsx";

/** How long after an answer it is asked for again, while the server is at work on a board and while it is not. */
const SOON = 1500;
const LATER = 60_000;

export function useFollowed(): FollowedAnswer | undefined {
  const { store: { team_ref } } = useTeam();
  return useSyncExternalStore(onFollowed, () => followedOf(team_ref));
}

/** Asks the server at once what is followed. */
const wakes = new Set<() => void>();
export const looksForFollowed = (): void => {
  for (const wake of wakes) wake();
};

/** Keeps what is followed up to date, and says over the page that a board is on its way. */
export function Follows(): ReactNode {
  const isOn = useTrial("trello") !== undefined;
  const { store } = useTeam();
  const { team_ref } = store;
  const answer = useFollowed();
  const theirs = known(useShown());
  const { page } = useWhere();
  const { board } = useQuery();
  useEffect(() => {
    if (!isOn) return;
    let timer: ReturnType<typeof setTimeout>;
    const over = new AbortController();
    const turn = inTurn();
    const asks = async () => {
      clearTimeout(timer);
      const isNews = turn();
      try {
        const answer = await ask("followed", { team_ref }, AbortSignal.any([over.signal, AbortSignal.timeout(20_000)]));
        if (over.signal.aborted || !isNews()) return;
        for (const said of heardFollowed(team_ref, answer)) store.say(said, false, true);
      } catch (error) {
        if (over.signal.aborted) return;
        if (error instanceof Failed && error.reason === "not_on") return trialEnded(team_ref, "trello");
      }
      clearTimeout(timer);
      timer = setTimeout(() => void asks(), isMoving(followedOf(team_ref)) ? SOON : LATER);
    };
    const wake = () => void asks();
    wakes.add(wake);
    wake();
    return () => {
      wakes.delete(wake);
      over.abort();
      clearTimeout(timer);
    };
  }, [isOn, store, team_ref, theirs]);
  const coming = isOn && !(page === "trello" && board === undefined) ? answer?.boards.filter(({ is }) => is === "arriving") : undefined;
  if (!coming?.length) return null;
  return (
    <div className="state-bar">
      {coming.map((one) => <p key={one.id}><span role="status">{one.name} is on its way from Trello.</span> {howFar(one)}</p>)}
    </div>
  );
}

export function FollowedPage(): ReactNode {
  const answer = useFollowed();
  const { me } = useTeam();
  const { team } = useWhere();
  const isYours = useFromTrello();
  const [leaves, setLeaves] = useState<BoardFollowed>();
  useEffect(looksForFollowed, []);
  if (!answer) return <div className="page"><h1 className="said">Trello</h1><p className="quiet" role="status">Asking what is here from Trello…</p></div>;
  const { boards, workspace, let_go } = answer;
  const owner = me.teams.find(({ team_ref }) => team_ref === team)?.owner;
  const had = let_go > 0 && <p className="quiet small">{let_go === 1 ? "One work item here is" : `${count(let_go)} work items here are`} from a Trello board that this team has let go of.</p>;
  return (
    <div className="page trello">
      <h1 className="said">Trello</h1>
      {boards.length === 0 ? (
        <>
          <Empty icon="link" title="No board from Trello comes here.">{!owner && <p className="quiet">Your team’s owner can bring one.</p>}</Empty>
          <AsksForTrello><span>Is the work on Trello already?</span></AsksForTrello>
        </>
      ) : boards.map((board) => <One key={board.id} board={board} workspace={workspace} letGo={isYours ? () => setLeaves(board) : undefined} />)}
      {had}
      {leaves && <LetGo board={leaves} close={() => setLeaves(undefined)} />}
    </div>
  );
}

function One({ board, workspace, letGo }: { board: BoardFollowed; workspace: string; letGo: (() => void) | undefined }) {
  const shown = useShown();
  const { name, link, by, since, is, cards } = board;
  const who = by === shown.you ? "You" : (called(shown, shown.people.find(({ id }) => id === by)?.name) ?? "Somebody of the team");
  const day = dayOf(since);
  return (
    <section className="followed" aria-label={name}>
      <div className={is === "here" ? "its-state" : "its-state is-moving"}>
        <Icon is={is === "here" ? "check" : "waits"} />
        <div>
          <h2 aria-live="polite">{is === "leaving" ? `${name} is being let go of` : is === "here" ? `${name} is here` : `${name} is on its way`}</h2>
          {is === "here" && <p className="quiet small">{cards === 1 ? "One work item is" : `${count(cards)} work items are`} from it.</p>}
          {is === "arriving" && <p className="quiet small">{howFar(board)} It goes on by itself, also when you close this page.</p>}
        </div>
        {link && <a className="button" href={link} target="_blank" rel="noopener noreferrer">Open it on Trello <Icon is="out" /></a>}
      </div>
      {is !== "leaving" && (
        <>
          <h3>Changes on Trello do not come here yet</h3>
          <p className="quiet">The cards are here as they were on {day}. What is changed, added or deleted on Trello after that stays there.</p>
          <h3>Changes made here stay here</h3>
          <p className="quiet">A work item that is moved or commented on here keeps its place on Trello.</p>
          <p className="quiet small">{who} brought it here on {day}{workspace && `, from the workspace ${workspace}`}.</p>
          {letGo && <p><button type="button" aria-haspopup="dialog" onClick={letGo}>Let go of it…</button></p>}
        </>
      )}
    </section>
  );
}

function LetGo({ board: { id, name, is, cards }, close }: { board: BoardFollowed; close: () => void }) {
  const { store: { team_ref }, again } = useTeam();
  const [isSent, setSent] = useState(false);
  const [failed, setFailed] = useState<string>();
  const lets = async () => {
    setSent(true);
    setFailed(undefined);
    try {
      await ask("let-go", { team_ref, board: id }, AbortSignal.timeout(LOADS));
      looksForFollowed();
      close();
    } catch (error) {
      if (error instanceof Failed && error.reason === "not_on") return close(), trialEnded(team_ref, "trello");
      if (isNotLetIn(error)) return close(), again();
      setSent(false);
      setFailed(sentence(error));
    }
  };
  const stay = cards === 1 ? "The one work item stays here, with its comments and its number" : `All ${count(cards)} work items stay here, with their comments and their numbers`;
  return (
    <Dialog label={`Let go of ${name}?`} close={close}>
      <h2>Let go of {name}?</h2>
      <p>The board here and the board on Trello go their own ways from now on. {is === "arriving" ? "What is here by now stays here, and the rest does not come. Nothing on Trello changes." : `${stay}, and nothing on Trello changes.`}</p>
      <p className="quiet small">Brigade stays on the board on Trello until somebody takes it off there. If you bring {name} here again, it finds the cards that are here already.</p>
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
