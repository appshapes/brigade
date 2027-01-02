// What stands over every page: where the person is and what can be done there; and over the board, what it leaves out.

import { Fragment, useEffect, useMemo, useState, useSyncExternalStore, type MouseEvent, type ReactNode, type RefObject } from "react";
import { useNavigate } from "@tanstack/react-router";
import { onOwn, seenOf } from "../core/own.ts";
import { starsOf } from "../core/stars.ts";
import {
  boardThere, columns, inOrder, asStar, isFiltered, NOBODY, NONE, parsed, personNow, unfiltered, viewOf, written, type Many, type Sort, type View,
} from "../core/view.ts";
import type { Item } from "../shapes.ts";
import { nameOfProject } from "../core/project.ts";
import type { Shown } from "../core/store.ts";
import { atOf, Dialog, type At } from "./dialog.tsx";
import { Icon, type IconName } from "./icons.tsx";
import type { LeftOut } from "./board.tsx";
import { called, listName, numbered } from "./looks.tsx";
import { useLongWay, useOnce } from "./once.ts";
import { useSide, whereStars } from "./sidebar.ts";
import { useShown, useTeam } from "./team.tsx";
import { useQuery, useSetView, useUi, useView, useWhere, useWords, type Page } from "./ui.tsx";

export const PAGES: Record<Page, { name: string; icon: IconName }> = {
  home: { name: "Home", icon: "home" },
  board: { name: "Board", icon: "board" },
  roadmap: { name: "Roadmap", icon: "goal" },
  search: { name: "Search", icon: "search" },
  lists: { name: "Lists", icon: "lists" },
  people: { name: "People", icon: "people" },
  projects: { name: "Projects", icon: "page" },
  timeline: { name: "Timeline", icon: "timeline" },
  trello: { name: "Trello", icon: "link" },
  jira: { name: "Jira", icon: "link" },
};

/** A click that this page answers itself, and not one that asks for a tab of its own. */
export const isPlain = (event: MouseEvent): boolean => event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey;

// What is starred

export function useWhose(): string {
  const { you } = useShown();
  const { team } = useWhere();
  return `${team} ${you}`;
}

/** What the person starred, and what puts one at a place, the first when none is said, or takes it away. */
export function useStars(): { stars: string[]; put(star: string, place?: number): void; take(star: string): void } {
  const { store } = useTeam();
  const kept = starsOf(store.team_ref);
  const stars = useSyncExternalStore(kept.subscribe, () => kept.shown);
  const say = (text: string) => store.say(text, false);
  return { stars, put: (star, place = 0) => kept.put(star, place, say), take: (star) => kept.put(star, undefined, say) };
}

export function useSeen(): ReturnType<typeof seenOf> {
  const whose = useWhose();
  return useSyncExternalStore(onOwn, () => seenOf(whose));
}

/** What an address in the team is called: a work item by its title, the board by what it is filtered by. */
export function calledNow(shown: Shown, to: string): { name: string; icon: IconName; item?: Item; gone?: boolean } {
  const [path = "", query = ""] = to.split("?");
  const [page = "board", id] = path.split("/");
  if (id) {
    const item = shown.byId.get(id);
    return item ? { name: `${numbered(item)} ${item.title}`, icon: "goal", item } : { name: "Gone from the board", icon: "empty", gone: true };
  }
  if (page === "board" && query) return { name: saying(shown, viewOf(parsed(query))), icon: "filter" };
  return PAGES[page as Page] ?? PAGES.board;
}

/** So long, in milliseconds, a filter stands before it counts as one that was opened. */
const STANDS = 1500;

function Starred() {
  const { filter, one } = useStarred();
  const side = useSide();
  const longWay = useLongWay();
  // One that stands is one that somebody came for, and not a word that is being written.
  useEffect(() => {
    if (!filter) return;
    const timer = setTimeout(() => longWay("stars", filter), STANDS);
    return () => clearTimeout(timer);
  }, [filter, longWay]);
  if (!one) return null;
  const { name, on, toggle } = one;
  return (
    <button type="button" className={on ? "quiet-act starred" : "quiet-act"} aria-pressed={on} aria-label={`Star ${name}`} title={on ? "Take the star away" : `Star it: it stands ${whereStars(side)}`} onClick={toggle}>
      <Icon is="star" filled={on} />
    </button>
  );
}

interface Star {
  to: string;
  name: string;
  on: boolean;
  toggle: () => void;
}

/** What is here to be starred, and the filter among that which is no star yet and is worth one: one's own work stands in the side bar. */
function useStarred(): { filter: string | undefined; one: Star | undefined } {
  const shown = useShown();
  const { page, item: id } = useWhere();
  const view = useView();
  const { stars, put, take } = useStars();
  const [, putAway] = useOnce("stars");
  const filter = page === "board" && isFiltered(viewOf(parsed(asStar(view)))) ? `board${asStar(view)}` : undefined;
  const item = id === undefined ? undefined : shown.byId.get(id);
  // The pages stand in the side bar in any case, and one that the server has not named yet has no address that stays.
  if (item ? item.id.startsWith("new-") : !filter) return { filter: undefined, one: undefined };
  const to = item ? `${item.kind ? "roadmap" : "board"}/${item.id}` : `board${asStar(view)}`;
  const on = stars.includes(to);
  const toggle = () => (on ? take(to) : (putAway(), put(to)));
  const isWorthIt = filter !== undefined && !stars.includes(filter) && filter !== `board${asStar({ assignee: [shown.you] })}`;
  return { filter: isWorthIt ? filter : undefined, one: { to, name: item ? item.title : saying(shown, view), on, toggle } };
}

/** The filter that is on the page, to be starred. */
export function useStarOf(): Star | undefined {
  const { filter, one } = useStarred();
  return one && one.to === filter ? one : undefined;
}

// The top bar

/** `bring`: brings the side bar over the page while it is away, by the button `menu`. */
export function TopBar({ menu, bring }: { menu: RefObject<HTMLButtonElement | null>; bring: () => void }) {
  const shown = useShown();
  const ui = useUi();
  const navigate = useNavigate();
  const { team, page, item: id, project } = useWhere();
  const search = useQuery();
  const path = project ? `projects/${project}` : page;
  const here = project ? (nameOfProject(shown, project) ?? "Project") : PAGES[page].name;
  const item = id === undefined ? undefined : shown.byId.get(id);
  const go = (event: MouseEvent, to: string, kept?: object) => {
    if (!isPlain(event)) return;
    event.preventDefault();
    void navigate({ to: `/$team/${to}` as "/$team/board", params: { team }, search: (kept ?? {}) as never });
  };
  return (
    <header className="top">
      <button ref={menu} type="button" className="quiet-act brings" aria-label="Where to go" onClick={bring}><Icon is="menu" /></button>
      <nav aria-label="Where you are" className="crumbs">
        <ol>
          <li className="of-team"><a href={`/app/${team}/home`} onClick={(event) => go(event, "home")}>{shown.team_name}</a></li>
          {project && <li className="of-projects"><a href={`/app/${team}/projects`} onClick={(event) => go(event, "projects")}>{PAGES.projects.name}</a></li>}
          <li><a href={`/app/${team}/${path}${written(search)}`} aria-current={item ? undefined : "page"} onClick={(event) => go(event, path, search)}>{here}</a></li>
          {item && <li className="of-item"><span aria-current="page"><span className="number">{numbered(item)}</span> {item.title}</span></li>}
        </ol>
      </nav>
      <Starred />
      <span className="space" />
      {page === "roadmap" && <button type="button" className="plain on-desk" onClick={() => ui.setOver({ is: "add", roadmap: true })}>Add a roadmap item</button>}
      {page === "projects" && !project && <button type="button" className="plain on-desk" onClick={() => ui.setOver({ is: "add-project" })}>Add a project</button>}
      <button type="button" className="first" onClick={() => ui.setOver({ is: "add" })}><Icon is="add" /><span className="in-full">New work item</span></button>
    </header>
  );
}

// The board's own bar

export const BY: Record<Many, { name: string; icon: IconName }> = {
  assignee: { name: "Assigned to", icon: "mine" },
  tag: { name: "Tag", icon: "tag" },
  list: { name: "List", icon: "lists" },
  roadmap: { name: "Roadmap item", icon: "goal" },
  board: { name: "Board or space", icon: "link" },
};
/** What a filter is called on this board. */
export const nameBy = (shown: Pick<Shown, "items">, by: Many): string => (by === "board" ? boardThere(shown).one : BY[by].name);
const EACH = Object.keys(BY) as Many[];

function namesOf(shown: Shown, view: View, by: Many): string[] {
  return (view[by] ?? []).map((key) => {
    if (key === NOBODY) return "Nobody";
    if (key === NONE) return by === "board" ? "Only here" : "None";
    if (by === "list") return listName(shown, key);
    if (by === "assignee") return called(shown, shown.people.find(({ id }) => id === personNow(shown, key))?.name) ?? "somebody the board does not know";
    const item = by === "roadmap" ? shown.byId.get(key) : undefined;
    return item ? `${numbered(item)} ${item.title}` : key;
  });
}

/** What a view leaves, in a few words. */
export function saying(shown: Shown, view: View): string {
  const parts = EACH.flatMap((by) => (view[by] ? [namesOf(shown, view, by).join(" or ")] : []));
  if (view.urgent) parts.unshift("Urgent");
  if (view.words) parts.unshift(`“${view.words}”`);
  if (view.state) parts.push({ later: "put off", ended: "ended", all: "whatever became of it" }[view.state]);
  return parts.join(", ") || "Board";
}

const STATES: [View["state"] | "open", string][] = [["open", "Open"], ["later", "Later"], ["ended", "Ended"], ["all", "All"]];

/** What fits and is not here, each a step away. In a narrow window "Later" says itself how many are put off. */
function HiddenOnes({ out: { off, hidden } }: { out: LeftOut }) {
  const shown = useShown();
  const view = useView();
  const set = useSetView();
  const names = shown.lists.filter((list) => list.hidden && (view.state || list.key === shown.finished_list)).map(({ name }) => name);
  return (
    <>
      {off > 0 && <button type="button" className="plain hidden-ones in-wide" onClick={() => set({ ...view, state: "later" })}><span className="cut">{off} put off</span></button>}
      {hidden > 0 && (
        <button type="button" className="plain hidden-ones" title={`${hidden} more in ${names.join(", ")}`} onClick={() => set({ ...view, hidden: true })}>
          <span className="cut folds">{hidden} more in {names.join(", ")}</span><span className="in-narrow" aria-hidden="true">+{hidden}</span>
        </button>
      )}
    </>
  );
}

export function BoardBar({ found, out }: { found: number; out: LeftOut }) {
  const ui = useUi();
  const view = useView();
  const set = useSetView();
  const { state, ...rest } = view;
  const changed = view.sort || view.as || view.hidden;
  return (
    <div className="board-bar" role="toolbar" aria-label="Filters and order">
      <span className="either" role="group" aria-label="Open, put off or ended">
        {STATES.map(([key, name]) => (
          <button
            key={key} type="button" aria-pressed={(state ?? "open") === key} title={key === "later" && out.off > 0 ? `${out.off} put off` : undefined}
            onClick={() => set(key === "open" ? rest : { ...rest, state: key as "later" })}
          >
            {name}{key === "later" && out.off > 0 && <span className="in-narrow quiet">{out.off}<span className="said"> put off</span></span>}
          </button>
        ))}
      </span>
      <span className="quiet count folds" role="status">{found} {found === 1 ? "work item" : "work items"}</span>
      <HiddenOnes out={out} />
      <span className="space" />
      <button type="button" className="plain" aria-haspopup="dialog" title="Filter" onClick={(event) => ui.setOver({ is: "filter", at: atOf(event) })}><Icon is="filter" /><span className="folds">Filter</span></button>
      <button type="button" className="plain" aria-haspopup="dialog" title="Display" onClick={(event) => ui.setOver({ is: "display", at: atOf(event) })}>
        <Icon is="display" /><span className="folds">Display</span>{changed && <span className="changed-dot"><span className="said">, changed</span></span>}
      </button>
    </div>
  );
}

/** Each filter that is on, as a pill: its value is changed where it stands, and it is taken away by itself. */
export function Pills({ found }: { found: number }) {
  const shown = useShown();
  const ui = useUi();
  const view = useView();
  const set = useSetView();
  const all = useMemo(() => columns(shown, unfiltered(view)).reduce((sum, { items }) => sum + items.length, 0), [shown, view]);
  if (!isFiltered(view)) return null;
  return (
    <div className="pills" role="group" aria-label="The filters that are on">
      {/* A browser leaves one that is half in sight where it is. */}
      <div className="on-now" onFocus={({ target }) => target.scrollIntoView({ block: "nearest", inline: "nearest" })}>
        {view.words !== undefined && <TitleHas view={view} />}
        {view.urgent && (
          <span className="pill">
            <span className="kind"><Icon is="urgent" />Urgent</span>
            <button
              type="button" aria-label="Take off the filter: Urgent"
              onClick={() => {
                const { urgent: _, ...others } = view;
                set(others);
              }}
            ><Icon is="close" /></button>
          </span>
        )}
        {EACH.filter((by) => view[by]).map((by) => {
          const names = namesOf(shown, view, by);
          return (
            <span key={by} className="pill">
              <span className="kind" title={nameBy(shown, by)}><Icon is={BY[by].icon} /><span className="folds-first">{nameBy(shown, by)}</span></span>
              <button type="button" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "filter", by, at: atOf(event) })}>
                <span className="said">{nameBy(shown, by)}: </span><b>{names.length > 2 ? `${names.length} of them` : names.join(" or ")}</b>
              </button>
              <button
                type="button" aria-label={`Take off the filter: ${nameBy(shown, by)} ${names.join(", ")}`}
                onClick={() => {
                  const { [by]: _, ...others } = view;
                  set(others);
                }}
              ><Icon is="close" /></button>
            </span>
          );
        })}
      </div>
      <button type="button" className="quiet-act" aria-haspopup="dialog" aria-label="Add a filter" onClick={(event) => ui.setOver({ is: "filter", at: atOf(event) })}><Icon is="add" /></button>
      <button type="button" className="plain" onClick={() => set(unfiltered(view))}>Clear</button>
      {all > found && <span className="quiet small folds-first">{all - found} hidden</span>}
    </div>
  );
}

/** The words of the title are changed in their pill, and the board follows each key. */
function TitleHas({ view }: { view: View }) {
  const set = useSetView();
  const [words, type] = useWords(view.words ?? "", (words) => set({ ...view, words }));
  const off = () => {
    const { words: _, ...rest } = view;
    set(rest);
  };
  return (
    <span className="pill">
      <span className="kind" title="Title has"><Icon is="search" /><span className="folds-first">Title has</span></span>
      <span className="grows as-wide" data-text={words || "words"}>
        <input
          type="text" size={1} aria-label="Words in the title, or a number" placeholder="words" value={words} onChange={({ target }) => type(target.value)}
          autoFocus={view.words === ""}
          onBlur={() => words.trim() === "" && off()}
          onKeyDown={(event) => {
            if (event.key !== "Enter" && event.key !== "ArrowDown") return;
            const card = document.querySelector<HTMLElement>('.lists [data-id][tabindex="0"]');
            if (!card) return;
            event.preventDefault();
            card.focus();
          }}
        />
      </span>
      <button type="button" aria-label={`Take off the filter: Title has ${words}`} onClick={off}><Icon is="close" /></button>
    </span>
  );
}

// How the board is shown

const SORTS: [Sort | "place", string][] = [["place", "The board's order"], ["changed", "Last changed first"], ["number", "Highest number first"]];

export function Display({ at, close }: { at?: At | undefined; close: () => void }) {
  const shown = useShown();
  const view = useView();
  const set = useSetView();
  const { as, hidden, ...rest } = view;
  const more = shown.lists.filter((list) => list.hidden);
  return (
    <Dialog label="How the board is shown" close={close} as="picker" at={at}>
      <div className="display">
        <Choice name="Shown as" of={[["columns", "Columns"], ["list", "Rows"]]} is={as ?? "columns"} set={(as) => set({ ...rest, ...(hidden && { hidden }), ...(as === "list" && { as }) })} />
        <Choice name="Order" of={SORTS} is={view.sort ?? "place"} set={(sort) => set(sort === "place" ? inOrder(view) : { ...view, sort: sort as Sort })} />
        {more.length > 0 && (
          <label className="switch-row">
            <span>Hidden lists<span className="quiet small">{more.map(({ name }) => name).join(", ")}</span></span>
            <input type="checkbox" role="switch" checked={!!hidden} onChange={({ target }) => set({ ...rest, ...(as && { as }), ...(target.checked && { hidden: true }) })} />
          </label>
        )}
      </div>
    </Dialog>
  );
}

function Choice({ name, of, is, set }: { name: string; of: [string, string][]; is: string; set: (key: string) => void }) {
  const [group] = useState(() => `of-${name.replaceAll(" ", "-")}`);
  return (
    <fieldset>
      <legend>{name}</legend>
      {of.map(([key, name]) => (
        <Fragment key={key}>
          <label className="one-of"><input type="radio" name={group} checked={is === key} onChange={() => set(key)} />{name}<Icon is="check" /></label>
        </Fragment>
      ))}
    </fieldset>
  );
}

export function Empty({ icon, title, children }: { icon: IconName; title: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <Icon is={icon} />
      <p><b>{title}</b></p>
      {children}
    </div>
  );
}

