// The files on the cards of a board of Trello or in a space of Jira, in trial (work items 786 and 840): whether they come, which an owner of the team says, on the page of the tool
// and on Home, and what a work item says of those that are not here.

import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { useNavigate } from "@tanstack/react-router";
import { ask, LOADS } from "../core/ask.ts";
import { askOf, clockOf, toolOf } from "../core/followed.ts";
import { filesAt, filesDecided, filesSaid, filesWait, isOver, isUnsaid, othersBring, type FilesWait } from "../core/files-come.ts";
import { CAN_GO, goingOf, TAKES_ALONG } from "../core/files-go.ts";
import { tellsOf } from "../core/look.ts";
import type { BoardFollowed, FilesAt, FilesCome, ItemWhole } from "../shapes.ts";
import { isPlain } from "./bar.tsx";
import { looksForFollowed } from "./followed.tsx";
import { useFollowed, useFrom, useNow } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { useAct } from "./in-step.tsx";
import { called } from "./looks.tsx";
import { useShown, useTeam } from "./team.tsx";
import { useTrial } from "./timeline.tsx";
import { useWhere } from "./ui.tsx";

/** As much of the words is all of them, with what a browser rounds. */
const WHOLE = 0.95;
/** The boards of which the server is being told that an owner has seen that their files will come. Not for longer: one can be let go of and brought again. */
const telling = new Set<string>();
/**
 * The day before files come begins when an owner has had that in front of them. A page in the background is in front of nobody, and neither
 * are words further down than the window reaches: `words` is where it stands.
 */
function useSeenByOwner(boards: readonly BoardFollowed[], words: RefObject<Element | null>): void {
  const { store: { team_ref } } = useTeam();
  // Where there is too little room nothing comes before an owner says so, and no day begins.
  const ids = boards.filter(({ files }) => files?.is === "unsaid" && files.files > files.here && !isOver(files)).map(({ id }) => id).join(" ");
  const tool = boards[0]?.tool;
  useEffect(() => {
    if (!ids || !words.current) return;
    let isInView = false;
    const tells = () => {
      if (!isInView || document.visibilityState !== "visible") return;
      for (const id of ids.split(" ")) {
        const of = askOf(team_ref, { id, tool });
        const key = `${team_ref} ${id}`;
        if (telling.has(key)) continue;
        telling.add(key);
        // One that did not get there is told the next time.
        ask("files-come", { ...of, says: "seen" }, undefined, true).then(looksForFollowed, () => undefined).finally(() => telling.delete(key));
      }
    };
    const looks = new IntersectionObserver((all) => {
      isInView = all.at(-1)!.intersectionRatio >= WHOLE;
      tells();
    }, { threshold: WHOLE });
    looks.observe(words.current);
    document.addEventListener("visibilitychange", tells);
    return () => {
      looks.disconnect();
      document.removeEventListener("visibilitychange", tells);
    };
  }, [team_ref, ids, words, tool]);
}

/** Whether the files of a board come, on the page Trello. `isOfMany`: it is one of several, and its own name stands at its switch. */
export function FilesThere({ board, isYours, isOfMany = false }: { board: BoardFollowed; isYours: boolean; isOfMany?: boolean }): ReactNode {
  return board.files ? <FilesSwitch board={board} files={board.files} isYours={isYours} isOfMany={isOfMany} /> : null;
}
const NONE: readonly BoardFollowed[] = [];
function FilesSwitch({ board, files, isYours, isOfMany }: { board: BoardFollowed; files: FilesCome; isYours: boolean; isOfMany: boolean }) {
  const { store: { team_ref } } = useTeam();
  const now = useNow() + clockOf(team_ref);
  const { isSent, failed, run } = useAct(() => undefined);
  const said = useRef<HTMLSpanElement>(null);
  useSeenByOwner(isYours ? [board] : NONE, said);
  const { says, then } = filesSaid(files, board, now, othersBring(useFollowed()?.boards ?? NONE, board.id));
  const going = goingOf(board);
  // Those that are added here go there also while too many wait to come: the switch is on for them, and what waits has a press of its own.
  const isOn = files.is === "yes" || (isUnsaid(files) && (!isOver(files) || going === "goes"));
  const canFit = isYours && isOver(files) && going === "goes";
  const name = isOfMany ? board.name : going === "goes" || going === "off" ? "Files go both ways" : "Files come too";
  // Where the switch has the board's name, the sentence says which way they go.
  const way = !isOfMany || files.is === "no" ? "" : going === "goes" ? "Files go both ways. " : "Files come here too. ";
  const sets = (says: "yes" | "no" | "both" | "go") => void run(() => ask("files-come", { ...askOf(team_ref, board), says }, AbortSignal.timeout(LOADS)));
  const words = <><span className="quiet small">{way}{says}</span>{then && <span className="small warn"> {then}</span>}</>;
  // Before they begin by themselves, or while the day of it has not begun.
  const canHurry = isYours && isUnsaid(files) && !isOver(files) && files.files > files.here && !(files.begins && Date.parse(files.begins) <= now);
  return (
    <section aria-label={isOfMany ? `Files of ${name}` : name} className="files-come">
      {isYours ? (
        <label>
          <span><b>{name}</b><span ref={said} className="its-files">{words}</span></span>
          <input type="checkbox" role="switch" checked={isOn} aria-disabled={isSent} onChange={() => sets(isOn ? "no" : going === "off" || going === "goes" ? "both" : "yes")} />
        </label>
      ) : <>{isOfMany ? <h4>{name}</h4> : <h3>{files.is === "no" ? "Files stay where they are" : name}</h3>}<p>{words}</p></>}
      {board.tool === "jira" && files.is !== "no" && <p className="quiet small and-goes">If a file is deleted in Jira, or only some may read its comment later, it goes from here too and cannot be put back. Until then your team can open it, and its name stays on your team’s machines. On finished work that has left your lists, such a file stays here.</p>}
      {isYours && going === "asks" && (
        <>
          <p className="quiet small can-go">{CAN_GO} Everybody who can read {board.name} on Trello can open them then.</p>
          <p><button type="button" aria-disabled={isSent} onClick={() => sets("go")}>Let files go there too</button></p>
        </>
      )}
      {isYours && going === "off" && <p className="quiet small can-go">When files go both ways again, {TAKES_ALONG[0]!.toLowerCase() + TAKES_ALONG.slice(1, -1)}, and everybody who can read {board.name} on Trello can open them.</p>}
      {canFit && <p><button type="button" aria-disabled={isSent} onClick={() => sets("yes")}>Bring what fits</button></p>}
      {canHurry && <p><button type="button" aria-disabled={isSent} onClick={() => sets("yes")}>{files.files === 1 ? "Bring it now" : "Bring them now"}</button></p>}
      {failed && <p role="alert">{failed}</p>}
    </section>
  );
}

/** What Home tells an owner before files come: a line stays until they leave the page, also when another owner was faster. */
export function useFilesWait(): { lines: readonly HomeLine[]; waits: number } {
  const answer = useFollowed();
  const isYours = useFrom(toolOf(answer));
  const { store: { team_ref } } = useTeam();
  const boards = (isYours ? answer?.boards : undefined) ?? NONE;
  const now = Date.now() + clockOf(team_ref);
  const wait = filesWait(boards, now);
  const had = useRef<readonly FilesWait[]>([]);
  // What was said of the same boards before is that line still.
  const gone = had.current.filter((one) => !wait.some(({ boards }) => boards.some((id) => one.boards.includes(id))));
  const decided = gone.flatMap((one) => {
    const is = filesDecided(boards, one.boards);
    return is ? [{ boards: one.boards, ...is }] : [];
  });
  useEffect(() => {
    had.current = [...wait, ...gone];
  });
  return { lines: isYours ? [...wait, ...decided] : [], waits: wait.length };
}
export type HomeLine = FilesWait | { boards: string[]; title: string; by?: string };

export function FilesOnHome({ line }: { line: HomeLine }): ReactNode {
  const shown = useShown();
  const { store: { team_ref } } = useTeam();
  const { team } = useWhere();
  const navigate = useNavigate();
  const { isSent, failed, run } = useAct(() => undefined);
  const line_ = useRef<HTMLAnchorElement>(null);
  const isOpen = "isOver" in line;
  const boards = useFollowed()?.boards ?? NONE;
  // A team follows one tool.
  const tool = boards[0]?.tool;
  const t = tellsOf({ tool });
  const page = tool === "jira" ? "jira" : "trello";
  // Of a board that no line speaks of, as while it is paused, nobody has seen anything here.
  useSeenByOwner(isOpen ? boards.filter(({ id }) => line.boards.includes(id)) : NONE, line_);
  const [pressed, setPressed] = useState(false);
  // The buttons go with the answer, and whoever pressed one goes on at the line.
  useEffect(() => {
    if (!isOpen && pressed) line_.current?.focus({ preventScroll: true });
  }, [isOpen, pressed]);
  const sets = (says: "yes" | "no") => {
    setPressed(true);
    void run(() => Promise.all(line.boards.map((board) => ask("files-come", { ...askOf(team_ref, { id: board, tool }), says }, AbortSignal.timeout(LOADS)))));
  };
  const by = "by" in line && line.by;
  const who = by === shown.you ? "You" : called(shown, shown.people.find(({ id }) => id === by)?.name) ?? "An owner of the team";
  return (
    <li className="asked files-wait">
      <a ref={line_} href={`/app/${team}/${page}`} onClick={(event) => isPlain(event) && (event.preventDefault(), void navigate({ to: `/$team/${page}`, params: { team: team! } }))}>
        <Icon is="clip" /><span className="change"><span className="title">{line.title}</span><span className="quiet small">{isOpen ? line.says : `${who} said so.`}</span></span>
      </a>
      {isOpen && (
        <p className="acts">
          <button type="button" aria-disabled={isSent} onClick={() => sets("yes")}>{line.isOver ? "Bring what fits" : "Bring them now"}</button>
          <button type="button" className="plain" aria-disabled={isSent} onClick={() => sets("no")}>Leave them {t.at}</button>
        </p>
      )}
      {failed && <p role="alert">{failed}</p>}
    </li>
  );
}

/** What a work item says of the files of its card that are not here, for the end of its files. None where there is nothing to say. */
export function useFilesLeft(whole: ItemWhole | null | undefined): ReactNode {
  const followed = useFollowed();
  const isOn = useTrial(toolOf(followed)) !== undefined;
  const t = tellsOf(followed?.boards[0] ?? {});
  if (!isOn || !whole?.elsewhere || whole.kind) return undefined;
  const { number, elsewhere: { link }, files = [] } = whole;
  // Two boards can each have a card of this number only where one of them has new numbers here, and then the number is one item's.
  const lines = (followed?.boards ?? NONE).flatMap(({ files: its }) => (its?.items ?? []).filter((one) => one.number === number).flatMap((at: FilesAt) => filesAt(at, files.length, its!.most, t)));
  if (lines.length === 0) return undefined;
  return (
    <ul className="others left" aria-label="Files that are not here">
      {lines.map(({ key, name, says, waits }) => {
        const words = <span className="words">{name && <span className="name">{name}</span>}<span className={waits ? "small warn" : "quiet small"}>{says}</span></span>;
        return <li key={key}>{link && key !== "coming" ? <a href={link} target="_blank" rel="noopener noreferrer" title={t.tool === "Jira" ? "Open it in Jira" : "Open the card on Trello"}><Icon is="out" />{words}</a> : <span className="as">{words}</span>}</li>;
      })}
    </ul>
  );
}
