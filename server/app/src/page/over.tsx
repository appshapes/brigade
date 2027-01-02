// What opens over the page: the command menu, what picks a value, a new work item, two texts that disagree, the keys.

import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type FormEvent } from "react";
import type { Shown } from "../core/store.ts";
import type { Event, Found, FoundRequirement, Item, Wait } from "../shapes.ts";
import { ask, sentence } from "../core/ask.ts";
import { oneLine, TEXTS, without, type Act, type ActOn } from "../core/acts.ts";
import { readBy, takesNew, thereToo, usualOf } from "../core/goes-there.ts";
import { ofProject, ofRequirement, onProject } from "../core/named.ts";
import { releaseName, standingOf, underHeadings } from "../core/project.ts";
import { above, boardThere, boardsThere, canGoOut, chosenOf, filtersOf, hasEnded, hasWords, isAsked, isByItsList, isOff, isUrgent, isWork, marked, NOBODY, NONE, onBoard, personNow, releaseOf, tally, toCome, waitsOf, withWait, type Many } from "../core/view.ts";
import { BY, Display, nameBy } from "./bar.tsx";
import { BesideDialog, EarlierTexts } from "./beside.tsx";
import { Keys, type Command } from "./commands.tsx";
import { AnswerDialog, AskDialog, DecideDialog, WithdrawDialog } from "./decision.tsx";
import { atOf, Dialog, isMac, isSend, Pick, PickSome, type At, type Option } from "./dialog.tsx";
import { choose, chosen, useDraft } from "./drafts.ts";
import { FileOver } from "./files.tsx";
import { FromJira } from "./from-jira.tsx";
import { FromTrello } from "./from-trello.tsx";
import { Grows } from "./grows.tsx";
import { notAsked, Onto, PickBoard, toolHere, useBoards } from "./elsewhere.tsx";
import { Icon } from "./icons.tsx";
import { called, Dot, Face, ListMark, numbered, signed, standing, standWord, Tag, takenUpBy, Urgent, waitName } from "./looks.tsx";
import { NameIt } from "./naming.tsx";
import { AddProject, RenameProject, useProject } from "./project.tsx";
import { Several, useWide } from "./several.tsx";
import { AddRequirement, inFull, MarkDialog, RequirementOver, Sign } from "./requirement.tsx";
import { Account, Teams } from "./side.tsx";
import { leaveSide, useSide, whereStars } from "./sidebar.ts";
import { useToldHere } from "./again.tsx";
import { read, useTelling, type Choice, type Refused } from "./stores.ts";
import { useShown, useTeam } from "./team.tsx";
import { useOpenItem, useSetView, useToProject, useUi, useView, useWhere, type ChangeOf, type DeedOf, type Over as Open } from "./ui.tsx";
import { askable, askableOf, peopleOf, reached, WhatFor, workFor } from "./waiting.tsx";

export function Over({ commands }: { commands: () => Command[] }) {
  const { store } = useTeam();
  const { over, setOver } = useUi();
  // One made in this tab may have got its id since this was opened.
  const now = (wait: Wait | undefined) => (wait && "item" in wait ? { item: store.now(wait.item) } : wait);
  const close = () => setOver(undefined);
  if (!over) return null;
  switch (over.is) {
    case "menu":
      return <Menu key={String(over.items)} items={over.items} commands={commands} close={close} />;
    case "keys":
      return <AllKeys commands={commands} close={close} />;
    case "add":
      return <Add {...over} close={close} />;
    case "filter":
      return over.by ? <Filter key={over.by} by={over.by} at={over.at} close={close} /> : <Filters at={over.at} close={close} />;
    case "display":
      return <Display at={over.at} close={close} />;
    case "team":
      return <Teams at={over.at} close={close} />;
    case "account":
      return <Account at={over.at} close={close} />;
    case "name":
      return <NameIt key={over.person} person={over.person} not={over.not} at={over.at} close={close} />;
    case "rename-project":
      return <RenameProject id={over.id} close={close} />;
    case "from-trello":
      return <FromTrello close={close} />;
    case "from-jira":
      return <FromJira key={over.back?.id} back={over.back} close={close} />;
    case "add-project":
      return <AddProject close={close} />;
    case "add-requirement":
      return <AddRequirement project={over.project} heading={over.heading} close={close} />;
    case "requirement":
      return <RequirementOver key={over.what} {...over} close={close} />;
    case "mark":
      return <MarkDialog {...over} close={close} />;
    case "project":
    case "release":
    case "serves":
    case "breaks":
      return <Projects key={over.is} {...over} close={close} />;
    case "answer":
      return <AnswerDialog key={over.version} {...over} close={close} />;
    case "withdraw":
      return <WithdrawDialog key={over.version} {...over} close={close} />;
    case "decide":
      return <DecideDialog {...over} close={close} />;
    case "ask":
      return <AskDialog {...over} close={close} />;
    case "several":
      return <OfSeveral key={over.what} what={over.what} at={over.at} close={close} />;
    case "beside":
      return <BesideDialog {...over} close={close} />;
    case "file":
      return <FileOver {...over} close={close} />;
    case "texts":
      return <EarlierTexts {...over} close={close} />;
    case "for":
      return <For {...over} close={close} />;
    case "waits-for":
      return <WaitsFor {...over} instead={now(over.instead)} close={close} />;
    default:
      return <Change key={over.is} what={over.is} id={over.id} instead={now(over.instead)} at={over.at} close={close} />;
  }
}

// One value of a work item

function useOptions() {
  const shown = useShown();
  return useMemo(() => {
    const tags = new Map<string, number>();
    for (const { tags: all } of shown.items) for (const tag of all) tags.set(tag, (tags.get(tag) ?? 0) + 1);
    return {
      list: shown.lists.map(({ key, name, hidden }): Option => ({ key, name, mark: <ListMark shown={shown} list={key} />, ...(hidden ? { hint: "hidden" } : {}) })),
      assignee: peopleOf(shown),
      tag: [...tags].sort((a, b) => b[1] - a[1]).map(([tag, count]): Option => ({ key: tag, name: tag, mark: <Dot tag={tag} />, hint: count })),
      roadmap: shown.roadmap.flatMap((id) => shown.byId.get(id) ?? []).map((item): Option => ({ key: item.id, name: `${numbered(item)} ${item.title}`, mark: <Icon is="goal" /> })),
      board: boardsThere(shown).map((name): Option => ({ key: name, name, mark: <Icon is="link" /> })),
    };
  }, [shown]);
}

function For({ id: asked, person, pick, at, close }: { id: string; person?: string | undefined; pick(person: string): void; at?: At | undefined; close: () => void }) {
  const { store } = useTeam();
  const shown = useShown();
  const item = shown.byId.get(store.now(asked));
  // Somebody else is who it is mostly for.
  const [you, ...others] = peopleOf(shown);
  return (
    <Pick
      label="Whom the comment is for" about={item && `${numbered(item)}  ${item.title}`} hint="For whom?" keys={<Keys keys="@" />} at={at} close={close} digits options={[...others, ...(you ? [you] : [])]} chosen={person} pick={pick}
    />
  );
}

function Change({ what, id: asked, instead, at, close }: { what: ChangeOf; id: string; instead?: Wait | undefined; at?: At | undefined; close: () => void }) {
  const { act, store } = useTeam();
  const shown = useShown();
  const options = useOptions();
  const id = store.now(asked);
  const item = shown.byId.get(id);
  if (!item) return null;
  const name = numbered(item);
  const common = { about: `${name}  ${item.title}`, at, close };
  const none = (name: string): Option => ({ key: NONE, name, mark: <Face name={undefined} /> });
  switch (what) {
    case "move":
      return (
        <Pick {...common} label={`Move ${name} to a list`} hint="Move to…" keys={<Keys keys="s" />} digits options={options.list} chosen={item.list} pick={(list) => list !== item.list && act({ do: "move", id, list })} />
      );
    case "assign":
      return (
        <Pick
          {...common} label={`Assign ${name} to somebody`} hint="Assign to…" keys={<Keys keys="a" />} digits options={[...options.assignee, none("Nobody")]} chosen={item.assignee_id ?? (item.assignee ? undefined : NONE)}
          pick={(key) => key !== (item.assignee_id ?? (item.assignee ? undefined : NONE)) && act({ do: "assign", id, to: key === NONE ? null : { person_id: key } })}
        />
      );
    case "put":
      return (
        <Pick
          {...common} label={`Put ${name} under a roadmap item`} hint="Put under…" keys={<Keys keys="p" />} options={[...options.roadmap, { key: NONE, name: "None" }]} chosen={item.roadmap ?? NONE}
          pick={(key) => key !== (item.roadmap ?? NONE) && act({ do: "put", id, roadmap: key === NONE ? null : key })}
        />
      );
    case "end":
      return (
        <Pick
          {...common} label={hasEnded(item) ? `How ${name} ended` : `Close ${name}`} hint={hasEnded(item) ? "How did it end?" : "Done, dropped or later?"} keys={<Keys keys="x" />}
          digits options={hasEnded(item) ? ENDS : [...ENDS, LATER]} chosen={item.state}
          pick={(is) => is !== item.state && act({ do: "state", id, is: is as "done" })}
        />
      );
    case "state": {
      const open: Option = { key: "open", name: item.kind ? "On the roadmap" : "On the lists", also: "open reopen take up", mark: <Icon is="board" />, hint: "it is work now" };
      return (
        <Pick
          {...common} label={`How ${name} stands`} hint="How does it stand?" digits options={[open, LATER, ...ENDS]} chosen={item.state}
          pick={(is) => {
            if (is !== item.state || (is === "open" && isByItsList(item))) act({ do: "state", id, is: is as "done" });
            // Nothing was said of it that could be taken back: it is its list, or what it is under.
            else if (is === "open" && !isWork(item)) store.say(`${standing(shown, item)}. ${takenUpBy(shown, item)}`, false);
          }}
        />
      );
    }
    case "onto":
      return <Onto item={item} at={at} close={close} />;
    case "waits":
      return <Waits {...common} item={item} instead={instead} />;
    case "tag":
      return (
        <PickSome
          {...common} label={`The tags of ${name}`} hint="Change the tags…" keys={<Keys keys="t" />} options={options.tag} chosen={item.tags}
          make={newTag(options.tag, shown.limits.tag)}
          pick={(tags, before) => {
            const [add, remove] = [tags.filter((tag) => !before.includes(tag)), before.filter((tag) => !tags.includes(tag))];
            if (add.length + remove.length > 0) act({ do: "tag", id, add, remove });
          }}
        />
      );
  }
}

function OfSeveral(of: { what: DeedOf; at?: At | undefined; close: () => void }) {
  const options = useOptions();
  return <Several {...of} options={{ ...options, ends: [...ENDS, LATER], none: { key: NONE, name: "Nobody", mark: <Face name={undefined} /> }, open: { key: "open", name: "Open again", also: "reopen take up", mark: <Icon is="board" />, hint: "it is work now" } }} />;
}

/** The project that an item is in, the release that it goes out in, or the requirements that it serves or breaks. */
function Projects({ is, id: asked, at, close }: { is: "project" | "release" | "serves" | "breaks"; id: string; at?: At | undefined; close: () => void }) {
  const { act, store } = useTeam();
  const shown = useShown();
  const id = store.now(asked);
  const item = shown.byId.get(id);
  const project = useProject(item?.in_project);
  if (!item) return null;
  const name = numbered(item);
  const common = { about: `${name}  ${item.title}`, at, close };
  if (is === "project") {
    return (
      <Pick
        {...common} label={`The project of ${name}`} hint="Which project is it of?" keys={<Keys keys="o" />} digits chosen={item.project ?? NONE}
        options={[...(shown.projects ?? []).map(({ id, name }): Option => ({ key: id, name, mark: <Icon is="page" /> })), { key: NONE, name: item.kind ? "None" : "None of its own", ...(item.kind ? {} : { hint: "it is in its roadmap item's" }) }]}
        pick={(key) => key !== (item.project ?? NONE) && act({ do: "in-project", id, project: key === NONE ? null : ofProject(key) })}
      />
    );
  }
  if (is === "release") {
    // One that is out keeps it, but for one that came out without it: as long as that is named, the work stays on the lists. Of those
    // to come it takes the place of every one that is named.
    const own = (item.releases ?? []).flatMap((id) => releaseOf(shown, id) ?? [])
      .filter(({ id, published, dropped }) => !dropped && (!published || item.in_releases?.[id] === "without")).map(({ id }) => id);
    const goes = canGoOut(item);
    const all = goes ? toCome(shown, item) : [];
    const now = all.filter(({ id }) => own.includes(id));
    const options = all.map((one): Option => ({ key: one.id, name: releaseName(one), mark: <Icon is="waits" /> }));
    const gives = (add: string[], remove: string[]) => add.length + remove.length > 0 && act({ do: "releases", id, add, remove });
    // In two or more, as a work item in Jira can be, each is ticked by itself, and one that is out is left as it is.
    if (now.length > 1) {
      return (
        <PickSome
          {...common} label={`The releases of ${name}`} hint="Which releases does it go out in?" keys={<Keys keys="Shift+O" />} chosen={now.map(({ id }) => id)} options={options}
          pick={(keys, before) => gives(keys.filter((key) => !before.includes(key)), before.filter((key) => !keys.includes(key)))}
        />
      );
    }
    const over = above(shown, item);
    const isWithIt = goes && !!over && all.some(({ id }) => over.releases?.includes(id));
    const none: Option = { key: NONE, name: item.kind || !goes ? "None" : "None of its own", ...(isWithIt ? { hint: "as its roadmap item" } : !goes && { hint: "it is no work now" }) };
    return (
      <Pick
        {...common} label={`The release of ${name}`} hint="Which release does it go out in?" keys={<Keys keys="Shift+O" />} digits chosen={own.length === 0 ? NONE : now.length === 1 ? now[0]!.id : undefined}
        options={[...options, none]}
        pick={(key) => gives(key === NONE || own.includes(key) ? [] : [key], own.filter((id) => id !== key))}
      />
    );
  }
  // Its requirements are shown once they are there: what is picked is told by what was chosen when it opened.
  if (!project) return null;
  const named = (ids: string[]) => ids.map((one) => ofRequirement(project.id, one));
  const others = (item[is] ?? []).filter((one) => !project.requirements.some(({ id }) => id === one));
  return (
    <PickSome
      {...common} label={`What ${name} ${is}`} hint={`Which requirement does it ${is === "serves" ? "serve" : "break"}?`} chosen={(item[is] ?? []).filter((one) => !others.includes(one))}
      options={underHeadings(project.requirements).flatMap(({ heading, requirements }) => requirements.map((one): Option => ({
        key: one.id, name: [one.label, one.title.text].filter(Boolean).join(" "), group: heading, mark: <Sign is={standingOf(project, one)} />, hint: inFull(standingOf(project, one)).toLowerCase(),
      })))}
      pick={(now, before) => {
        const [add, remove] = [now.filter((one) => !before.includes(one)), before.filter((one) => !now.includes(one))];
        if (add.length + remove.length > 0) act({ do: is, id, add: named(add), remove: named(remove) });
      }}
    />
  );
}

const ENDS: Option[] = [
  { key: "done", name: "Done", mark: <Icon is="check" />, hint: "the work was done" },
  { key: "dropped", name: "Dropped", mark: <Icon is="close" />, hint: "it is not going to be done" },
];

const LATER: Option = { key: "later", name: "Later", also: "put off not now", mark: <Icon is="waits" />, hint: "put off, and not ended" };

/** One thing more that it waits on, one less, or one in the place of another: each is an act of its own, so that each can be undone. */
function Waits({ item: is, instead, ...common }: { item: Item; instead: Wait | undefined; about: string; at?: At | undefined; close: () => void }) {
  const { act } = useTeam();
  const ui = useUi();
  const shown = useShown();
  const people = useMemo(() => askableOf(shown), [shown]);
  const [words, setWords] = useState("");
  const item = useMemo(() => without(is, instead), [is, JSON.stringify(instead)]);
  const had = waitsOf(shown, item).filter((wait) => !isAsked(wait));
  const options = useMemo(() => {
    const on = new Set(had.flatMap((wait) => ("item" in wait ? [wait.item] : [])));
    // What is under the same roadmap item is meant most often, and is there before anything is typed.
    const items = workFor(shown, words, (one) => !!item.roadmap && one.roadmap === item.roadmap, (one) => one.id === item.id || on.has(one.id));
    return [
      ...(instead ? [] : had).map((wait, at): Option => ({ key: `off ${at}`, name: waitName(shown, wait), group: "It waits on", mark: <Icon is="waits" />, hint: "take it off" })),
      ...items.map((one): Option => ({ ...one, key: `item ${one.key}`, group: "Wait on a work item" })),
      ...people.map((one): Option => ({ ...one, key: `person ${one.key}`, group: "Wait on somebody" })),
    ];
  }, [had.length, words, shown, people, item]);
  const wait = (on: Wait[]) => act({ do: "waits", id: item.id, on });
  return (
    <Pick
      {...common} label={`What ${numbered(item)} waits on${instead ? ` in place of ${waitName(shown, instead)}` : ""}`} hint="Wait on a work item or a person…" keys={<Keys keys="w" />} words={setWords} options={options} under={notAsked(shown, common.close)}
      pick={(key) => {
        const [what, of = ""] = key.split(" ");
        if (what === "off") wait((item.waits_on ?? []).filter((one) => one !== had[Number(of)]));
        else if (what === "item") wait(withWait(shown, item, { item: of }));
        else ui.setOver({ is: "waits-for", id: item.id, person: of, instead, at: common.at });
      }}
    />
  );
}

/** What it waits for from somebody. */
function WaitsFor({ id: asked, person, instead, at, close }: { id: string; person: string; instead?: Wait | undefined; at?: At | undefined; close: () => void }) {
  const { act, store } = useTeam();
  const shown = useShown();
  const id = store.now(asked);
  const item = shown.byId.get(id);
  const who = askable(shown, person);
  const ui = useUi();
  // Who goes while it is said what for is waited on no more: it is asked again whom.
  const isAgain = !!item && !who;
  useEffect(() => {
    if (isAgain) ui.setOver({ is: "waits", id, instead, at });
  }, [isAgain]);
  if (!item || !who) return null;
  const label = `What ${numbered(item)} waits for from ${person === shown.you ? "you" : called(shown, who.name)}`;
  return (
    <WhatFor
      label={label} about={`${numbered(item)}  ${item.title}`} at={at} close={close}
      send={(text) => act({ do: "waits", id, on: withWait(shown, without(item, instead), { member: who.name, member_id: person, for: text }) })}
    />
  );
}

/** Everything that can be filtered by: a kind, or at once a value of any kind, found by its words. */
function Filters({ at, close }: { at?: At | undefined; close: () => void }) {
  const ui = useUi();
  const shown = useShown();
  const view = useView();
  const set = useSetView();
  const values = useValues();
  const [words, setWords] = useState("");
  const typed = words.trim();
  const options = useMemo((): Option[] => {
    // It takes the place of who is chosen.
    const { assignee: _, ...unchosen } = view;
    const mine: Option = { key: "mine", name: "Mine", also: "me my assigned to", mark: <Icon is="mine" />, hint: tally(shown, unchosen, "assignee").get(shown.you) ?? 0 };
    const urgent: Option = { key: "urgent", name: "Urgent", mark: <Icon is="urgent" />, hint: onBoard(shown, { ...view, urgent: true }).length };
    const all = filtersOf(shown, view);
    const kinds = all.map((by): Option => ({ key: `by ${by}`, name: nameBy(shown, by), mark: <Icon is={BY[by].icon} />, hint: <Icon is="next" /> }));
    if (!typed) return [mine, urgent, ...kinds, { key: "title", name: "Words in the title", mark: <Icon is="search" /> }];
    const title: Option = {
      key: "title", name: `Title has “${typed}”`, also: typed, mark: <Icon is="search" />, hint: onBoard(shown, { ...view, words: typed }).length,
    };
    return [title, mine, urgent, ...kinds, ...all.flatMap((by) => values(by).map((one): Option => ({ ...one, key: `${by} ${one.key}`, group: nameBy(shown, by) })))];
  }, [typed, shown, view, values]);
  return (
    <Pick
      label="Filter by" hint="Filter by a word, a person, a tag…" keys={<Keys keys="f" />} at={at} options={options} words={setWords}
      close={close}
      pick={(key) => {
        if (key === "mine") return set({ ...view, assignee: [shown.you] });
        if (key === "urgent") return set({ ...view, urgent: true });
        if (key === "title") {
          if (typed || view.words === undefined) return set({ ...view, words: typed });
          // They are there already and are changed in their pill, once this has closed and given the focus back.
          return void requestAnimationFrame(() => document.querySelector<HTMLInputElement>(".pill input")?.select());
        }
        const [first = "", ...rest] = key.split(" ");
        if (first === "by") return ui.setOver({ is: "filter", by: rest[0] as Many, at });
        const by = first as Many;
        set({ ...view, [by]: [...new Set([...(view[by] ?? []), rest.join(" ")])] });
      }}
    />
  );
}

/** The values of each filter, with how many work items each would leave, or add to those of the values that are chosen. */
function useValues(): (by: Many, chosen?: string[]) => Option[] {
  const shown = useShown();
  const now = useView();
  const options = useOptions();
  return useMemo(() => {
    const extra: Record<Many, Option[]> = {
      list: shown.past_lists.map(({ key, name }) => ({ key, name, also: "not on the board any more", mark: <ListMark shown={shown} list={key} /> })),
      assignee: [{ key: NOBODY, name: "Nobody", mark: <Face name={undefined} /> }],
      tag: [],
      roadmap: [{ key: NONE, name: "None" }],
      board: [{ key: NONE, name: "Only here" }],
    };
    return (by, chosen = chosenOf(shown, now, by)) => {
      const counts = tally(shown, { ...now, [by]: chosen }, by);
      return [...options[by], ...extra[by]].map((one) => ({ ...one, hint: `${chosen.length > 0 && !chosen.includes(one.key) ? "+" : ""}${counts.get(one.key) ?? 0}` }));
    };
  }, [shown, now, options]);
}

function Filter({ by, at, close }: { by: Many; at?: At | undefined; close: () => void }) {
  const shown = useShown();
  const view = useView();
  const values = useValues();
  const chosen = chosenOf(shown, view, by);
  const [ticked, setTicked] = useState(chosen);
  const options = useMemo(() => values(by, ticked), [values, by, ticked]);
  const set = useSetView();
  const label = { list: "Lists", assignee: "Assigned to", tag: "Tags", roadmap: "Under a roadmap item", board: boardThere(shown).many }[by];
  return (
    <PickSome
      label={label} hint={`${nameBy(shown, by)}…`} at={at} close={close} options={options} chosen={chosen} ticked={setTicked} digits={by === "list" || by === "assignee"}
      pick={(keys) => {
        const { [by]: _, ...rest } = view;
        set(keys.length > 0 ? { ...rest, [by]: keys } : rest);
      }}
    />
  );
}

// The command menu

function Menu({ items, commands, close }: { items: boolean; commands: () => Command[]; close: () => void }) {
  const shown = useShown();
  const open = useOpenItem();
  const to = useToProject();
  // What two keys do stands here once.
  const [all] = useState(() => commands().filter(({ isNot }) => !isNot).filter((one, at, every) => every.findIndex(({ name, group }) => name === one.name && group === one.group) === at));
  const [words, setWords] = useState("");
  const { found, state } = useSearch(words);
  const options = useMemo(() => {
    const run = items ? [] : all.map((command, at): Option => ({
      key: `do ${at}`, name: command.name, group: command.about ?? command.group, ...(command.keys ? { hint: <Keys keys={command.keys} /> } : {}),
    }));
    const asked = words.trim();
    if (!asked) return run;
    const hits = shown.items.filter((item) => hasWords(item, asked)).reverse();
    // A number means that work item before any other that has it in its title.
    hits.sort((a, b) => Number(b.number === Number(asked)) - Number(a.number === Number(asked)) || Number(isOff(a)) - Number(isOff(b)));
    // The words are held against the title here, and may be a number: they always fit what they found.
    return [...run, ...hits.slice(0, 20).map((item) => optionOf(item, "Work items", asked, asked))];
  }, [items, all, words, shown]);
  const texts = useMemo(() => [
    ...found.flatMap((hit): Option[] => {
      const one = hit.requirement;
      if (!one) return [];
      const project = projectOf(shown, one);
      const isTitle = hit.in === "title";
      const title = <Marked text={one.title} words={words} />;
      const stands = <span className="in"><Sign is={one.awaits ? "awaits" : one.reads} />{inFull(one.awaits ? "awaits" : one.reads)}{project && <span className="cut">· <Marked text={project} words={words} /></span>}</span>;
      return [{
        key: ofRequirement(one.project, hit.id), name: `${one.label} ${one.title}`, group: "Requirements", mark: <span className="number"><Marked text={one.label} words={words} /></span>,
        shows: isTitle ? <span className="and-how"><span>{title}</span>{stands}</span> : title,
        ...(!isTitle && { hint: <>{project && <><Marked text={project} words={words} />: </>}<Excerpt of={hit} words={words} /></> }),
      }];
    }),
    ...found.flatMap((hit): Option[] => {
      const item = shown.byId.get(hit.id);
      return item && hit.in !== "title" ? [{ ...optionOf(item, "In the texts", words), hint: <Excerpt of={hit} words={words} /> }] : [];
    }),
  ], [found, shown, words]);
  const go = (key: string) => {
    const one = onProject(key);
    if (one) to(one.project, one.requirement);
    else open.go(key);
  };
  return (
    <Pick
      label={items ? "Search by title, number or any text" : "What do you want to do?"} close={close} options={options} found={texts} isDue={state === "asks"} words={setWords}
      none={!words ? "Type a word or a number." : typeof state === "object" ? state.error : state === "asks" ? "Searching…" : "Nothing has these words."}
      pick={(key) => (key.startsWith("do ") ? (leaveSide(), all[Number(key.slice(3))]!.run()) : go(key))}
    />
  );
}

const optionOf = (item: Item, group: string, words: string, also = ""): Option => ({
  key: item.id, name: item.title, shows: <><Marked text={item.title} words={words} />{isUrgent(item) && <> <Urgent /></>}</>, also, group, mark: <span className="number">{numbered(item)}</span>, ...(standWord(item) ? { hint: standWord(item) } : {}),
});

/** A text with every one of the words marked that somebody looks for. */
export function Marked({ text, words }: { text: string; words: string }) {
  return marked(text, words).map(([part, is], at) => (is ? <mark key={at}>{part}</mark> : part));
}

export function Excerpt({ of: { excerpt: [before, word, after] }, words }: { of: Found; words: string }) {
  return <span className="excerpt"><Marked text={before} words={words} /><mark>{word}</mark><Marked text={after} words={words} /></span>;
}

/** What a requirement that was found says of its project. */
export function projectOf(shown: Shown, { project, dropped_project }: FoundRequirement): string | undefined {
  return dropped_project === undefined ? shown.projects?.find(({ id }) => id === project)?.name : `dropped project ${dropped_project}`;
}

/** What the server finds in every text, a moment after the last word was typed. */
export function useSearch(words: string): { found: Found[]; more: boolean; moreRequirements: boolean; state: "done" | "asks" | { error: string } } {
  const { team } = useWhere();
  const [answer, setAnswer] = useState<{ words: string; found: Found[]; more?: true; more_requirements?: true; error?: string }>({ words: "", found: [] });
  const asked = words.trim();
  useEffect(() => {
    if (!asked) return setAnswer({ words: "", found: [] });
    const ended = new AbortController();
    const timer = setTimeout(async () => {
      try {
        const answer = await ask("search", { team_ref: team, query: asked }, ended.signal);
        if (!ended.signal.aborted) setAnswer({ words: asked, ...answer });
      } catch (error) {
        if (!ended.signal.aborted) setAnswer({ words: asked, found: [], error: sentence(error) });
      }
    }, 120);
    return () => {
      clearTimeout(timer);
      ended.abort();
    };
  }, [asked, team]);
  const state = answer.words !== asked ? "asks" : answer.error ? { error: answer.error } : "done";
  return { found: answer.found, more: !!answer.more, moreRequirements: !!answer.more_requirements, state };
}

function AllKeys({ commands, close }: { commands: () => Command[]; close: () => void }) {
  const { projects } = useShown();
  const side = useSide();
  const [all] = useState(() => commands().filter(({ keys, isNot }) => keys && !isNot));
  const groups = [...new Set(all.map(({ group }) => group))];
  const canChoose = useWide();
  const here = all.some(({ group }) => group === "This work item");
  return (
    <Dialog label="The keys" close={close} wide>
      <h2>The keys</h2>
      {!here && <p className="quiet">More keys work on the card that has the focus, on the one under the pointer, and on the work item that is open.</p>}
      <div className="all-keys">
        {groups.map((group) => (
          <section key={group}>
            <h3>{all.find((one) => one.group === group)?.about ?? group}</h3>
            <dl>
              {[...new Set(all.filter((one) => one.group === group).map(({ name }) => name))].map((name) => (
                <div key={name}><dt>{name}</dt><dd>{all.filter((one) => one.group === group && one.name === name).map(({ keys }) => <Keys key={keys} keys={keys!} />)}</dd></div>
              ))}
            </dl>
          </section>
        ))}
      </div>
      <h3 id="quick">What makes it quick</h3>
      <ul className="quick" aria-labelledby="quick">
        <li><Icon is="menu" /><span><Keys keys="mod+k" /> finds any work item, and does whatever you can do here.</span></li>
        <li><Icon is="keys" /><span>Point at a card and press a key, and it is done to that card.</span></li>
        <li><Icon is="star" /><span>Star a work item or a filter that you come back to, and it stands {whereStars(side)}.</span></li>
      </ul>
      <p className="quiet">Arrows, J and K go from card to card, and from row to row on the roadmap and in what a search found, where ↓ goes from the words to the first.{!!projects?.length && " On a project’s page J and K go from requirement to requirement."} A key acts on the card with the focus, else on the one under the pointer. {canChoose && "On the board Space chooses a card, and to close, move, assign or put under is then for all that are chosen; a card that you drag goes alone. "}{isMac ? "⌘" : "Ctrl"}+Enter sends what you write.</p>
      <div className="acts"><button type="button" autoFocus onClick={close}>Back</button></div>
    </Dialog>
  );
}

// A new work item

function Add({ roadmap: asRoadmap = false, list: given, under, serves, usually, close }: Omit<Extract<Open, { is: "add" }>, "is"> & { close: () => void }) {
  const { act, store } = useTeam();
  const shown = useShown();
  const options = useOptions();
  const view = useView();
  const { team } = useWhere();
  const [title, setTitle] = useDraft(`${team} new title`);
  const [description, setDescription] = useDraft(`${team} new description`);
  const first = shown.lists.find(({ hidden }) => !hidden) ?? shown.lists[0]!;
  const only = (by: Many) => (view[by]?.length === 1 ? view[by][0] : undefined);
  const isOwn = ({ store: its, notice }: Refused) => its === store && notice.act?.do === "add";
  const refused = useTelling().refused.filter(isOwn);
  useToldHere(refused);
  const real = (key: string | undefined) => (shown.lists.some((list) => list.key === key) ? key : undefined);
  // What the board is filtered by is what the new one is, so that it stays in sight.
  const who = only("assignee");
  /** Those that are there: one that was refused is not, and one that was taken back has ended. */
  const onBoard = (ids: string[] = []) => ids.flatMap((id) => shown.byId.get(store.now(id)) ?? []).filter((one) => !isOff(one));
  const [choice, setChoice] = useState((): Choice => {
    const was = chosen<Choice>(`${team} new`);
    // Another roadmap item, or another list that was pointed at, begins another row.
    const goesOn = under ? !was.kind && store.now(was.above ?? "") === under : given ? was.list === given : !asRoadmap || !!was.kind;
    const kept = title?.trim() || description?.trim() ? was : {};
    return {
      list: real(given) ?? real(kept.list) ?? real(usually?.list) ?? real(only("list")) ?? first.key,
      assignee: kept.assignee ?? (who && who !== NOBODY ? personNow(shown, who) : ""),
      tags: kept.tags ?? only("tag") ?? "",
      above: under ?? kept.above ?? (only("roadmap") !== NONE ? (only("roadmap") ?? "") : ""),
      onto: kept.onto,
      kind: asRoadmap || (!under && (kept.kind ?? usually?.kind ?? false)),
      // Under a roadmap item there are several more often than one.
      more: under !== undefined || (goesOn && !!kept.more),
      added: (goesOn && kept.added) || [],
    };
  });
  // What was chosen for one that was refused is back with its texts, unless something else was chosen since.
  const heard = useRef(new Set(refused.map(({ key }) => key)));
  const sent = useRef<Choice>(undefined);
  useEffect(() => {
    for (const { key, kept } of refused) {
      if (heard.current.has(key)) continue;
      heard.current.add(key);
      if (!kept) continue;
      if (choice === sent.current) setChoice({ ...choice, ...chosen<Choice>(`${team} new`) });
      else keepIt(choice);
    }
  });
  const { tags, kind } = choice;
  // Somebody can take away what was chosen before this is sent.
  const list = real(choice.list) ?? first.key;
  const person = personNow(shown, choice.assignee);
  const assignee = reached(shown, person)?.id ?? "";
  const above = shown.roadmap.includes(store.now(choice.above)) ? store.now(choice.above) : "";
  const boards = useBoards().filter(takesNew);
  const usual = usualOf(boards);
  // One that was chosen may take nothing any more. That it stays here is kept whatever becomes of the boards.
  const onto = choice.onto === "" ? undefined : (boards.find(({ id }) => id === choice.onto) ?? usual);
  // What is chosen is kept with the texts.
  const keepIt = (choice: Choice) => choose(`${team} new`, { ...choice, above: store.now(choice.above), added: choice.added.map(store.now) });
  const set = (change: Partial<Choice>) => {
    setChoice({ ...choice, ...change });
    keepIt({ ...choice, ...change });
  };
  const write = (to: (text: string) => void) => (text: string) => {
    keepIt(choice);
    to(text);
  };
  const added = onBoard(choice.added);
  const box = useRef<HTMLTextAreaElement>(null);
  const leave = () => {
    // With nothing written in it, whoever leaves it is done: the next one begins anew.
    if (!title?.trim() && !description?.trim()) {
      setTitle(undefined);
      setDescription(undefined);
      choose(`${team} new`, undefined);
    }
    close();
  };
  const all = tags.split(",").map(oneLine).filter(Boolean);
  const add = (event?: FormEvent) => {
    event?.preventDefault();
    const name = oneLine(title ?? "");
    if (!name) return;
    const named: ActOn<"add"> = { do: "add", title: name, ...(!kind && { list }) };
    if (description?.trim()) named.description = description.trim();
    if (assignee) named.assignee = { person_id: assignee };
    if (all.length > 0) named.tags = all;
    if (kind) named.kind = "roadmap";
    else if (above) named.roadmap = above;
    if (!kind && choice.onto === "") named.onto = null;
    // Where nobody chose, the team's switch says it, and nothing is written of it.
    else if (!kind && onto && onto.id === choice.onto) named.onto = { id: onto.id, name: onto.name };
    const id = act(named, { draft: serves });
    if (id && serves) act({ do: "in-project", id, project: ofProject(onProject(serves)!.project) });
    if (id && serves) act({ do: "serves", id, add: [serves], remove: [] });
    setTitle(undefined);
    setDescription(undefined);
    // Its texts are sent again with this one. What else was written on it is nowhere but there.
    for (const { key, kept, written } of refused) if (kept && written.length === 0) read.refused(key);
    if (!choice.more) {
      choose(`${team} new`, undefined);
      return close();
    }
    sent.current = { ...choice, added: [...added.map(({ id }) => id), ...(id ? [id] : [])] };
    setChoice(sent.current);
    keepIt(sent.current);
    box.current?.focus();
  };
  const { name: listed } = shown.lists.find(({ key }) => key === list)!;
  const above_ = above ? shown.byId.get(above) : undefined;
  const [picks, setPicks] = useState<{ is: Many | "onto"; at: At }>();
  const picker = (is: Many) => (event: React.MouseEvent) => setPicks({ is, at: atOf(event) });
  const done = () => setPicks(undefined);
  const who_ = shown.people.find(({ id }) => id === assignee)?.name;
  return (
    <Dialog label={kind ? "Add a roadmap item" : "Add a work item"} close={leave} send={add} tells={isOwn} wide>
      <form className="composer" onSubmit={add}>
        <header>
          <span className="either" role="group" aria-label="What it is">
            <button type="button" aria-pressed={!kind} onClick={() => set({ kind: false })}>Work item</button>
            <button type="button" aria-pressed={kind} onClick={() => set({ kind: true })}>Roadmap item</button>
          </span>
          <span className="space" />
          <button type="button" className="quiet-act" aria-label="Keep for later" title="Close this: what you wrote is kept" onClick={leave}><Icon is="close" /></button>
        </header>
        {refused.map(({ key, notice, kept, written }) => (
          <div key={key} className="refused" role="alert">
            <div>
              <p><b>“{(notice.act as ActOn<"add">).title}” was not added.</b> {notice.text} {kept && oneLine(title ?? "") === (notice.act as ActOn<"add">).title && "What you wrote is here again."}</p>
              {written.length > 0 && <p>{kept ? "This was written on it since." : "You were writing the next one already, so this is what you wrote."} Copy it before you put this away.</p>}
              {written.map((text, at) => <pre key={at} tabIndex={0}>{text}</pre>)}
            </div>
            <button type="button" className="quiet-act" aria-label="I have read this" title="I have read this" onClick={() => (read.refused(key), box.current?.focus())}><Icon is="close" /></button>
          </div>
        ))}
        <Grows autoFocus required box={box} className="title" aria-label="Title" placeholder={kind ? "What is the goal?" : "What is to be done?"} maxLength={shown.limits.title} value={title ?? ""} set={write((text) => setTitle(text.replace(/\n/g, " ")))} />
        <Grows rows={4} aria-label="Description" placeholder="Add a description…" maxLength={shown.limits.description} value={description ?? ""} set={write(setDescription)} />
        <div className="chips">
          {!kind && <Chip name="List" open={picker("list")}><ListMark shown={shown} list={list} />{listed}</Chip>}
          <Chip name="Assigned to" open={picker("assignee")} none={!who_}><Face name={who_} id={assignee} />{called(shown, who_) ?? "Nobody"}</Chip>
          <Chip name="Tags" open={picker("tag")} none={all.length === 0}>{all.length > 0 ? all.map((tag) => <Tag key={tag} tag={tag} />) : <><Icon is="tag" />Tags</>}</Chip>
          {!kind && <Chip name="Under the roadmap item" open={picker("roadmap")} none={!above_}><Icon is="goal" /><span className="cut">{above_ ? `${numbered(above_)} ${above_.title}` : "Roadmap item"}</span></Chip>}
          {!kind && boards.length > 0 && <Chip name={toolHere(boards)} open={(event) => setPicks({ is: "onto", at: atOf(event) })} none={!onto}><Icon is={onto ? "board" : "home"} /><span className="cut">{onto ? thereToo(onto) : "Only here"}</span></Chip>}
        </div>
        {!kind && onto && <p className="quiet small who-reads" role="status">{readBy(onto, list)}</p>}
        <footer>
          <span className="quiet small" role="status">
            {added.length > 0 ? `Added “${added.at(-1)!.title}”${added.length > 1 ? `, ${added.length} so far` : ""}.` : kind ? "A roadmap item is a goal with work items under it." : "What you write is kept until you add it."}
          </span>
          <label className="switch-row"><span>Add another after it</span><input type="checkbox" role="switch" checked={choice.more} onChange={({ target }) => set({ more: target.checked })}
              // Enter would add it, as in every form.
              onKeyDown={(event) => event.key === "Enter" && !isSend(event) && (event.preventDefault(), set({ more: !choice.more }))} /></label>
          <button type="submit" className="first">{kind ? "Add the roadmap item" : "Add the work item"} <Keys keys="mod+Enter" /></button>
        </footer>
      </form>
      {picks?.is === "list" && <Pick label="List" hint="Which list?" at={picks.at} close={done} digits options={options.list} chosen={list} pick={(list) => set({ list })} />}
      {picks?.is === "assignee" && (
        <Pick label="Assigned to" hint="Assign to…" at={picks.at} close={done} digits options={[...options.assignee, { key: "", name: "Nobody", mark: <Face name={undefined} /> }]} chosen={assignee} pick={(assignee) => set({ assignee })} />
      )}
      {picks?.is === "roadmap" && (
        <Pick label="Under the roadmap item" hint="Put under…" at={picks.at} close={done} options={[...options.roadmap, { key: "", name: "None" }]} chosen={above} pick={(above) => set({ above })} />
      )}
      {picks?.is === "onto" && <PickBoard label="Where it goes" list={list} at={picks.at} close={done} chosen={onto?.id ?? ""} pick={(board) => set({ onto: board?.id ?? "" })} />}
      {picks?.is === "tag" && <PickSome label="Tags" hint="Tags…" at={picks.at} close={done} options={options.tag} chosen={all} make={newTag(options.tag, shown.limits.tag)} pick={(tags) => set({ tags: tags.join(", ") })} />}
    </Dialog>
  );
}

function Chip({ name, open, none, children }: { name: string; open: (event: React.MouseEvent) => void; none?: boolean; children: React.ReactNode }) {
  return <button type="button" className={none ? "chip none" : "chip"} aria-haspopup="dialog" onClick={open}><span className="said">{name}: </span>{children}</button>;
}

/** Words that no tag has yet are a new one. */
const newTag = (had: Option[], most: number) => (words: string): Option | undefined => {
  const tag = oneLine(words).replaceAll(",", "").slice(0, most);
  return tag && !had.some(({ key }) => key.toLowerCase() === tag.toLowerCase()) ? { key: tag, name: tag, mark: <Icon is="add" />, hint: "new tag" } : undefined;
};

// Two texts

type Theirs = Partial<Record<(typeof TEXTS)[number], string>> & { updated_at?: string; history?: { what: string; by?: string; by_id?: string; theirs?: Event["theirs"] }[] };

/** The texts of a work item, a project or a requirement as the board has them this moment. */
async function theirsOf(team_ref: string, id: string): Promise<Theirs> {
  const { project, requirement } = onProject(id) ?? {};
  if (requirement) {
    const { requirement: one } = await ask("requirement", { team_ref, id: requirement });
    return { title: one.title.text, description: one.text.text };
  }
  if (!project) return (await ask("item", { team_ref, id })).item;
  const { project: one } = await ask("project", { team_ref, id: project });
  return { title: one.name, description: one.text?.text ?? "", out_of_scope: one.out_of_scope?.text ?? "" };
}

/** Somebody else changed a text while this person wrote theirs: both are here, and nothing is lost whichever is chosen. */
export function Conflict({ edit, draft, close: closed }: { edit: ActOn<"edit">; draft: string; close: () => void }) {
  const { act, store } = useTeam();
  const shown = useShown();
  const whole = useSyncExternalStore(store.subscribe, () => store.whole(edit.id));
  // Read again: what this tab has may be older than what the act was refused for.
  const [theirs, setTheirs] = useState<Theirs>();
  const [failed, setFailed] = useState<string>();
  useEffect(() => {
    theirsOf(store.team_ref, edit.id).then(setTheirs, (error) => setFailed(sentence(error)));
  }, [edit, store]);
  const fields = TEXTS.filter((field) => edit[field]);
  const [title, setTitle] = useDraft(`${draft} title`);
  const [description, setDescription] = useDraft(`${draft} description`);
  const [scope, setScope] = useDraft(`${draft} out_of_scope`);
  // Without a draft it is what was sent, and never an empty text.
  const mine = { title: title ?? edit.title?.is ?? "", description: description ?? edit.description?.is ?? "", out_of_scope: scope ?? edit.out_of_scope?.is ?? "" };
  const setMine = { title: setTitle, description: setDescription, out_of_scope: setScope };
  const close = () => {
    closed();
    for (const field of TEXTS) setMine[field](undefined);
  };
  // They may change it again while this is open.
  const now: Theirs | undefined = whole && theirs?.updated_at && whole.updated_at > theirs.updated_at ? whole : theirs;
  const last = now?.history?.findLast(({ what }) => /retitled|description changed/.test(what));
  const { requirement, project } = onProject(edit.id) ?? {};
  const item = store.shown!.byId.get(edit.id);
  const number = item ? numbered(item) : "";
  const name = requirement ? `the requirement “${store.textOf(edit.id, "title") ?? ""}”` : project ? `the project ${store.textOf(edit.id, "title") ?? ""}` : `work item ${number}`;
  // One that is said to be true meanwhile asks what is another in it, as its own page does.
  const isAsked = !!requirement && store.isHeld(edit.id) && !edit.wording && !edit.demand;
  const use = (how?: "wording" | "demand") => () => {
    if (!now) return;
    const next: ActOn<"edit"> = { do: "edit", id: edit.id, ...(edit.wording && { wording: true }), ...(edit.demand && { demand: true }), ...(how && { [how]: true }) };
    for (const field of fields) {
      const [was, is] = [now[field] ?? "", field === "title" ? oneLine(mine.title) : mine[field].trim()];
      if (was !== is) next[field] = { was, is };
    }
    close();
    if (TEXTS.some((field) => next[field])) act(next satisfies Act);
  };
  const cancel = useRef<HTMLButtonElement>(null);
  return (
    // Escape does nothing here, because what this person wrote is nowhere else any more.
    <Dialog label={`Two texts for ${project ? name : number}`} close={() => cancel.current?.focus()} wide>
      <h2>Two texts for {name}</h2>
      <p>{(last?.by && signed(shown, last.by, last.by_id, undefined, last.theirs)) || "Somebody"} changed it while you wrote, and yours is not saved. You can change yours here before you use it.</p>
      {failed && <p role="alert">{failed}</p>}
      {fields.map((field) => (
        <div key={field} className="two">
          <section>
            <h3>{field === "out_of_scope" ? "What it is not to do," : `The ${project && field === "description" ? "text" : field}`} on the board</h3>
            <pre tabIndex={0} data-theirs={field}>{now ? now[field] || "(empty)" : "Reading it…"}</pre>
          </section>
          <label><h3>Yours</h3><Grows data-mine={field} value={mine[field]} set={setMine[field]} /></label>
        </div>
      ))}
      <div className="acts">
        <button type="button" className="first" disabled={!now} onClick={use(isAsked ? "wording" : undefined)}>Use mine{isAsked && ": the same, in other words"}</button>
        {isAsked && <button type="button" disabled={!now} onClick={use("demand")}>Use mine: it asks for something else</button>}
        <button type="button" ref={cancel} onClick={close}>Keep what is on the board</button>
      </div>
    </Dialog>
  );
}

