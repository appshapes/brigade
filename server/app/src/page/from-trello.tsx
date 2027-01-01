// The way in from Trello, in trial (work item 754): the owner adds Brigade to a board or to the workspace there, and it shows up here by itself.

import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { useNavigate } from "@tanstack/react-router";
import { ask, Failed, isNotLetIn, sentence } from "../core/ask.ts";
import { ago, noBoardYet, seesBoards, thereIs, troubleSaid } from "../core/from-trello.ts";
import { followedOf, onFollowed, toolOf } from "../core/followed.ts";
import { trialEnded } from "../core/trials.ts";
import type { BoardAtTrello, FollowedAnswer, FromTrelloAnswer } from "../shapes.ts";
import { Copy } from "./beside.tsx";
import { Dialog } from "./dialog.tsx";
import { Icon } from "./icons.tsx";
import { useOwns } from "./owners.tsx";
import { useTeam } from "./team.tsx";
import { useTrial } from "./timeline.tsx";
import { useUi, useWhere } from "./ui.tsx";

/** How long after an answer it is asked for again. The server asks Trello every ten seconds, whoever asks it. */
const AGAIN = 3000;
/** Nobody looks at a page that is behind others for this long: it goes on when somebody comes back to it. */
const UNSEEN = 10 * 60_000;

/** Whether whoever looks can bring something from there: it is for an owner of the team, where it is on. */
export function useFrom(tool: "trello" | "jira"): boolean {
  const isYours = useOwns();
  const isOn = useTrial(tool) !== undefined;
  return isOn && isYours;
}
export const useFromTrello = () => useFrom("trello");

/** What the server said last of the boards whose work is here. */
export function useFollowed(): FollowedAnswer | undefined {
  const { store: { team_ref } } = useTeam();
  return useSyncExternalStore(onFollowed, () => followedOf(team_ref));
}

/** Whether something of that tool can come: a team follows one tool, and one space of Jira. None where it is not for whoever looks. */
export function useCanCome(tool: "trello" | "jira"): boolean | undefined {
  const answer = useFollowed();
  const isFree = !answer?.boards.length || (tool === "trello" && toolOf(answer) === "trello");
  return useFrom(tool) ? isFree : undefined;
}

/** The question, on Home while the board is empty and on the page of the lists, for whom it is for. `of` says where the work is now, and `isWhole` is where it is said why only one of the tools is asked about. */
export function AsksToBring({ of, isWhole }: { of: (where: string) => ReactNode; isWhole?: true }) {
  const ui = useUi();
  const isJiras = toolOf(useFollowed()) === "jira";
  const [trello, jira] = [useCanCome("trello"), useCanCome("jira")];
  const cannot = isWhole && (isJiras ? trello : jira) === false && (
    <p className="quiet small">{isJiras ? "Trello" : "Jira"} cannot come here as well. A team can follow only one tool, and yours follows {isJiras ? "Jira" : "Trello"}.</p>
  );
  if (!trello && !jira) return cannot && <section className="asks-trello">{cannot}</section>;
  return (
    <section className="asks-trello">
      <div>
        {of(!jira ? "on Trello" : trello ? "in Trello or Jira" : "in Jira")}
        <span>
          {trello && <button type="button" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "from-trello" })}>Bring it from Trello</button>}
          {jira && <button type="button" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "from-jira" })}>Bring it from Jira</button>}
        </span>
      </div>
      <p className="quiet small">You see how it will look before anything changes.</p>
      {cannot}
    </section>
  );
}

interface Seen {
  answer?: FromTrelloAnswer;
  /** When the answer came. */
  at: number;
  failed?: string;
  /** Whether the name for a list is another than the one before it, which ended after its hour or with a restart of the server. */
  isNew?: boolean;
}

/**
 * Asks again and again while a dialog is open, as long as somebody looks at it, and at once when `of` is another than before. The dialog closes when the
 * feature was turned off or whoever looks is let in no more.
 */
export function useAsked<T>(tool: "trello" | "jira", close: () => void, of: unknown, asks: (signal: AbortSignal) => Promise<T>, took: (answer: T) => void, failed: (says: string) => void): void {
  const { store: { team_ref }, refused } = useTeam();
  const now = useRef({ asks, took, failed });
  now.current = { asks, took, failed };
  useEffect(() => {
    const over = new AbortController();
    let hidden = document.hidden ? Date.now() : undefined;
    let timer: ReturnType<typeof setTimeout>;
    let isWaiting = false;
    const again = async () => {
      isWaiting = false;
      try {
        const answer = await now.current.asks(AbortSignal.any([over.signal, AbortSignal.timeout(20_000)]));
        if (over.signal.aborted) return;
        now.current.took(answer);
      } catch (error) {
        if (over.signal.aborted) return;
        if (error instanceof Failed && error.reason === "not_on") return close(), trialEnded(team_ref, tool);
        if (isNotLetIn(error)) return close(), refused(error);
        now.current.failed(sentence(error));
      }
      isWaiting = true;
      timer = setTimeout(() => hidden !== undefined && Date.now() - hidden > UNSEEN ? undefined : void again(), AGAIN);
    };
    const turned = () => {
      hidden = document.hidden ? Date.now() : undefined;
      // Whoever comes back from there wants to see it now.
      if (hidden === undefined && isWaiting) clearTimeout(timer), void again();
    };
    document.addEventListener("visibilitychange", turned);
    void again();
    return () => {
      over.abort();
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", turned);
    };
  }, [team_ref, of, refused]);
}

/** What Trello has for this team, asked for again and again while the dialog is open. `isToShow`: a name for a list is wanted from the first. */
export function useSeen(close: () => void, isToShow = false): Seen & { another: () => void } {
  const { store: { team_ref } } = useTeam();
  const [seen, setSeen] = useState<Seen>({ at: 0 });
  const [more, setMore] = useState(0);
  // Another name is asked for until an answer came.
  const wants = useRef(isToShow);
  // The name that stood here last, also while none does because its board is there.
  const had = useRef<string>(undefined);
  useAsked("trello", close, more,
    (signal) => ask("from-trello", { team_ref, ...(wants.current && { another: true }), ...(had.current && { had: had.current }) }, signal),
    (answer) => {
      const isOther = had.current !== undefined && had.current !== answer.word;
      if (answer.word) had.current = answer.word;
      wants.current = false;
      setSeen(({ isNew }) => ({ answer, at: Date.now(), isNew: !!answer.word && (isOther || !!isNew) }));
    },
    (failed) => setSeen((was) => ({ ...was, failed })));
  return { ...seen, another: () => ((had.current = undefined), (wants.current = true), setMore((was) => was + 1)) };
}

/** The time, each second. */
export function useNow(): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

/** An address goes on in the next line after its "@" alone, and a code not at all, as long as there is room for it. */
export const Given = ({ text }: { text: string }) => <span className="to-copy"><code>{text.split(/(?<=@)/).map((part) => <span key={part}>{part}</span>)}</code><Copy text={text} /></span>;

/**
 * The name that a list there is to have. Whoever used one that ended meanwhile is told how to go on, and so is whoever used it on another
 * board than `missedOn`.
 */
export function ListName({ word, isNew = false, missedOn }: { word: string; isNew: boolean | undefined; missedOn?: string | undefined }) {
  const [is, aloud, how] = missedOn !== undefined
    ? [`We do not see your list on ${missedOn}, so this is a new name.`, `We do not see your list on ${missedOn}, so this is a new name: ${word}.`, `Make the list on ${missedOn} itself, not on another board.`]
    : isNew ? ["The name has changed.", `The name has changed. It is ${word} now.`, "If you made a list with the name from before, rename it to this one."] : [];
  return (
    <>
      <Given text={word} />
      {is && <p className="its-change" aria-hidden><b>{is}</b> {how}</p>}
      <p className="said" role="status">{is ? `${aloud} ${how}` : ""}</p>
    </>
  );
}

export function FromTrello({ close }: { close: () => void }) {
  const { answer, at, failed, isNew, another } = useSeen(close);
  const now = useNow();
  const [opened] = useState(now);
  const [isOpen, setOpen] = useState<string>();
  const { team } = useWhere();
  const navigate = useNavigate();
  const followed = useFollowed();
  // One that is here is on the page Trello, with how it stands.
  const { whole, alone } = thereIs(answer ?? { boards: [] }, new Set(followed?.boards.map(({ id }) => id)));
  const isNone = whole.length + alone.length === 0;
  const take = (search: { board: string } | { workspace: string }) => {
    close();
    void navigate({ to: "/$team/trello", params: { team: team! }, search });
  };
  const added = ({ by, at }: { by?: string; at?: string }, to: string) =>
    by ? `${by} added Brigade on Trello${at ? `, ${ago(now - Date.parse(at))}` : ""}.` : `Brigade was added to ${to} on Trello. We cannot tell by whom.`;
  // The one thing that can come is what whoever opened this waited for.
  const isFirst = whole.length + alone.length === 1 && !answer?.word;
  const row = (board: BoardAtTrello, isOnly = false) => (
    <li key={board.id}>
      <span>
        <b>{board.name}</b>{board.workspace && `, workspace ${board.workspace}`}<br />
        <span className="quiet small">{added(board, "it")} No card on it has been read yet.</span>
      </span>
      <button type="button" className={isOnly ? "first" : undefined} aria-label={`See how it looks here: ${board.name}`} onClick={() => take({ board: board.id })}>See how it looks here</button>
    </li>
  );
  // With no board, and with a name that no list has yet, it is still looked for.
  const isLooking = answer && (isNone || answer.word !== undefined);
  const seconds = answer?.seen_seconds === undefined ? undefined : answer.seen_seconds + Math.max(0, Math.round((now - at) / 1000));
  const trouble = failed ? [failed, "This page goes on looking."] : answer?.trouble && troubleSaid(answer.trouble, seconds);
  const adds = answer && <><p><b>Add Brigade on Trello,</b> as you would a colleague. Its address:</p><Given text={answer.mail_address} />
    {isLooking && (
      <div className="to-what">
        <p><b>To one board,</b> and that board comes here. On a paid Trello plan Brigade is a free guest there.</p>
        <p><b>To the workspace,</b> and the boards come that everybody in it can see. An ordinary member is enough. On a paid plan Brigade takes a seat.</p>
      </div>
    )}</>;
  return (
    <Dialog label="Bring Trello here" close={close}>
      <h2>Bring Trello here</h2>
      {answer?.word ? (
        <ol className="to-do">
          <li>{adds}</li>
          <li><p><b>Make a list there with this name,</b> so that we know it is yours. For one board, an admin of that board makes it. For the workspace, an admin of the workspace does, on any board of it. You can archive it once your work shows up here.</p><ListName word={answer.word} isNew={isNew} /></li>
        </ol>
      ) : <div className="to-do">{adds ?? <p className="quiet">{failed ? "" : "Asking Trello…"}</p>}</div>}
      {trouble && <p className="looks-for" role="status"><Icon is="waits" /><span><b>{trouble[0]}</b> {trouble[1]}</span></p>}
      {!trouble && isLooking && (
        <p className="looks-for"><Icon is="waits" /><span>{noBoardYet(answer, seconds, now - opened).map((one, nth) => nth === 0 ? <b key={one}>{one} </b> : one)}</span></p>
      )}
      {!isNone && (
        <ul className="its-boards">
          {whole.map((one) => (
            <li key={one.id} className={isOpen === one.id ? "is-open" : undefined}>
              <span>
                <b>{one.name}</b>, the whole workspace<br />
                <span className="quiet small">{added(one, "it")} {seesBoards(one.boards)} Nothing comes here before you bring it.</span><br />
                <button type="button" className="plain as-link" aria-expanded={isOpen === one.id} onClick={() => setOpen((was) => (was === one.id ? undefined : one.id))}>Bring only one of them</button>
              </span>
              <button type="button" className={isFirst ? "first" : undefined} aria-label={`See how it looks here: ${one.name}`} onClick={() => take({ workspace: one.id })}>See how it looks here</button>
              {isOpen === one.id && (
                <ul className="one-of-them" aria-label={`The boards of ${one.name}`}>
                  {one.boards.map(({ id, name }) => <li key={id}><span>{name}</span><button type="button" aria-label={`See how it looks here: ${name}`} onClick={() => take({ board: id })}>See how it looks here</button></li>)}
                </ul>
              )}
            </li>
          ))}
          {alone.map((board) => row(board, isFirst))}
        </ul>
      )}
      {/* The seconds are not said to whoever hears the page, only what has come. */}
      <p className="said" role="status">{isNone ? "" : `${[...whole, ...alone].map(({ name }) => name).join(", ")} ${whole.length + alone.length === 1 ? "is" : "are"} there.`}</p>
      <footer className="its-end">
        {answer && !answer.is_alone && !answer.word && <button type="button" className="plain" onClick={another}>It is another board</button>}
        <span className="space" />
        <button type="button" onClick={close}>Close</button>
      </footer>
    </Dialog>
  );
}
