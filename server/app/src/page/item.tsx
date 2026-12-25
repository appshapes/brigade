// One work item, beside the page it was opened from.

import { useEffect, useId, useMemo, useRef, useState, type Dispatch, type FormEvent, type MouseEvent, type ReactNode, type SetStateAction } from "react";
import type { Comment, Event, Item, ItemWhole } from "../shapes.ts";
import { above, countsOf, hasEnded, inWords, isByItsList, isLost, isWork, waitsOf } from "../core/view.ts";
import { useCommands } from "./commands.tsx";
import { atOf, isSend } from "./dialog.tsx";
import { useDraft } from "./drafts.ts";
import { Grows } from "./grows.tsx";
import { Icon } from "./icons.tsx";
import { called, Face, ItemMark, ListMark, listName, numbered, standing, standWord, Tag, waitName, waitWords, whereWord } from "./looks.tsx";
import { IsKept, Text, type At } from "./text.tsx";
import { Marks } from "./marks.tsx";
import { useShown, useTeam, useWhole, When } from "./team.tsx";
import { useOpenItem, useUi, useWhere, type ChangeOf } from "./ui.tsx";

export function Beside() {
  const { item: asked } = useWhere();
  const { store } = useTeam();
  const shown = useShown();
  const open = useOpenItem();
  const id = store.now(asked!);
  // A work item that was opened before the server had named it has its own address by now.
  useEffect(() => {
    if (id !== asked) open.go(id, { replace: true });
  }, [id, asked, open]);
  const item = shown.byId.get(id);
  // A new work item gets its id while it is open: what is being written on it stays, and so does the focus.
  const first = useRef(id);
  if (store.now(first.current) !== id) first.current = id;
  const key = first.current;
  const panel = useRef<HTMLElement>(null);
  const ui = useUi();
  const writing = ui.writing?.id === id;
  useEffect(() => {
    if (!writing) panel.current?.focus({ preventScroll: true });
    panel.current?.querySelector(".body")?.scrollTo(0, 0);
    // The focus comes here when another work item is opened, and at no other time.
  }, [key]);
  return (
    <aside
      ref={panel}
      className="beside"
      tabIndex={-1}
      aria-label={item ? `${item.kind ? "Roadmap item" : "Work item"} ${numbered(item)}: ${item.title}` : "Work item"}
    >
      {item ? <Whole key={key} draft={`${store.team_ref} ${id}`} item={item} /> : (
        <div className="body">
          <h1>The board has no such work item</h1>
          <p>The address may be another team's, or cut short.</p>
          <button type="button" onClick={() => open.go(undefined)}>Back</button>
        </div>
      )}
    </aside>
  );
}

function Whole({ item, draft }: { item: Item; draft: string }) {
  const whole = useWhole(item.id);
  const shown = useShown();
  const { act } = useTeam();
  const ui = useUi();
  const open = useOpenItem();
  // The text that somebody has the cursor in, if any.
  const [at, setAt] = useState<At>();
  const comment = useRef<HTMLTextAreaElement>(null);
  const writing = ui.writing?.id === item.id ? ui.writing.what : undefined;
  useEffect(() => {
    if (!writing) return;
    if (writing === "edit") setAt({ field: "title" });
    else comment.current?.focus();
    ui.write(undefined);
  }, [writing, ui]);
  const roadmap = above(shown, item);
  const ended = hasEnded(item) || (isByItsList(item) && item.stands === "done");
  const waits = waitWords(shown, item);
  const change = (is: ChangeOf) => (event: MouseEvent) => ui.setOver({ is, id: item.id, at: atOf(event) });
  return (
    <>
      <header>
        <span className="number">
          {item.kind ? "Roadmap item " : ""}{numbered(item)}
          {item.former_numbers && <span className="quiet"> was {item.former_numbers.join(", ")}</span>}
        </span>
        {standWord(item) && <span className="state">{standWord(item)}</span>}
        {ended ? (
          <button type="button" className="plain" onClick={() => act({ do: "state", id: item.id, is: "open" })}><Icon is="back" />Reopen</button>
        ) : (
          <button type="button" className="plain" aria-haspopup="dialog" onClick={change("end")}><Icon is="check" />{item.kind ? "Close it" : "Close work item"}</button>
        )}
        {/* After the button, which so never moves when the words change. */}
        <IsKept id={item.id} />
        <span className="space" />
        <Beyond />
        <button type="button" className="quiet-act" aria-label="Hide this panel" title="Hide this panel (Esc)" onClick={() => open.go(undefined)}><Icon is="hide" /></button>
      </header>
      <div className="body">
        <Text id={item.id} field="title" text={item.title} at={at} setAt={setAt}>{(title) => <h1>{title}</h1>}</Text>
        <dl>
          <Fact name="Stands" none={!item.kind && isWork(item)} change={change("state")}>{standing(shown, item)}</Fact>
          {!item.kind && <Fact name="List" change={change("move")}><ListMark shown={shown} list={item.list} />{listName(shown, item.list)}</Fact>}
          <Fact name="Assigned to" change={change("assign")}><Face name={item.assignee} />{called(shown, item.assignee) ?? "Nobody"}</Fact>
          <Fact name="Tags" none={item.tags.length === 0} change={change("tag")}>{item.tags.length > 0 ? item.tags.map((tag) => <Tag key={tag} tag={tag} />) : "None"}</Fact>
          {!item.kind && <Fact name="Roadmap item" none={!roadmap} change={change("put")}>{roadmap ? `${roadmap.number} ${roadmap.title}` : "None"}</Fact>}
          {!ended && item.stands !== "done" && <Fact name="Waits on" none={!waits} change={change("waits")}>{waits ?? "Nothing"}</Fact>}
        </dl>
        <Waiting item={item} />
        <Description id={item.id} whole={whole} at={at} setAt={setAt} />
        {item.kind && <Carried item={item} />}
        <Said item={item} whole={whole} />
        <Write id={item.id} draft={draft} box={comment} />
      </div>
    </>
  );
}

/** The one before and the next, as `k` and `j` go to them. */
function Beyond() {
  const commands = useCommands();
  const run = (key: string) => () => commands().find(({ keys }) => keys === key)?.run();
  const all = commands();
  const can = (key: string) => all.some(({ keys }) => keys === key);
  return (
    <>
      <button type="button" className="quiet-act" aria-label="The one before" title="The one before (K)" disabled={!can("k")} onClick={run("k")}><Icon is="up" /></button>
      <button type="button" className="quiet-act" aria-label="The next one" title="The next one (J)" disabled={!can("j")} onClick={run("j")}><Icon is="down" /></button>
    </>
  );
}

/** The focus goes to what a button changed, when the button goes with the question it answered. */
const toFact = (event: MouseEvent, name: string): void =>
  event.currentTarget.closest(".body")?.querySelector<HTMLElement>(`[data-fact="${name}"] button`)?.focus();

function Fact({ name, none, change, children }: { name: string; none?: boolean; change: (event: MouseEvent) => void; children: ReactNode }) {
  return (
    <div className={none ? "none" : undefined} data-fact={name}>
      <dt>{name}</dt>
      <dd><button type="button" className="plain" aria-haspopup="dialog" onClick={change}><span className="said">{name}: </span>{children}</button></dd>
    </div>
  );
}

function Description({ id, whole, at, setAt }: { id: string; whole: ItemWhole | null | undefined; at: At | undefined; setAt: Dispatch<SetStateAction<At | undefined>> }) {
  if (whole === undefined) return <p className="quiet" role="status">Reading the rest…</p>;
  if (whole === null) return <p role="alert">The rest of this work item could not be read. Open it again.</p>;
  return (
    <section className="description" aria-label="Description">
      <Text id={id} field="description" text={whole.description ?? ""} at={at} setAt={setAt}>
        {(text) => (text ? <Marks text={text} level={2} /> : <p className="quiet">No description.</p>)}
      </Text>
    </section>
  );
}

/** What it waits on and what waits on it, each a step away; and the question that is left where what it waits on will not come. */
function Waiting({ item }: { item: Item }) {
  const shown = useShown();
  const { act } = useTeam();
  const ui = useUi();
  const waits = waitsOf(shown, item);
  const lost = waits.filter((wait) => isLost(shown, wait));
  const on = waits.flatMap((wait) => ("item" in wait && !lost.includes(wait) ? shown.byId.get(wait.item) ?? [] : []));
  const by = useMemo(() => shown.items.filter((one) => waitsOf(shown, one).some((wait) => "item" in wait && wait.item === item.id)), [shown, item.id]);
  return (
    <>
      {lost.map((wait) => (
        <div key={waitName(shown, wait)} className="lost" role="note">
          <p><b>{waitName(shown, wait)}</b> {"item" in wait && shown.byId.get(wait.item)?.stands === "dropped" ? "was dropped" : "ended, and nobody said how"}. Is it still needed here?</p>
          <button type="button" onClick={(event) => (toFact(event, "Waits on"), act({ do: "waits", id: item.id, on: (item.waits_on ?? []).filter((one) => one !== wait) }))}>No, take it off</button>
          <button type="button" className="plain" aria-haspopup="dialog" onClick={(event) => { const at = atOf(event); toFact(event, "Waits on"); ui.setOver({ is: "waits", id: item.id, instead: wait, at }); }}>Yes, wait on something else</button>
        </div>
      ))}
      {on.length > 0 && <Short name="Waits on" items={on} />}
      {by.length > 0 && <Short name="What waits on this" items={by} />}
    </>
  );
}

function Short({ name, count, items, children }: { name: string; count?: string; items: Item[]; children?: ReactNode }) {
  const shown = useShown();
  const open = useOpenItem();
  const id = useId();
  return (
    <section aria-labelledby={id}>
      <div className="head"><h2 id={id}>{name} {count && <span className="quiet">{count}</span>}</h2>{children}</div>
      <ul className="short">
        {items.map((one) => (
          <li key={one.id}>
            <a href={open.address(one.id)} data-id={one.id} className={hasEnded(one) ? "ended" : undefined} onClick={(event) => open.click(event, one.id)}>
              <ItemMark shown={shown} item={one} /><span className="number">{numbered(one)}</span> <span className="title">{one.title}</span>
              {standWord(one) ? <span className="quiet small how">{standWord(one)}</span> : <span className="said">, {whereWord(shown, one)}</span>}
            </a>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The work items under a roadmap item: those on the lists, then what is put off, then what is over. */
function Carried({ item }: { item: Item }) {
  const shown = useShown();
  const ui = useUi();
  const under = useMemo(() => {
    const all = shown.items.filter((one) => above(shown, one)?.id === item.id).reverse();
    return (["lists", "later", "ended", "done", "dropped"] as const).flatMap((stands) => all.filter((one) => one.stands === stands));
  }, [shown, item.id]);
  return (
    <Short name="Under it" count={under.length > 0 ? inWords(countsOf(under)) : "nothing yet"} items={under}>
      {!hasEnded(item) && <button type="button" className="quiet-act" aria-label="Add a work item under it" title="Add a work item under it (Shift+C)" onClick={() => ui.setOver({ is: "add", under: item.id })}><Icon is="add" /></button>}
    </Short>
  );
}

type Said_ = { comment: Comment; event?: undefined } | { event: Event; comment?: undefined };
/** A comment, or what happened between two of them. */
type Part = { comment: Comment; events?: undefined } | { events: Event[]; comment?: undefined };
/** This many changes in a row are all shown. Of more, the last one is, so that what people wrote stands near what they write. */
const IN_A_ROW = 2;

/** The comments, with what else happened between them. */
function Said({ item, whole }: { item: Item; whole: ItemWhole | null | undefined }) {
  const shown = useShown();
  const [everything, setEverything] = useState(false);
  const all = useMemo(() => {
    if (!whole) return [];
    const comments = whole.comments.map((comment): Said_ => ({ comment }));
    // A comment is there itself, so the history need not say that there was one.
    const events = whole.history.flatMap((event): Said_[] => {
      const what = event.what.split("; ").filter((what) => what !== "commented").join("; ");
      return what ? [{ event: { ...event, what } }] : [];
    });
    const at = ({ comment, event }: Said_) => (comment ?? event)!.at;
    return [...events, ...comments].sort((a, b) => (at(a) < at(b) ? -1 : at(a) > at(b) ? 1 : 0));
  }, [whole]);
  const parts = useMemo(() => {
    const parts: Part[] = [];
    for (const { comment, event } of all) {
      const last = parts.at(-1);
      if (comment) parts.push({ comment });
      else if (last?.events) last.events.push(event);
      else parts.push({ events: [event] });
    }
    return parts;
  }, [all]);
  const short = !everything && parts.length > 40;
  const seen = short ? parts.slice(-30) : parts;
  const before = parts.slice(0, parts.length - seen.length).reduce((sum, { events }) => sum + (events?.length ?? 1), 0);
  const byOf = ({ by, session }: Comment | Event) => <><b>{called(shown, by) ?? "Somebody"}</b>{session && <span className="quiet"> in {session}</span>}</>;
  return (
    <section aria-labelledby="said">
      <h2 id="said">Comments and history <span className="quiet">{item.comments}</span></h2>
      {short && <button type="button" onClick={() => setEverything(true)}>Show the {before} before these</button>}
      <ol className="story">
        {seen.map(({ comment, events }, at) => comment ? (
          <li key={parts.length - seen.length + at} className="comment">
            <p className="by"><Face name={comment.by} />{byOf(comment)} <span className="quiet"><When at={comment.at} /></span></p>
            <Marks text={comment.text} level={3} />
          </li>
        ) : <Changes key={parts.length - seen.length + at} events={events} byOf={byOf} />)}
      </ol>
    </section>
  );
}

/** What happened between two comments: all of it, or the last with a word of how many came before. */
function Changes({ events, byOf }: { events: Event[]; byOf: (event: Event) => ReactNode }) {
  const [wide, setWide] = useState(false);
  const folds = events.length > IN_A_ROW;
  const more = events.length - 1;
  return (
    <>
      {folds && (
        <li className="event">
          <button type="button" className="plain" aria-expanded={wide} onClick={() => setWide(!wide)}><Icon is="next" />{wide ? "Fold these changes" : `${more} changes before this one`}</button>
          {!wide && <span className="quiet"> the first <When at={events[0]!.at} /></span>}
        </li>
      )}
      {(folds && !wide ? events.slice(-1) : events).map((event, at) => (
        <li key={at} className="event">{byOf(event)}: {event.what} <span className="quiet"><When at={event.at} /></span></li>
      ))}
    </>
  );
}

function Write({ id, draft, box }: { id: string; draft: string; box: React.RefObject<HTMLTextAreaElement | null> }) {
  const { act } = useTeam();
  const { limits } = useShown();
  const [text, setText] = useDraft(`${draft} comment`);
  const send = (event?: FormEvent) => {
    event?.preventDefault();
    if (!text?.trim()) return;
    act({ do: "comment", id, text: text.trim() });
    setText(undefined);
  };
  return (
    <form
      className="write"
      onSubmit={send}
      onKeyDown={(event) => {
        if (isSend(event)) send(event);
        else if (event.key === "Escape") {
          event.preventDefault();
          (event.target as HTMLElement).closest<HTMLElement>(".beside")?.focus();
        }
      }}
    >
      <label><span className="said">Comment</span><Grows box={box} rows={2} placeholder="Comment" maxLength={limits.comment} value={text ?? ""} set={setText} /></label>
      <button type="submit" disabled={!text?.trim()}>Comment</button>
    </form>
  );
}
