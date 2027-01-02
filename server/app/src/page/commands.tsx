// Everything that can be done, once: the keys, the command menu and the list of keys all read it from here.

import { useNavigate } from "@tanstack/react-router";
import { useLayoutEffect, useRef } from "react";
import type { Item, Spot } from "../shapes.ts";
import type { Store } from "../core/store.ts";
import { canAsk } from "../core/decisions.ts";
import { besideOf, boardThere, canBeUrgent, columns, filtersOf, goesOutIn, hasEnded, inOrder, isByItsList, isFiltered, isOff, reordered, roadmapOf, unfiltered, type View } from "../core/view.ts";
import { acted, aimed, useAim } from "./aim.ts";
import { calledNow, useStars } from "./bar.tsx";
import { asksYou } from "./decision.tsx";
import { numbered, standing, takenUpBy } from "./looks.tsx";
import { notesOn, usePutAway } from "./notes.tsx";
import { placeOf } from "../core/acts.ts";
import { ofProject } from "../core/named.ts";
import { requirementOf } from "../core/project.ts";
import { isMac } from "./dialog.tsx";
import { actsOn } from "./requirement.tsx";
import { markFor } from "../core/several.ts";
import { spotAt, whyNot } from "./placing.ts";
import { canChoose, chosenOn, DEEDS } from "./several.tsx";
import { notesAwayOf } from "../core/stars.ts";
import { isOwner } from "../core/owners.ts";
import { canCome, followedOf } from "../core/followed.ts";
import { trialOf } from "../core/trials.ts";
import { sideNow, turnSide } from "./sidebar.ts";
import { useTeam } from "./team.tsx";
import { useTheme } from "./theme.ts";
import { useOpenItem, useQuery, useSetView, useUi, useView, useWhere, type ChangeOf, type DeedOf, type Page, type Writing } from "./ui.tsx";

export interface Command {
  name: string;
  /** Keys as they are shown: `g b` is one after the other, `mod` is Command or Control. */
  keys?: string;
  group: "The chosen" | "This work item" | "This requirement" | "The board" | "Go to" | "The page";
  /** Which work item, for one of the first group: it need not be the one that is open. */
  about?: string;
  /** Only a press does it, and not a key that is held: what it did last it would take back, or it would go on to what stands behind. */
  once?: true;
  /** It is said why nothing is done, and no list of what can be done has it. */
  isNot?: boolean;
  run(): void;
}

/** The commands that make sense now. Asked anew each time, so that a key acts on what is there when it is pressed. */
export function useCommands(): () => Command[] {
  const { store, act, actOnAll, me } = useTeam();
  const ui = useUi();
  const open = useOpenItem();
  const { team, page, item: beside, release, project } = useWhere();
  // The roadmap may show one project alone.
  const { project: alone } = useQuery();
  const view = useView();
  const navigate = useNavigate();
  const { theme, next } = useTheme();
  const seen = useSetView();

  const { stars, put } = useStars();
  const putAway = usePutAway();

  return () => {
    const shown = store.shown!;
    // A requirement with the focus has the keys, unless it is on a work item in it.
    const focused = document.activeElement?.closest<HTMLElement>("[data-id], [data-requirement]")?.dataset;
    const id = focused?.requirement ? undefined : aimed(beside);
    const item = id === undefined ? undefined : shown.byId.get(store.now(id));
    const hasProjects = !!shown.projects?.length;
    const onlyOf = page === "roadmap" ? shown.projects?.find(({ id }) => id === alone)?.id : undefined;
    const to = (page: Page) => () => void navigate({ to: `/$team/${page}` as "/$team/board", params: { team } });
    const copyAddress = ({ id, kind }: Item) => void navigator.clipboard.writeText(`${location.origin}/app/${team}/${kind ? "roadmap" : "board"}/${id}`);
    const all: Command[] = [];
    if (focused?.requirement) {
      const { requirement } = focused;
      for (const one of actsOn({ store, act }, ui, requirement, project !== undefined)) all.push({ ...one, group: "This requirement" });
    }
    // What the keys do to one they do to all that are chosen, but in the work item that is open, which is before the person's eyes.
    const some = page === "board" ? chosenOn(store, view) : [];
    const forAll = (name: string, keys: string, run: () => void, once?: true) => all.push({ name, keys, group: "The chosen", about: `The ${some.length} chosen`, run, ...(once && { once }) });
    const letGo = () => forAll("Let go of them", "Escape", () => store.choice.letGo(), true);
    if (some.length > 0 && !document.activeElement?.closest(".beside")) {
      const on = forAll;
      for (const { what, keys } of DEEDS) on(NAMES[what], keys, () => ui.setOver({ is: "several", what }));
      const mark = markFor(some);
      if (mark !== undefined) on(mark ? "Mark as urgent" : "No longer urgent", "u", () => actOnAll({ do: "urgent", is: mark }, some.map(({ id }) => id)), true);
      on(NAMES.end, "l", () => ui.setOver({ is: "several", what: "end" }));
      letGo();
      for (const keys of FOR_ONE) all.push({ name: "", keys, group: "The chosen", isNot: true, run: () => store.say("That is for one work item at a time.", false) });
      if (item) {
        const about = `${numbered(item)} ${item.title}`;
        if (beside !== item.id) all.push({ name: "Open", keys: "Enter", group: "This work item", about, run: () => open.go(item.id) });
        all.push({ name: "Copy its address", keys: "y", group: "This work item", about, run: () => copyAddress(item) });
      }
    } else if (item) {
      const on = (name: string, keys: string, run: () => void, once?: true) => all.push({
        name, keys, group: "This work item", about: `${numbered(item)} ${item.title}`, ...(once && { once }),
        run: () => {
          acted(id!);
          run();
        },
      });
      const over = (is: ChangeOf) => () => ui.setOver({ is, id: item.id });
      if (beside !== item.id) on("Open", "Enter", () => open.go(item.id));
      // A roadmap item is in no list: where it stands follows from its work.
      if (!item.kind) on("Move to a list", "s", over("move"));
      const at = item.kind ? -1 : shown.lists.findIndex(({ key }) => key === item.list);
      const step = (by: 1 | -1) => {
        for (let next = at + by; next >= 0 && next < shown.lists.length; next += by) {
          const list = shown.lists[next]!;
          if (!list.hidden) return list;
        }
        return undefined;
      };
      const [back, on_] = at < 0 ? [] : [step(-1), step(1)];
      if (on_) on(`Move on to ${on_.name}`, "]", () => act({ do: "move", id: item.id, list: on_.key }));
      if (back) on(`Move back to ${back.name}`, "[", () => act({ do: "move", id: item.id, list: back.key }));
      if (page === "board") {
        const items = columns(shown, view).find(({ list }) => list.key === item.list)?.items ?? [];
        const here = items.indexOf(item);
        const others = items.filter((one) => one !== item);
        const why = whyNot(shown, view, item.list);
        const put = (name: string, keys: string, can: boolean, place: Spot | undefined) => {
          if (here < 0 || !(can || why)) return;
          on(name, keys, () => (why ? store.say(why.text, why.order) : act({ do: "move", id: item.id, list: item.list, ...(place && { place }) }, { view })));
        };
        put("Move up in its list", "Alt+ArrowUp", here > 0, spotAt(others, here - 1));
        put("Move down in its list", "Alt+ArrowDown", here < others.length, spotAt(others, here + 1));
        // The ends are the whole list's, whatever of it the filters leave.
        const whole = shown.items.filter((one) => one.list === item.list && !one.kind && isOff(one) === isOff(item));
        put("Move to the top of its list", "Alt+Shift+ArrowUp", whole.some((one) => one.place < item.place), "top");
        put("Move to the bottom of its list", "Alt+Shift+ArrowDown", whole.some((one) => one.place > item.place), "bottom");
      }
      on("Assign to somebody", "a", over("assign"));
      if (item.assignee_id === shown.you) on("Take my name off", "i", () => act({ do: "assign", id: item.id, to: null }));
      else on("Assign to me", "i", () => act({ do: "assign", id: item.id, to: { person_id: shown.you } }));
      if (canBeUrgent(item)) on(item.urgent ? "No longer urgent" : "Mark as urgent", "u", () => act({ do: "urgent", id: item.id, is: !item.urgent }), true);
      on("Change the tags", "t", over("tag"));
      if (!item.kind) on("Put under a roadmap item", "p", over("put"));
      if (hasProjects) {
        const of = (is: "project" | "release" | "serves" | "breaks") => () => ui.setOver({ is, id: item.id });
        on("Say which project it is of", "o", of("project"));
        if (goesOutIn(shown, item)) on("Say which release it goes out in", "Shift+O", of("release"));
        if (item.in_project) on("Say which requirements it serves", "Shift+P", of("serves"));
        if (item.in_project) on("Say which requirements it breaks", "Shift+B", of("breaks"));
      }
      const write = (what: Writing["what"]) => () => {
        ui.write({ id: item.id, what });
        if (beside !== item.id) open.go(item.id);
      };
      on("Edit the title and the description", "e", write("edit"));
      on("Comment", "m", write("comment"));
      // Of several the one with the focus, as `aimed` has it, else the one that is pointed at, else the last.
      const notes = notesOn([item], shown.you, notesAwayOf(store.team_ref).shown, {});
      const line = document.activeElement?.closest<HTMLElement>("[data-note]");
      const lines = [line?.matches(":focus-visible, :has(:focus-visible), .beside *") ? line : null, document.querySelector<HTMLElement>("[data-note]:hover"), line];
      const note = lines.flatMap((one) => notes.find(({ key }) => key === one?.dataset.note) ?? [])[0] ?? notes.at(-1);
      if (note) on("Put away the comment for you", "h", () => putAway(note.key));
      const state = (is: "open" | "later") => () => act({ do: "state", id: item.id, is });
      if (hasEnded(item) || (isByItsList(item) && item.stands === "done")) on("Reopen", "x", state("open"));
      else on("Close, as done, dropped or for later", "x", over("end"));
      if (item.state === "ended") on("Say how it ended", "Shift+E", over("end"));
      if (item.state === "later" || (isByItsList(item) && item.stands === "later")) on("Take up again", "l", state("open"));
      // Its list or its roadmap item puts it off, and is what takes it up.
      else if (item.stands === "later") on("Take up again", "l", () => store.say(`${standing(shown, item)}. ${takenUpBy(shown, item)}`, false));
      else if (!hasEnded(item)) on("Put off", "l", state("later"));
      if (!hasEnded(item) && item.stands !== "done") on("Say what it waits on", "w", over("waits"));
      if (item.kind && !hasEnded(item) && item.stands !== "later") {
        const beside = besideOf(shown, item.id, onlyOf);
        const place = beside.indexOf(item.id);
        const to = (place: number) => () => {
          act({ do: "order", roadmap: reordered(shown.roadmap, item.id, beside.filter((id) => id !== item.id), place) }, { moved: item.id, project: onlyOf });
          requestAnimationFrame(() => document.querySelector(`.roadmap [data-row="${CSS.escape(item.id)}"]`)?.scrollIntoView({ block: "nearest" }));
        };
        if (place > 0) on("Move up on the roadmap", "Alt+ArrowUp", to(place - 1));
        if (place >= 0 && place < beside.length - 1) on("Move down on the roadmap", "Alt+ArrowDown", to(place + 1));
        on("Add a work item under it", "Shift+C", () => ui.setOver({ is: "add", under: item.id }));
      }
      const asked = (shown.asked ?? []).filter((one) => one.in === placeOf(item.id));
      const question = asked.find((one) => asksYou(shown, one)) ?? asked[0];
      // The one that asks them is open on the work item, and any other opens over the page.
      if (question) on("Answer the question", "q", () => (asksYou(shown, question) ? write("answer")() : ui.setOver({ is: "answer", id: item.id, version: question.version })));
      if (canAsk(shown, item.id)) on("Ask for a decision", "Shift+Q", () => ui.setOver({ is: "ask", id: item.id }));
      on("Write down a decision", "d", () => ui.setOver({ is: "decide", id: item.id }));
      on("Copy its address", "y", () => copyAddress(item));
      if (some.length > 0) letGo();
    }
    if (page === "board" && canChoose()) all.push(...choosing(store, view));
    const on = (name: string, keys: string | undefined, run: () => void) =>
      all.push({ name, group: "The board", run, ...(keys ? { keys } : {}) });
    on("Add a work item", "c", () => {
      const list = item && !item.kind && shown.lists.some(({ key }) => key === item.list) ? item.list : undefined;
      ui.setOver({ is: "add", usually: { kind: page === "roadmap", ...(list ? { list } : {}) } });
    });
    on("Add a roadmap item", undefined, () => ui.setOver({ is: "add", roadmap: true }));
    if (project && shown.pages.has(project)) {
      const near = document.activeElement?.closest<HTMLElement>("[data-requirement]")?.dataset.requirement;
      const heading = near && requirementOf(shown.pages, near)?.one.heading;
      on("Add a requirement", "Shift+R", () => ui.setOver({ is: "add-requirement", project, heading }));
      const { dropped } = shown.pages.get(project)!;
      on("Rename the project", undefined, () => ui.setOver({ is: "rename-project", id: ofProject(project) }));
      on(dropped ? "Take the project up again" : "Drop the project", undefined, () => void act({ do: "drop-project", id: ofProject(project), dropped: !dropped }));
    }
    // Every team can begin with one: of projects this alone is there before the first.
    on("Add a project", undefined, () => ui.setOver({ is: "add-project" }));
    on("Undo the last change", "z", () => store.undo());
    on("Undo the last change", "mod+z", () => store.undo());
    on("Search", "/", () => ui.setOver({ is: "menu", items: true }));
    if (page === "board") {
      on("Filter", "f", () => ui.setOver({ is: "filter" }));
      for (const [by, name] of [
        ["list", "Filter by list"], ["assignee", "Filter by who it is assigned to"], ["tag", "Filter by tag"], ["roadmap", "Filter by roadmap item"], ["board", `Filter by ${boardThere(shown).one.replace("Board", "board")}`],
      ] as const) if (filtersOf(shown, view).includes(by)) on(name, undefined, () => ui.setOver({ is: "filter", by }));
      if (!view.urgent) on("Show only what is urgent", "Shift+U", () => seen({ ...view, urgent: true }));
      on("Show only mine", "Shift+I", () => seen({ ...view, assignee: [shown.you] }));
      if (isFiltered(view)) on("Take every filter off", "Shift+F", () => seen(unfiltered(view)));
      on("How the board is shown", "Shift+V", () => ui.setOver({ is: "display" }));
      const { as, ...rest } = view;
      on(as ? "Show columns" : "Show rows", "v", () => seen(as ? rest : { ...rest, as: "list" }));
      const { state: _, ...open_ } = view;
      if (view.state !== "ended") on("Show what ended", "Shift+X", () => seen({ ...open_, state: "ended" }));
      if (view.state !== "later") on("Show what is put off", "Shift+L", () => seen({ ...open_, state: "later" }));
      if (view.state) on("Show the open ones", { ended: "Shift+X", later: "Shift+L", all: undefined }[view.state], () => seen(open_));
      if (view.state !== "all") on("Show all of it, whatever became of it", undefined, () => seen({ ...open_, state: "all" }));
      const { sort } = view;
      if (sort) on("Show the board's order", "Shift+S", () => seen(inOrder(view)));
      if (sort !== "changed") on("Order by the last change", sort ? undefined : "Shift+S", () => seen({ ...view, sort: "changed" }));
      if (sort !== "number") on("Order by number", undefined, () => seen({ ...view, sort: "number" }));
      const { hidden, ...without } = view;
      const more = shown.lists.some((list) => list.hidden);
      if (more) on(hidden ? "Leave the hidden lists out" : "Show the hidden lists too", "Shift+H", () => seen(hidden ? without : { ...without, hidden: true }));
    }
    // A star in the side bar with the focus on it.
    const star = document.activeElement?.closest<HTMLElement>("[data-star]")?.dataset.star;
    if (star !== undefined && stars.includes(star)) {
      const at = stars.indexOf(star);
      // The work item that is open beside it is not the one that these keys move then.
      all.splice(0, all.length, ...all.filter(({ keys }) => !/^Alt\+(Shift\+)?Arrow/.test(keys ?? "")));
      const move = (to: number) => {
        put(star, to);
        store.say(`${calledNow(shown, star).name} is ${to + 1} of ${stars.length} among your stars`, false);
      };
      if (at > 0) on("Move the star up", "Alt+ArrowUp", () => move(at - 1));
      if (at < stars.length - 1) on("Move the star down", "Alt+ArrowDown", () => move(at + 1));
    }
    const go = (name: string, keys: string | undefined, run: () => void) => all.push({ name, group: "Go to", run, ...(keys ? { keys } : {}) });
    go("Home", "g h", to("home"));
    go("The board", "g b", to("board"));
    go("The roadmap", "g r", to("roadmap"));
    go("My work items", "g m", () => seen({ assignee: [shown.you] }));
    go("Search in every text", "g s", to("search"));
    if (trialOf(team, "timeline")) go("The timeline", undefined, to("timeline"));
    if (trialOf(team, "trello") && isOwner(team) && canCome("trello", followedOf(team))) all.push({ name: "Bring a board from Trello", group: "The board", run: () => ui.setOver({ is: "from-trello" }) });
    if (trialOf(team, "jira") && isOwner(team) && canCome("jira", followedOf(team))) all.push({ name: "Bring a space from Jira", group: "The board", run: () => ui.setOver({ is: "from-jira" }) });
    if (hasProjects) go("The projects", "g o", to("projects"));
    go("The lists", "g l", to("lists"));
    go("The people", "g p", to("people"));
    for (const { id, name } of shown.projects ?? []) {
      if (id !== project) all.push({ name: `The project ${name}`, group: "Go to", run: () => void navigate({ to: "/$team/projects/$project", params: { team, project: id } }) });
    }
    stars.forEach((star, at) => go(`Starred: ${calledNow(shown, star).name}`, at < 9 ? `g ${at + 1}` : undefined, () => void navigate({ href: `/app/${team}/${star}` })));
    for (const { team_ref, team_name } of me.teams) {
      if (team_ref !== team) {
        all.push({ name: `The team ${team_name}`, group: "Go to", run: () => void navigate({ to: "/$team", params: { team: team_ref } }) });
      }
    }
    if (me.teams.length > 1) {
      const at = me.teams.findIndex(({ team_ref }) => team_ref === team);
      const { team_ref } = me.teams[(at + 1) % me.teams.length]!;
      go("The next team", "g t", () => void navigate({ to: "/$team", params: { team: team_ref } }));
    }
    const about = (name: string, keys: string | undefined, run: () => void, once?: true) =>
      all.push({ name, group: "The page", run, ...(keys ? { keys } : {}), ...(once && { once }) });
    if (beside) {
      about("Hide the work item beside the page", some.length > 0 ? undefined : "Escape", () => open.go(undefined), true);
      const order = {
        // From the top of the page to its end, whichever part each stands in.
        roadmap: () => [Object.values(roadmapOf(shown).parts).flat().filter(({ in_project }) => !onlyOf || in_project === onlyOf).map(({ id }) => id)],
        // What was found is the server's answer, and stands on the page alone.
        search: () => [onPage(".hits [data-id]")],
        home: () => [onPage(".home [data-id]")],
        projects: () => [onPage(".project [data-id]")],
        timeline: () => [onPage(".timeline [data-id]")],
        board: () => columns(shown, view).map(({ items }) => items.map(({ id }) => id)),
        // On the way to another page the address has that one already, and the work item is still beside.
      }[page as "board"]?.() ?? [];
      const ids = order.find((ids) => ids.includes(beside));
      const at = ids?.indexOf(beside) ?? -1;
      if (ids?.[at + 1]) about("The next one", "j", () => open.go(ids[at + 1]!, { replace: true }));
      if (ids?.[at - 1]) about("The one before", "k", () => open.go(ids[at - 1]!, { replace: true }));
    }
    else if (release !== undefined) about("Hide the release beside the page", some.length > 0 ? undefined : "Escape", () => open.go(undefined), true);
    else if (project) {
      const rows = [...document.querySelectorAll<HTMLElement>("[data-requirement]")];
      const at = rows.findIndex((row) => row.contains(document.activeElement));
      const step = (row: HTMLElement) => () => (row.focus({ preventScroll: true }), row.scrollIntoView({ block: "nearest" }));
      if (rows[at + 1]) about("The next requirement", "j", step(rows[at + 1]!));
      if (rows[at - 1]) about("The requirement before", "k", step(rows[at - 1]!));
    }
    // In a narrow window it has no other place than over the page. The menu, when it is asked for there, closes first:
    // what had the focus before gets it back while it is still there, and from there it goes on.
    const side = sideNow();
    if (side !== "narrow") about(side === "hidden" ? "Show the side bar" : "Hide the side bar", "b", () => (document.querySelector("dialog[open]") ? void setTimeout(turnSide) : turnSide()), true);
    about("Every command", "mod+k", () => ui.setOver({ is: "menu", items: false }));
    about("The keys", "?", () => ui.setOver({ is: "keys" }));
    about({ auto: "Dark or light: as the system", light: "Dark or light: light", dark: "Dark or light: dark" }[theme], "g d", next);
    return all;
  };
}

const NAMES: Record<DeedOf, string> = { end: "Close, as done, dropped or for later", move: "Move to a list", assign: "Assign to somebody", put: "Put under a roadmap item" };
/** What these change is one work item's own: they do nothing while several are chosen, lest somebody believe it done to all. */
const FOR_ONE = ["t", "i", "]", "[", "e", "m", "o", "w", "d", "q", "Shift+Q", "Shift+P", "Shift+B", "Shift+E", "Alt+ArrowUp", "Alt+ArrowDown", "Alt+Shift+ArrowUp", "Alt+Shift+ArrowDown"];

/** What chooses a card of the board, those after it or before it, and all of its list. A card has to be meant by itself: one that is only open is not. */
function choosing(store: Store, view: View): Command[] {
  const at = document.activeElement;
  if (at?.closest(".beside")) return [];
  const lists = columns(store.shown!, view);
  const { choice } = store;
  const id = aimed(undefined);
  const item = id === undefined ? undefined : store.shown!.byId.get(store.now(id));
  const of = at?.closest<HTMLElement>("#main [data-list], #main [data-past]")?.dataset;
  const here = of ? lists.find(({ list, past }) => list.key === (past ? of.past : of.list)) : lists.find(({ items }) => item && items.includes(item));
  const all: Command[] = [];
  if (item && lists.some(({ items }) => items.includes(item))) {
    const { items } = lists.find(({ items }) => items.includes(item))!;
    const on = (name: string, keys: string, run: () => void, once?: true) => all.push({ name, keys, group: "This work item", about: `${numbered(item)} ${item.title}`, run, ...(once && { once }) });
    on(choice.among(lists).includes(item) ? "Let it go" : "Choose it", "Space", () => choice.turn(item.id), true);
    const beside = (by: 1 | -1) => items[items.indexOf(item) + by];
    // On a card with the focus the board does these itself, and the focus goes with them.
    for (const [by, name, keys] of [[1, "Choose the next one too", "Shift+ArrowDown"], [-1, "Choose the one before too", "Shift+ArrowUp"]] as const) {
      const next = beside(by);
      if (next) on(name, keys, () => choice.runTo(next.id, lists, item.id));
    }
  }
  if (here && here.items.length > 0) all.push({ name: `Choose all ${here.items.length} in ${here.list.name}`, keys: "mod+a", group: "The board", run: () => choice.addAll(here.items) });
  return all;
}

const onPage = (which: string): string[] => [...new Set([...document.querySelectorAll<HTMLElement>(which)].map(({ dataset }) => dataset.id!))];

const SHOWN: Record<string, string> = isMac
  ? { mod: "⌘", Alt: "⌥", Shift: "⇧", ArrowUp: "↑", ArrowDown: "↓", Escape: "Esc" }
  : { mod: "Ctrl", ArrowUp: "↑", ArrowDown: "↓", Escape: "Esc" };

export function Keys({ keys }: { keys: string }) {
  return (
    <span className="keys">
      {keys.split(" ").map((key, at) => (
        <kbd key={at}>{key.split("+").map((part) => SHOWN[part] ?? (part.length === 1 ? part.toUpperCase() : part)).join(isMac ? "" : "+")}</kbd>
      ))}
    </span>
  );
}

function pressed(event: KeyboardEvent): string {
  const letter = /^[a-z]$/i.test(event.key) ? event.key.toLowerCase() : event.key === " " ? "Space" : event.key;
  // How a keyboard comes by `?` or `[` is its own affair: with Shift on one, with Alt or AltGr on another.
  const isSign = letter.length === 1 && !/^[a-z]$/.test(letter);
  const parts = [];
  if ((isMac ? event.metaKey : event.ctrlKey) && !event.getModifierState("AltGraph")) parts.push("mod");
  if (event.altKey && !isSign) parts.push("Alt");
  if (event.shiftKey && !isSign) parts.push("Shift");
  return [...parts, letter].join("+");
}

const isTyping = (target: EventTarget | null): boolean =>
  target instanceof HTMLElement && target.matches("input:not([type=checkbox]), textarea, select, [contenteditable]");

/** Runs the command of each key, unless somebody is writing or something is open over the page. */
export function useKeys(commands: () => Command[], beside: string | undefined, used: (what: "menu" | "keys") => void): void {
  const now = useRef(commands);
  now.current = commands;
  const heard = useRef(used);
  heard.current = used;
  useAim(beside);
  // Before the page is drawn, here and wherever a page listens for a key or the pointer: `useEffect` can come after that, and what a person
  // does in between would be lost.
  useLayoutEffect(() => {
    let first: { key: string; at: number } | undefined;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || document.querySelector("dialog[open]")) return;
      const key = pressed(event);
      if (isTyping(event.target) && key !== "mod+k") return;
      const before = first && Date.now() - first.at < 1500 ? `${first.key} ${key}` : undefined;
      first = undefined;
      const all = now.current();
      const command = all.find(({ keys }) => keys?.replace(/Shift\+([A-Z])$/, (_, letter: string) => `Shift+${letter.toLowerCase()}`) === (before ?? key));
      if (command) {
        // Enter on a card is its link's, and on a button the button's.
        if (command.keys === "Enter" && (event.target as Element).closest("a, button")) return;
        // Space is a button's own, and a box's.
        if (command.keys === "Space" && (event.target as Element).closest("button, input, summary")) return;
        event.preventDefault();
        if (command.once && event.repeat) return;
        // Whoever goes the short way need not be told of it.
        if (command.keys === "mod+k") heard.current("menu");
        else if ((command.group === "This work item" || command.group === "The chosen") && !["Enter", "Escape"].includes(command.keys!)) heard.current("keys");
        command.run();
      } else if (before === undefined && all.some(({ keys }) => keys?.startsWith(`${key} `))) first = { key, at: Date.now() };
    };
    addEventListener("keydown", onKeyDown);
    return () => removeEventListener("keydown", onKeyDown);
  }, []);
}
