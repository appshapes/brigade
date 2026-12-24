// One work item, beside the page it was opened from.

import { useEffect, useMemo, useRef, useState, type FormEvent, type MouseEvent, type ReactNode } from "react";
import type { Comment, Event, Item, ItemWhole } from "../shapes.ts";
import { oneLine, type ActOn } from "../core/acts.ts";
import { above, isFinished } from "../core/view.ts";
import { Keys, useCommands } from "./commands.tsx";
import { atOf, isMac, isSend } from "./dialog.tsx";
import { hasDraft, useDraft } from "./drafts.ts";
import { Icon } from "./icons.tsx";
import { called, Face, ListMark, listName, numbered, Tag } from "./looks.tsx";
import { Marks } from "./marks.tsx";
import { useShown, useTeam, useWhole, When } from "./team.tsx";
import { useOpenItem, useUi, useWhere } from "./ui.tsx";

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
  // Somebody who comes back to what they had begun goes on with it.
  const [editing, setEditing] = useState(() => hasDraft(`${draft} title`) || hasDraft(`${draft} description`));
  const comment = useRef<HTMLTextAreaElement>(null);
  const writing = ui.writing?.id === item.id ? ui.writing.what : undefined;
  useEffect(() => {
    if (!writing) return;
    // The description has to be there before it can be changed.
    if (writing === "edit" && !whole) return;
    if (writing === "edit") setEditing(true);
    else comment.current?.focus();
    ui.write(undefined);
  }, [writing, whole, ui]);
  const roadmap = above(shown, item);
  const change = (is: "move" | "assign" | "tag" | "put") => (event: MouseEvent) => ui.setOver({ is, id: item.id, at: atOf(event) });
  return (
    <>
      <header>
        <span className="number">
          {item.kind ? "Roadmap item " : ""}{numbered(item)}
          {item.former_numbers && <span className="quiet"> was {item.former_numbers.join(", ")}</span>}
        </span>
        {item.closed && <span className="state">Closed</span>}
        <button type="button" className="plain" onClick={() => act({ do: item.closed ? "reopen" : "close", id: item.id })}><Icon is={item.closed ? "back" : "check"} />{item.closed ? "Reopen" : "Close work item"}</button>
        <span className="space" />
        <Beyond />
        <button type="button" className="quiet-act" aria-label="Close this panel" title="Close this panel (Esc)" onClick={() => open.go(undefined)}><Icon is="close" /></button>
      </header>
      <div className="body">
        {editing && whole ? <Edit item={whole} draft={draft} end={() => setEditing(false)} /> : (
          <>
            <h1>{item.title}</h1>
            <dl>
              <Fact name="List" change={change("move")}><ListMark shown={shown} list={item.list} />{listName(shown, item.list)}</Fact>
              <Fact name="Assigned to" change={change("assign")}><Face name={item.assignee} />{called(shown, item.assignee) ?? "Nobody"}</Fact>
              <Fact name="Tags" none={item.tags.length === 0} change={change("tag")}>{item.tags.length > 0 ? item.tags.map((tag) => <Tag key={tag} tag={tag} />) : "None"}</Fact>
              {!item.kind && <Fact name="Roadmap item" none={!roadmap} change={change("put")}>{roadmap ? `${roadmap.number} ${roadmap.title}` : "None"}</Fact>}
            </dl>
            <Description whole={whole} edit={() => setEditing(true)} />
          </>
        )}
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

function Fact({ name, none, change, children }: { name: string; none?: boolean; change: (event: MouseEvent) => void; children: ReactNode }) {
  return (
    <div className={none ? "none" : undefined}>
      <dt>{name}</dt>
      <dd><button type="button" className="plain" aria-haspopup="dialog" onClick={change}><span className="said">{name}: </span>{children}</button></dd>
    </div>
  );
}

function Description({ whole, edit }: { whole: ItemWhole | null | undefined; edit: () => void }) {
  if (whole === undefined) return <p className="quiet" role="status">Reading the rest…</p>;
  if (whole === null) return <p role="alert">The rest of this work item could not be read. Open it again.</p>;
  return (
    <section className="description" aria-label="Description">
      {whole.description ? <Marks text={whole.description} level={2} /> : <p className="quiet">No description.</p>}
      <button type="button" onClick={edit}>Edit <Keys keys="e" /></button>
    </section>
  );
}

function Edit({ item, draft, end }: { item: ItemWhole; draft: string; end: () => void }) {
  const { act } = useTeam();
  const shown = useShown();
  // What was there when the writing began, or when a draft from before was: the server holds it against what it has.
  const [was] = useState({ title: item.title, description: item.description ?? "" });
  const [title, setTitle, titleOf] = useDraft(`${draft} title`, was.title);
  const [description, setDescription, descriptionOf] = useDraft(`${draft} description`, was.description);
  const [now, then] = [title ?? was.title, description ?? was.description];
  const stop = () => {
    setTitle(undefined);
    setDescription(undefined);
    end();
  };
  const save = (event?: FormEvent) => {
    event?.preventDefault();
    const [is, text] = [oneLine(now), then.trim()];
    if (!is) return;
    const edit: ActOn<"edit"> = { do: "edit", id: item.id };
    if (is !== titleOf) edit.title = { was: titleOf, is };
    if (text !== descriptionOf) edit.description = { was: descriptionOf, is: text };
    if (edit.title || edit.description) act(edit);
    stop();
  };
  // What somebody else has changed meanwhile, and whether this person has changed the same.
  const changed = [
    { field: "title", others: item.title !== titleOf, mine: now !== titleOf },
    { field: "description", others: (item.description ?? "") !== descriptionOf, mine: then !== descriptionOf },
  ].filter(({ others }) => others);
  return (
    <form
      className="edit"
      onSubmit={save}
      onKeyDown={(event) => {
        if (isSend(event)) save(event);
        else if (event.key === "Escape") {
          event.preventDefault();
          // What was written is not thrown away by one key.
          if (now === titleOf && then === descriptionOf) stop();
        }
      }}
    >
      <label>Title<Grows autoFocus required maxLength={shown.limits.title} value={now} set={(text) => setTitle(text.replace(/\n/g, " "))} /></label>
      <label>Description<Grows maxLength={shown.limits.description} value={then} set={setDescription} rows={8} /></label>
      {changed.map(({ field, mine }) => (
        <p key={field} role="status" className="warn">
          Somebody has changed the {field} while you write. {mine ? "When you save, you see both and choose." : "You have not, so theirs stays."}
        </p>
      ))}
      <div className="acts">
        <button type="submit" className="first">Save</button>
        <button type="button" onClick={stop}>Cancel</button>
        <span className="quiet">{isMac ? "⌘" : "Ctrl"}+Enter saves. Markdown is read.</span>
      </div>
    </form>
  );
}

/** A box for text that is as high as what is in it. */
export function Grows({ value, set, box, ...rest }: { value: string; set: (text: string) => void; box?: React.RefObject<HTMLTextAreaElement | null> } & Omit<React.ComponentProps<"textarea">, "value" | "onChange" | "ref">) {
  const own = useRef<HTMLTextAreaElement>(null);
  const ref = box ?? own;
  useEffect(() => {
    // Who goes on with a text goes on at its end.
    if (rest.autoFocus) ref.current!.setSelectionRange(value.length, value.length);
  }, []);
  useEffect(() => {
    const element = ref.current!;
    element.style.height = "auto";
    element.style.height = `${element.scrollHeight + 2}px`;
  }, [value, ref]);
  return <textarea rows={1} {...rest} data-first={rest.autoFocus || undefined} ref={ref} value={value} onChange={({ target }) => set(target.value)} />;
}

/** The work items under a roadmap item, those that are not finished first. */
function Carried({ item }: { item: Item }) {
  const shown = useShown();
  const open = useOpenItem();
  const under = useMemo(() => shown.items.filter((one) => above(shown, one)?.id === item.id).reverse(), [shown, item.id]);
  const finished = under.filter((one) => isFinished(shown, one));
  const rest = under.filter((one) => !isFinished(shown, one));
  return (
    <section aria-labelledby="under">
      <h2 id="under">Under it <span className="quiet">{finished.length} of {under.length} finished</span></h2>
      <ul className="short">
        {[...rest, ...finished].map((one) => (
          <li key={one.id}>
            <a href={open.address(one.id)} data-id={one.id} onClick={(event) => open.click(event, one.id)}>
              <ListMark shown={shown} list={one.list} /><span className="number">{numbered(one)}</span> {one.title}
              <span className="said">, {one.closed ? "closed" : listName(shown, one.list)}</span>
            </a>
          </li>
        ))}
      </ul>
    </section>
  );
}

type Said_ = { comment: Comment; event?: undefined } | { event: Event; comment?: undefined };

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
  const short = !everything && all.length > 40;
  const seen = short ? all.slice(-30) : all;
  return (
    <section aria-labelledby="said">
      <h2 id="said">Comments and history <span className="quiet">{item.comments}</span></h2>
      {short && <button type="button" onClick={() => setEverything(true)}>Show the {all.length - seen.length} before these</button>}
      <ol className="story">
        {seen.map(({ comment, event }, at) => {
          const of = (comment ?? event)!;
          const by = <><b>{called(shown, of.by) ?? "Somebody"}</b>{of.session && <span className="quiet"> in {of.session}</span>}</>;
          return comment ? (
            <li key={at} className="comment">
              <p className="by"><Face name={comment.by} />{by} <span className="quiet"><When at={comment.at} /></span></p>
              <Marks text={comment.text} level={3} />
            </li>
          ) : (
            <li key={at} className="event">{by}: {event!.what} <span className="quiet"><When at={event!.at} /></span></li>
          );
        })}
      </ol>
    </section>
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
