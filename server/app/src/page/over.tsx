// What opens over the page: the command menu, what picks a value, a new work item, two texts that disagree, the keys.

import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import type { Act, Found, Item, ItemWhole } from "../shapes.ts";
import { ask, sentence } from "../core/ask.ts";
import { oneLine, type ActOn } from "../core/acts.ts";
import { hasWords, NOBODY, NONE, personNow, type Many } from "../core/view.ts";
import { Keys, type Command } from "./commands.tsx";
import { Dialog, isMac, isSend, Pick, PickSome, type Option } from "./dialog.tsx";
import { choose, chosen, useDraft } from "./drafts.ts";
import { Grows } from "./item.tsx";
import { Face, ListMark, numbered } from "./looks.tsx";
import type { Choice } from "./stores.ts";
import { useShown, useTeam, useWhole } from "./team.tsx";
import { useOpenItem, useSetView, useUi, useView, useWhere } from "./ui.tsx";

export function Over({ commands }: { commands: () => Command[] }) {
  const { over, setOver } = useUi();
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
      return <Filter by={over.by} close={close} />;
    default:
      return <Change what={over.is} id={over.id} close={close} />;
  }
}

// One value of a work item

function useOptions() {
  const shown = useShown();
  return useMemo(() => {
    const you = shown.people.find(({ id }) => id === shown.you);
    const people = [...(you ? [you] : []), ...shown.people.filter((person) => person !== you).sort((a, b) => a.name.localeCompare(b.name))];
    const tags = new Map<string, number>();
    for (const { tags: all } of shown.items) for (const tag of all) tags.set(tag, (tags.get(tag) ?? 0) + 1);
    return {
      list: shown.lists.map(({ key, name, hidden }): Option => ({ key, name, mark: <ListMark shown={shown} list={key} />, ...(hidden ? { hint: "hidden" } : {}) })),
      assignee: people.map(({ id, name }): Option => ({ key: id, name, mark: <Face name={name} />, ...(id === shown.you ? { also: "me", hint: "you" } : {}) })),
      tag: [...tags].sort((a, b) => b[1] - a[1]).map(([tag, count]): Option => ({ key: tag, name: tag, hint: count })),
      roadmap: shown.roadmap.flatMap((id) => shown.byId.get(id) ?? []).map((item): Option => ({ key: item.id, name: `${numbered(item)} ${item.title}` })),
    };
  }, [shown]);
}

function Change({ what, id: asked, close }: { what: "move" | "assign" | "tag" | "put"; id: string; close: () => void }) {
  const { act, store } = useTeam();
  const shown = useShown();
  const options = useOptions();
  const id = store.now(asked);
  const item = shown.byId.get(id);
  if (!item) return null;
  const name = numbered(item);
  const none = (name: string): Option => ({ key: NONE, name });
  switch (what) {
    case "move":
      return (
        <Pick label={`Move ${name} to a list`} close={close} options={options.list} chosen={item.list} pick={(list) => list !== item.list && act({ do: "move", id, list })} />
      );
    case "assign":
      return (
        <Pick
          label={`Assign ${name} to somebody`} close={close} options={[...options.assignee, none("Nobody")]} chosen={item.assignee_id ?? (item.assignee ? undefined : NONE)}
          pick={(key) => key !== (item.assignee_id ?? (item.assignee ? undefined : NONE)) && act({ do: "assign", id, to: key === NONE ? null : { person_id: key } })}
        />
      );
    case "put":
      return (
        <Pick
          label={`Put ${name} under a roadmap item`} close={close} options={[...options.roadmap, none("None")]} chosen={item.roadmap ?? NONE}
          pick={(key) => key !== (item.roadmap ?? NONE) && act({ do: "put", id, roadmap: key === NONE ? null : key })}
        />
      );
    case "tag":
      return (
        <PickSome
          label={`The tags of ${name}`} close={close} options={options.tag} chosen={item.tags}
          make={(words) => {
            const tag = oneLine(words).replaceAll(",", "").slice(0, shown.limits.tag);
            return tag && !options.tag.some(({ key }) => key.toLowerCase() === tag.toLowerCase()) ? { key: tag, name: tag, hint: "new tag" } : undefined;
          }}
          pick={(tags, before) => {
            const [add, remove] = [tags.filter((tag) => !before.includes(tag)), before.filter((tag) => !tags.includes(tag))];
            if (add.length + remove.length > 0) act({ do: "tag", id, add, remove });
          }}
        />
      );
  }
}

function Filter({ by, close }: { by: Many; close: () => void }) {
  const shown = useShown();
  const view = useView();
  const options = useOptions();
  const set = useSetView();
  const extra: Record<Many, Option[]> = {
    list: shown.past_lists.map(({ key, name }) => ({ key, name, hint: "not on the board any more" })),
    assignee: [{ key: NOBODY, name: "Nobody" }],
    tag: [],
    roadmap: [{ key: NONE, name: "None" }],
  };
  const label = { list: "Lists", assignee: "Assigned to", tag: "Tags", roadmap: "Under a roadmap item" }[by];
  const chosen = (view[by] ?? []).map((key) => (by === "assignee" ? personNow(shown, key) : key));
  return (
    <PickSome
      label={label} close={close} options={[...options[by], ...extra[by]]} chosen={chosen}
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
  const [all] = useState(commands);
  const [words, setWords] = useState("");
  const { found } = useSearch(words);
  const options = useMemo(() => {
    const run = items ? [] : all.map((command, at): Option => ({
      key: `do ${at}`, name: command.name, group: command.group, ...(command.keys ? { hint: <Keys keys={command.keys} /> } : {}),
    }));
    const asked = words.trim();
    if (!asked) return run;
    const hits = shown.items.filter((item) => hasWords(item, asked)).reverse();
    // A number means that work item before any other that has it in its title.
    hits.sort((a, b) => Number(b.number === Number(asked)) - Number(a.number === Number(asked)) || Number(a.closed) - Number(b.closed));
    // The words are held against the title here, and may be a number: they always fit what they found.
    return [...run, ...hits.slice(0, 20).map((item) => optionOf(item, "Work items", asked))];
  }, [items, all, words, shown]);
  const texts = useMemo(
    () => found.flatMap((hit): Option[] => {
      const item = shown.byId.get(hit.id);
      return item && hit.in !== "title" ? [{ ...optionOf(item, "In the texts"), hint: <Excerpt of={hit} /> }] : [];
    }),
    [found, shown],
  );
  return (
    <Pick
      label={items ? "Search by title, number or any text" : "What do you want to do?"} close={close} options={options} found={texts} words={setWords}
      none={words ? "Nothing has these words." : "Type a word or a number."}
      pick={(key) => (key.startsWith("do ") ? all[Number(key.slice(3))]!.run() : open.go(key))}
    />
  );
}

const optionOf = (item: Item, group: string, also = ""): Option => ({
  key: item.id, name: item.title, also, group, mark: <span className="number">{numbered(item)}</span>, ...(item.closed ? { hint: "closed" } : {}),
});

export function Excerpt({ of: { excerpt: [before, word, after] } }: { of: Found }) {
  return <span className="excerpt">{before}<mark>{word}</mark>{after}</span>;
}

/** What the server finds in every text, a moment after the last word was typed. */
export function useSearch(words: string): { found: Found[]; more: boolean; state: "done" | "asks" | { error: string } } {
  const { team } = useWhere();
  const [answer, setAnswer] = useState<{ words: string; found: Found[]; more: boolean; error?: string }>({ words: "", found: [], more: false });
  const asked = words.trim();
  useEffect(() => {
    if (!asked) return setAnswer({ words: "", found: [], more: false });
    const ended = new AbortController();
    const timer = setTimeout(async () => {
      try {
        const { found, more } = await ask("search", { team_ref: team, query: asked }, ended.signal);
        if (!ended.signal.aborted) setAnswer({ words: asked, found, more: more ?? false });
      } catch (error) {
        if (!ended.signal.aborted) setAnswer({ words: asked, found: [], more: false, error: sentence(error) });
      }
    }, 120);
    return () => {
      clearTimeout(timer);
      ended.abort();
    };
  }, [asked, team]);
  const state = answer.words !== asked ? "asks" : answer.error ? { error: answer.error } : "done";
  return { found: answer.found, more: answer.more, state };
}

function AllKeys({ commands, close }: { commands: () => Command[]; close: () => void }) {
  const [all] = useState(() => commands().filter(({ keys }) => keys));
  const groups = [...new Set(all.map(({ group }) => group))];
  const here = all.some(({ group }) => group === "This work item");
  return (
    <Dialog label="The keys" close={close} wide>
      <h2>The keys</h2>
      {!here && <p className="quiet">More keys work while a card has the focus or a work item is open.</p>}
      <div className="all-keys">
        {groups.map((group) => (
          <section key={group}>
            <h3>{group}</h3>
            <dl>
              {all.filter((one) => one.group === group).map(({ name, keys }) => (
                <div key={keys}><dt>{name}</dt><dd><Keys keys={keys!} /></dd></div>
              ))}
            </dl>
          </section>
        ))}
      </div>
      <p className="quiet">Arrows go from card to card. {isMac ? "⌘" : "Ctrl"}+Enter sends what you write.</p>
      <div className="acts"><button type="button" autoFocus onClick={close}>Back</button></div>
    </Dialog>
  );
}

// A new work item

function Add({ roadmap: asRoadmap = false, list: given, under, close }: { roadmap?: boolean; list?: string; under?: string; close: () => void }) {
  const { act, store } = useTeam();
  const shown = useShown();
  const view = useView();
  const { team } = useWhere();
  const [title, setTitle] = useDraft(`${team} new title`);
  const [description, setDescription] = useDraft(`${team} new description`);
  const first = shown.lists.find(({ hidden }) => !hidden) ?? shown.lists[0]!;
  const only = (by: Many) => (view[by]?.length === 1 ? view[by][0] : undefined);
  const real = (key: string | undefined) => (shown.lists.some((list) => list.key === key) ? key : undefined);
  // What the board is filtered by is what the new one is, so that it stays in sight.
  const who = only("assignee");
  const [choice, setChoice] = useState((): Choice => {
    const kept = title?.trim() || description?.trim() ? chosen<Choice>(`${team} new`) : {};
    return {
      list: real(given) ?? real(kept.list) ?? real(only("list")) ?? first.key,
      assignee: kept.assignee ?? (who && who !== NOBODY ? personNow(shown, who) : ""),
      tags: kept.tags ?? only("tag") ?? "",
      above: under ?? kept.above ?? (only("roadmap") !== NONE ? (only("roadmap") ?? "") : ""),
      kind: asRoadmap || (!under && (kept.kind ?? false)),
    };
  });
  const { tags, kind } = choice;
  // Somebody can take away what was chosen before this is sent.
  const list = real(choice.list) ?? first.key;
  const person = personNow(shown, choice.assignee);
  const assignee = shown.people.some(({ id }) => id === person) ? person : "";
  const above = shown.roadmap.includes(store.now(choice.above)) ? store.now(choice.above) : "";
  // What is chosen is kept with the texts.
  const set = (change: Partial<Choice>) => {
    setChoice({ ...choice, ...change });
    choose(`${team} new`, { ...choice, ...change });
  };
  const leave = () => {
    if (!title?.trim() && !description?.trim()) choose(`${team} new`, undefined);
    close();
  };
  const add = (event: FormEvent | React.KeyboardEvent) => {
    event.preventDefault();
    const name = oneLine(title ?? "");
    if (!name) return;
    const named: ActOn<"add"> = { do: "add", title: name, list };
    if (description?.trim()) named.description = description.trim();
    if (assignee) named.assignee = { person_id: assignee };
    const all = tags.split(",").map(oneLine).filter(Boolean);
    if (all.length > 0) named.tags = all;
    if (kind) named.kind = "roadmap";
    else if (above) named.roadmap = above;
    act(named);
    choose(`${team} new`, undefined);
    setTitle(undefined);
    setDescription(undefined);
    close();
  };
  return (
    <Dialog label={kind ? "Add a roadmap item" : "Add a work item"} close={leave} wide>
      <form className="edit" onSubmit={add} onKeyDown={(event) => isSend(event) && add(event)}>
        <h2>{kind ? "Add a roadmap item" : "Add a work item"}</h2>
        <label>Title<Grows autoFocus required maxLength={shown.limits.title} value={title ?? ""} set={(text) => setTitle(text.replace(/\n/g, " "))} /></label>
        <label>Description<Grows rows={5} maxLength={shown.limits.description} value={description ?? ""} set={setDescription} /></label>
        <div className="pairs">
          <label>List
            <select value={list} onChange={({ target }) => set({ list: target.value })}>
              {shown.lists.map(({ key, name }) => <option key={key} value={key}>{name}</option>)}
            </select>
          </label>
          <label>Assigned to
            <select value={assignee} onChange={({ target }) => set({ assignee: target.value })}>
              <option value="">Nobody</option>
              {shown.people.map(({ id, name }) => <option key={id} value={id}>{id === shown.you ? `${name} (you)` : name}</option>)}
            </select>
          </label>
          <label>Tags, with commas between<input type="text" value={tags} onChange={({ target }) => set({ tags: target.value })} /></label>
          {!kind && (
            <label>Under the roadmap item
              <select value={above} onChange={({ target }) => set({ above: target.value })}>
                <option value="">None</option>
                {shown.roadmap.flatMap((id) => shown.byId.get(id) ?? []).map((item) => <option key={item.id} value={item.id}>{numbered(item)} {item.title}</option>)}
              </select>
            </label>
          )}
        </div>
        <label className="check"><input type="checkbox" checked={kind} onChange={({ target }) => set({ kind: target.checked })} />It is a roadmap item: a goal with work items under it</label>
        <div className="acts">
          <button type="submit" className="first">Add</button>
          <button type="button" onClick={leave}>Keep for later</button>
          <span className="quiet">{isMac ? "⌘" : "Ctrl"}+Enter adds</span>
        </div>
      </form>
    </Dialog>
  );
}

// Two texts

/** Somebody else changed a text while this person wrote theirs: both are here, and nothing is lost whichever is chosen. */
export function Conflict({ edit, draft, close: closed }: { edit: ActOn<"edit">; draft: string; close: () => void }) {
  const whole = useWhole(edit.id);
  const { act, store } = useTeam();
  // Read again: what this tab has may be older than what the act was refused for.
  const [theirs, setTheirs] = useState<ItemWhole>();
  const [failed, setFailed] = useState<string>();
  useEffect(() => {
    ask("item", { team_ref: store.team_ref, id: edit.id }).then(({ item }) => setTheirs(item), (error) => setFailed(sentence(error)));
  }, [edit, store]);
  const fields = (["title", "description"] as const).filter((field) => edit[field]);
  const [title, setTitle] = useDraft(`${draft} title`);
  const [description, setDescription] = useDraft(`${draft} description`);
  // Without a draft it is what was sent, and never an empty text.
  const mine = { title: title ?? edit.title?.is ?? "", description: description ?? edit.description?.is ?? "" };
  const setMine = { title: setTitle, description: setDescription };
  const close = () => {
    closed();
    setTitle(undefined);
    setDescription(undefined);
  };
  // They may change it again while this is open.
  const now = whole && theirs && whole.updated_at > theirs.updated_at ? whole : theirs;
  const last = now?.history.findLast(({ what }) => /retitled|description changed/.test(what));
  const { number } = store.shown!.byId.get(edit.id) ?? { number: 0 };
  const use = () => {
    if (!now) return;
    const next: ActOn<"edit"> = { do: "edit", id: edit.id };
    for (const field of fields) {
      const [was, is] = [now[field] ?? "", field === "title" ? oneLine(mine.title) : mine.description.trim()];
      if (was !== is) next[field] = { was, is };
    }
    close();
    if (next.title || next.description) act(next satisfies Act);
  };
  const cancel = useRef<HTMLButtonElement>(null);
  return (
    // Escape does nothing here, because what this person wrote is nowhere else any more.
    <Dialog label={`Two texts for ${number}`} close={() => cancel.current?.focus()} wide>
      <h2>Two texts for work item {number}</h2>
      <p>{last?.by ?? "Somebody"} changed it while you wrote, and yours is not saved. You can change yours here before you use it.</p>
      {failed && <p role="alert">{failed}</p>}
      {fields.map((field) => (
        <div key={field} className="two">
          <section>
            <h3>The {field} on the board</h3>
            <pre tabIndex={0} data-theirs={field}>{now ? now[field] || "(empty)" : "Reading it…"}</pre>
          </section>
          <label><h3>Yours</h3><Grows data-mine={field} value={mine[field]} set={setMine[field]} /></label>
        </div>
      ))}
      <div className="acts">
        <button type="button" className="first" disabled={!now} onClick={use}>Use mine</button>
        <button type="button" ref={cancel} onClick={close}>Keep what is on the board</button>
      </div>
    </Dialog>
  );
}

