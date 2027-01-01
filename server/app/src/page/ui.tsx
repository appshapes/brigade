// What is open over the page, which work item is meant, and how one is opened.

import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent, type RefObject } from "react";
import { useNavigate, useParams, useRouterState } from "@tanstack/react-router";
import { ofRequirement } from "../core/named.ts";
import type { Field } from "../core/texts.ts";
import type { EntrySought } from "../core/timeline.ts";
import { viewOf, written, type Many, type View } from "../core/view.ts";
import type { AnsweredQuestion, BoardFile, BoardFollowed, Wait } from "../shapes.ts";
import type { At } from "./dialog.tsx";
import { useLongWay } from "./once.ts";
import { isByKey } from "./pressed.ts";
import { useTeam } from "./team.tsx";

/** What of a work item is picked: `end` takes it off the lists, and `state` can say as well that it is on them. */
export type ChangeOf = "move" | "assign" | "tag" | "put" | "end" | "state" | "waits" | "onto";

/** What is done to several at once: each is a choice of its own, made once for all of them. */
export type DeedOf = "end" | "move" | "assign" | "put";

/** `at`: beside what was clicked. What a key opens stands in the middle. */
export type Over = { at?: At | undefined } & (
  | { is: "menu"; items: boolean }
  | { is: "keys" }
  /** `usually`: what holds unless something was begun already. */
  | { is: "add"; roadmap?: boolean; list?: string; under?: string; serves?: string; usually?: { kind: boolean; list?: string } }
  /** `instead`: what is picked takes the place of this one. */
  | { is: ChangeOf; id: string; instead?: Wait | undefined }
  /** To all that are chosen on the board. */
  | { is: "several"; what: DeedOf }
  /** What it waits for from somebody. */
  | { is: "waits-for"; id: string; person: string; instead?: Wait | undefined }
  /** Without `by`, all that can be filtered by. */
  | { is: "filter"; by?: Many }
  | { is: "display" }
  | { is: "team" }
  | { is: "add-project" }
  /** Which board at Trello comes here. */
  | { is: "from-trello" }
  /** Which space of Jira does, or that this one that is here comes back. */
  | { is: "from-jira"; back?: Pick<BoardFollowed, "id" | "name" | "paused"> }
  | { is: "rename-project"; id: string }
  | { is: "add-requirement"; project: string; heading?: string | undefined }
  /** What can be done with a requirement, or one thing of it. */
  | { is: "requirement"; id: string; what: "all" | "edit" | "heading" | "plan" | "back" }
  | { is: "mark"; id: string; of?: string | undefined }
  /** The project of a work item, and what of it that serves or breaks. */
  | { is: "project" | "release" | "serves" | "breaks"; id: string }
  /** A question to answer or to withdraw, by its version and what it stands on; and a decision to write down there. */
  | { is: "answer" | "withdraw"; id: string; version: string }
  | { is: "decide" | "ask"; id: string }
  /** Whom the comment is for that somebody writes on this one. */
  | { is: "for"; id: string; person?: string | undefined; pick(person: string): void }
  /** Which of several texts stands that were written at the same time; and every one there was, from the one that a change at `when` wrote. */
  | { is: "beside"; id: string; field: Field }
  | { is: "texts"; id: string; field: Field; when?: string }
  /** One of a work item's files, large. */
  | { is: "file"; id: string; file: string }
  | { is: "account" }
  /** What the board shows somebody as. `not`: the gateway that an owner says they are not, by giving them a name. */
  | { is: "name"; person: string; not?: string }
);

export interface Writing {
  id: string;
  /** `answer`: the question on it that asks whoever reads. */
  what: "edit" | "comment" | "answer";
}

/** An answer by its version, and what it stands on, as the server names it. */
export type AnswerSought = Pick<AnsweredQuestion, "in" | "version">;

export interface Ui {
  over: Over | undefined;
  setOver(over: Over | undefined): void;
  /** What is to be written on a work item, until the part of the page that has it takes it up. */
  writing: Writing | undefined;
  write(writing: Writing | undefined): void;
  /** The requirement that somebody is to be brought to, by the id that names its project too, until that one's page takes it up or is left. */
  sought: string | undefined;
  seek(id: string | undefined): void;
  /** The answer that somebody opened from Home, until the page it is on takes it up. */
  answer: AnswerSought | undefined;
  seekAnswer(answer: AnswerSought | undefined): void;
  /** The entry that somebody pressed on the timeline, until its work item takes it up. */
  entry: EntrySought | undefined;
  seekEntry(entry: EntrySought | undefined): void;
}

/** The files of the work item that is open, for its texts and its history: what is there, and what was removed. */
export interface FilesHere {
  id: string;
  files: BoardFile[];
  gone: BoardFile[];
}
export const FilesContext = createContext<FilesHere | undefined>(undefined);

export const UiContext = createContext<Ui | undefined>(undefined);
export function useUi(): Ui {
  return useContext(UiContext)!;
}

export type Page = "home" | "board" | "roadmap" | "search" | "lists" | "people" | "projects" | "timeline" | "trello" | "jira";

/** What stands for a release in the address, where a work item has its id. */
const RELEASE = "release-";
export const addressOf = (release: string): string => RELEASE + release;

/** Which page is open, with which work item or which release beside it. */
export function useWhere(): { team: string; page: Page; item: string | undefined; release: string | undefined; project: string | undefined } {
  const params = useParams({ strict: false }) as { team: string; item?: string; project?: string };
  const page = useRouterState({ select: ({ location }) => location.pathname.split("/")[2] || "home" });
  const release = params.item?.startsWith(RELEASE) ? params.item.slice(RELEASE.length) : undefined;
  return { team: params.team, page: page as Page, item: release === undefined ? params.item : undefined, release, project: params.project };
}

/** What the address has after its question mark. Its type is said here, because the router's own hangs on the pages. */
export function useQuery(): Record<string, unknown> {
  return useRouterState({ select: ({ location }): Record<string, unknown> => location.search });
}

export interface OpenItem {
  /** The address of a work item beside what is open now, or of a release by its `addressOf`. */
  address(id: string): string;
  /** Opens it, unless the click asks for a tab of its own. */
  click(event: MouseEvent, id: string): void;
  go(id: string | undefined, how?: { replace?: boolean }): void;
}

export function useOpenItem(): OpenItem {
  const { team, page: at, project } = useWhere();
  const search = useQuery();
  const navigate = useNavigate();
  const page = at === "home" || at === "roadmap" || at === "search" || at === "timeline" || (at === "projects" && project) ? at : "board";
  const path = page === "projects" ? `projects/${project}` : page;
  const route = page === "projects" ? "projects/$project" : page;
  const query = useMemo(() => (page === at ? written(search) : ""), [page, at, search]);
  const address = useCallback((id: string) => `/app/${team}/${path}/${id}${query}`, [team, path, query]);
  const go = useCallback(
    (id: string | undefined, how?: { replace?: boolean }) => {
      // The filters stay as they are, whichever page's they are.
      const kept = { search: ((had: object) => (page === at ? had : {})) as never, ...how };
      if (id === undefined) void navigate({ to: `/$team/${route}` as "/$team/board", params: { team, project } as { team: string }, ...kept });
      else void navigate({ to: `/$team/${route}/$item` as "/$team/board/$item", params: { team, project, item: id } as { team: string; item: string }, ...kept });
    },
    [navigate, team, project, route, page, at],
  );
  const longWay = useLongWay();
  const click = useCallback(
    (event: MouseEvent, id: string) => {
      if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      if (page === "board" && !isByKey(event)) longWay("keys");
      go(id);
    },
    [go, page, longWay],
  );
  return useMemo(() => ({ address, click, go }), [address, click, go]);
}

/** It is seen which one was meant, until the focus goes on: a browser draws that by itself only for whoever pressed a key. */
export function show(at: HTMLElement): void {
  at.dataset.ledTo = "";
  at.addEventListener("blur", () => delete at.dataset.ledTo, { once: true });
}

/** For a button that goes once it has done what it is for: the focus that was on it goes to what `to` finds in its row, or the next key would be nobody's. */
export function useFocusAfter(to = "a"): RefObject<HTMLButtonElement | null> {
  const button = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    const it = button.current!;
    return () => {
      // A dialog that it opened gives the focus back to what is gone: one that closes with it, or later when somebody else's answer took it away.
      const over = document.activeElement?.closest("dialog");
      if (document.activeElement !== it && !over) return;
      const line = it.closest("li");
      const back = () => requestAnimationFrame(() => {
        if (document.activeElement === document.body) ((line?.isConnected && line.querySelector<HTMLElement>(to)) || document.getElementById("main"))?.focus({ preventScroll: true });
      });
      back();
      over?.addEventListener("close", back, { once: true });
    };
  }, []);
  return button;
}

/** Reads these whole, side by side, and again whenever one changes. Nothing on the page waits for them. */
export function useReads(ids: string[]): void {
  const { store } = useTeam();
  const all = ids.join(" ");
  useEffect(() => {
    const ends = all.split(" ").filter(Boolean).map((id) => store.opened(id));
    return () => ends.forEach((end) => end());
  }, [store, all]);
}

/** Goes to a project, or to a requirement on its page. */
export function useToProject(): (project: string, requirement?: string) => void {
  const { team, project: here } = useWhere();
  const { seek } = useUi();
  const navigate = useNavigate();
  return (project, requirement) => {
    if (requirement && project === here) return seek(ofRequirement(project, requirement));
    void navigate({ to: "/$team/projects/$project", params: { team, project }, ...(requirement && { hash: requirement }) });
  };
}

/** Goes to the board as it is asked for. A work item or a release that is open beside it stays open. */
export function useSetView(): (view: View) => void {
  const navigate = useNavigate();
  const { team, page, item: work, release } = useWhere();
  const item = release === undefined ? work : addressOf(release);
  return (view) => {
    const search = view as never;
    if (page === "board" && item) void navigate({ to: "/$team/board/$item", params: { team, item }, search });
    else void navigate({ to: "/$team/board", params: { team }, search });
  };
}

export function useView(): View {
  const search = useQuery();
  const { page } = useWhere();
  return useMemo(() => (page === "board" ? viewOf(search) : {}), [search, page]);
}

/**
 * Words that are typed on the page and are in its address too. The address comes a moment later: one that was typed here
 * says nothing new, however much more was typed since, and any other is taken.
 */
export function useWords(inAddress: string, put: (words: string) => void): [words: string, type: (words: string) => void] {
  const [words, setWords] = useState(inAddress);
  const typed = useRef<string[]>([]);
  const last = useRef(inAddress);
  useEffect(() => {
    // The first one is there from the start: somebody may have typed before this runs.
    if (last.current === inAddress) return;
    last.current = inAddress;
    const at = typed.current.indexOf(inAddress);
    if (at < 0) setWords(inAddress);
    typed.current = typed.current.slice(at + 1);
  }, [inAddress]);
  const type = (words: string) => {
    setWords(words);
    typed.current.push(words);
    put(words);
  };
  return [words, type];
}
