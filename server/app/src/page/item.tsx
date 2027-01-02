// One work item, beside the page it was opened from.

import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type Dispatch, type MouseEvent, type ReactNode, type SetStateAction } from "react";
import type { Item, ItemWhole } from "../shapes.ts";
import { commentAtMove, type AtMove } from "../core/ending.ts";
import { dayOf, labelOf, listed, releaseName } from "../core/project.ts";
import { above, canBeUrgent, countsOf, goesOutIn, hasEnded, inWords, isByItsList, isLost, isWork, partOf, urgentFirst, waitsOf } from "../core/view.ts";
import { TwoTexts } from "./beside.tsx";
import { useCommands } from "./commands.tsx";
import { AsksYou } from "./decision.tsx";
import { atOf } from "./dialog.tsx";
import { useFilesLeft } from "./files-come.tsx";
import { useFilesGo } from "./files-go.tsx";
import { Added, AlsoOnIt, LeftThere, LinksOf, MarkedThere, NotHere, OfCard, StaysOf, toolHere, useBoards, whetherItGoes } from "./elsewhere.tsx";
import { AddFile, DropHere, Files, FilesOf, useTakesFiles } from "./files.tsx";
import { Icon } from "./icons.tsx";
import { called, Face, ItemMark, ListMark, listName, numbered, standing, standWord, Tag, Title, Urgent, waitName, waitWords, whereWord } from "./looks.tsx";
import { Marks } from "./marks.tsx";
import { useProject } from "./project.tsx";
import { OneRelease } from "./release.tsx";
import { Sayings } from "./sayings.tsx";
import { Story, Write, type Sought } from "./story.tsx";
import { useShown, useTeam, useWhole } from "./team.tsx";
import { IsKept, Text, type At } from "./text.tsx";
import { useOpenItem, useUi, useWhere, type ChangeOf } from "./ui.tsx";
import { useTrial } from "./timeline.tsx";

export function Beside() {
  const { release } = useWhere();
  return release === undefined ? <BesideItem /> : <OneRelease id={release} />;
}

/** Where the work item stands alone it gets shorter when something is told below it: what has the focus, and was in sight, stays in sight. */
function staysInSight(panel: HTMLElement): () => void {
  let height = panel.clientHeight;
  const looks = new ResizeObserver(() => {
    const was = height;
    height = panel.clientHeight;
    const [body, one] = [panel.querySelector(".body"), document.activeElement];
    if (height >= was || !body || !one || one === body || !body.contains(one)) return;
    const [top, end] = [body.getBoundingClientRect().top, panel.getBoundingClientRect().bottom];
    const [its, all] = [one.getBoundingClientRect(), (one.closest("form") ?? one).getBoundingClientRect()];
    const ended = end + was - height;
    if (its.top >= ended || its.bottom <= top) return;
    // With what was in sight of its form, whose buttons are to be pressed next, and never so far that where it begins goes.
    const by = Math.min(all.bottom, ended) - end;
    // A field that begins above has the cursor about as far down as its text goes until there: a browser does not say where.
    const isLong = its.top <= top && one instanceof HTMLTextAreaElement;
    const from = isLong ? its.top + (its.height * one.selectionStart) / Math.max(1, one.value.length) - 40 : its.top;
    if (by > 0) body.scrollBy(0, Math.max(0, Math.min(by, from - top)));
  });
  looks.observe(panel);
  return () => looks.disconnect();
}

function BesideItem() {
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
  useEffect(() => staysInSight(panel.current!), []);
  const { isOver, takes } = useTakesFiles(item?.id);
  return (
    <aside
      ref={panel}
      className="beside"
      tabIndex={-1}
      aria-label={item ? `${item.kind ? "Roadmap item" : "Work item"} ${numbered(item)}: ${item.title}` : "Work item"}
      {...takes}
    >
      {isOver && item && <DropHere name={numbered(item)} />}
      {item ? <Whole key={key} draft={`${store.team_ref} ${id}`} item={item} /> : (
        <div className="body">
          <h1>The board has no such work item</h1>
          <p>The link may have lost its end on the way, or it leads to another team. Nothing is gone from this board.</p>
          <button type="button" onClick={() => open.go(undefined)}>To the board</button>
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
  // At once, and not after the page is drawn: the next key may be there already.
  useLayoutEffect(() => {
    // The question that asks them takes that up itself, once it is read.
    if (!writing || writing === "answer") return;
    if (writing === "edit") setAt({ field: "title" });
    else comment.current?.focus();
    ui.write(undefined);
  }, [writing, ui]);
  const roadmap = above(shown, item);
  const ended = hasEnded(item) || (isByItsList(item) && item.stands === "done");
  const waits = waitWords(shown, item);
  const boards = useBoards();
  const goes = whole && whetherItGoes(item, whole, boards);
  const change = (is: ChangeOf) => (event: MouseEvent) => ui.setOver({ is, id: item.id, at: atOf(event) });
  const atMove = useMemo(() => (whole ? commentAtMove(whole, shown) : undefined), [whole, shown]);
  const [sought, setSought] = useState<Sought>();
  const found = useCallback(() => setSought(undefined), []);
  // From Home somebody comes to the answer that they opened there.
  const { answer, seekAnswer } = ui;
  useEffect(() => {
    if (answer?.in !== `items/${item.id}`) return;
    // A work item that opens takes the focus after this, and what is sought goes on from there.
    queueMicrotask(() => setSought({ version: answer.version, from: document.activeElement }));
    seekAnswer(undefined);
  }, [answer, seekAnswer, item.id]);
  // And from the timeline to the entry that they pressed.
  const { entry, seekEntry } = ui;
  useEffect(() => {
    if (entry?.item !== item.id) return;
    queueMicrotask(() => setSought({ entry, from: document.activeElement }));
    seekEntry(undefined);
  }, [entry, seekEntry, item.id]);
  const filesLeft = useFilesLeft(whole);
  const filesGo = useFilesGo(whole);
  return (
    <FilesOf whole={whole}>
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
        <TwoTexts id={item.id} field="title" />
        <dl>
          <Fact name="Stands" none={!item.kind && isWork(item)} change={change("state")}>{standing(shown, item)}</Fact>
          {!item.kind && <Fact name="List" change={change("move")}><ListMark shown={shown} list={item.list} />{listName(shown, item.list)}</Fact>}
          <Fact name="Assigned to" change={change("assign")}><Face name={item.assignee} id={item.assignee_id} /><span>{called(shown, item.assignee) ?? "Nobody"}<NotHere is={item.assignee_id} /></span></Fact>
          {whole?.elsewhere && <AlsoOnIt of={whole.elsewhere} assignee={item.assignee_id} />}
          {canBeUrgent(item) && <Fact name="Urgency" none={!item.urgent} isOn={!!item.urgent} change={() => act({ do: "urgent", id: item.id, is: !item.urgent })}>{item.urgent ? <Urgent /> : "Not urgent"}</Fact>}
          <Fact name="Tags" none={item.tags.length === 0} change={change("tag")}>{item.tags.length > 0 ? item.tags.map((tag) => <Tag key={tag} tag={tag} />) : "None"}</Fact>
          {!item.kind && <Fact name="Roadmap item" none={!roadmap} change={change("put")}>{roadmap ? `${numbered(roadmap)} ${roadmap.title}` : "None"}</Fact>}
          {!!shown.projects?.length && <OfProject item={item} />}
          {!ended && item.stands !== "done" && <Fact name="Waits on" none={!waits} change={change("waits")}>{waits ?? "Nothing"}</Fact>}
          {whole?.elsewhere && <OfCard id={whole.id} number={whole.number} state={whole.state} of={whole.elsewhere} list={item.kind ? undefined : listName(shown, item.list)} history={whole.history} />}
          {whole?.elsewhere && <LinksOf of={whole.elsewhere} />}
          {goes && <Fact name={toolHere(boards)} change={change("onto")}>{goes}</Fact>}
        </dl>
        {atMove && <WhenDone {...atMove} list={listName(shown, item.list)} go={() => setSought({ comment: atMove.comment, from: document.activeElement })} />}
        {whole?.elsewhere && !item.kind && item.stands === "lists" && <MarkedThere of={whole.elsewhere} history={whole.history} yes={(event) => (toFact(event, "Stands"), act({ do: "state", id: item.id, is: "done" }))} />}
        {whole && !item.kind && <StaysOf item={item} whole={whole} then={(event) => toFact(event, toolHere(boards))} />}
        {/* What is asked on work that ended or is put off waits for nobody. */}
        {item.stands === "lists" && <AsksYou on={item.id} comments={whole?.comments ?? NOTHING} />}
        <Waiting item={item} />
        <Sayings item={item} whole={whole} />
        <Description id={item.id} whole={whole} at={at} setAt={setAt} />
        {whole && <Files whole={whole} left={filesLeft} goes={filesGo} />}
        {whole?.elsewhere && <Added of={whole.elsewhere} />}
        {item.kind && <Carried item={item} />}
        <Said item={item} whole={whole} {...(sought && { sought })} found={found} />
        {whole?.elsewhere && <LeftThere of={whole.elsewhere} />}
        <Write on={item.id} draft={`${draft} comment`} most={shown.limits.comment} box={comment} isForSomebody files={item.id} send={(text, person, files) => act({ do: "comment", id: item.id, text, ...(person && { for: person }), ...(files && { files }) })} />
      </div>
    </FilesOf>
  );
}

/** The way to the comment that was written when it was moved to the list for finished work, where others stand after it. */
function WhenDone({ comment, after, list, go }: AtMove & { list: string; go: () => void }) {
  return (
    <p className="quiet when-done">
      <button type="button" className="quiet-link how-much" onClick={go}>The comment when it was moved to {list}</button>, {dayOf(comment.at)}, and {after === 1 ? "1 comment" : `${after} comments`} after it
    </p>
  );
}

/** What a team with projects says of it as well: the project it is in, and what of that it serves or breaks. */
function OfProject({ item }: { item: Item }) {
  const shown = useShown();
  const ui = useUi();
  const project = useProject(item.in_project);
  const name = shown.projects!.find(({ id }) => id === item.in_project)?.name;
  const over = (is: "project" | "release" | "serves" | "breaks") => (event: MouseEvent) => ui.setOver({ is, id: item.id, at: atOf(event) });
  const labels = (ids: string[]) => {
    if (!project) return ids.length === 1 ? "1 requirement" : `${ids.length} requirements`;
    const all = ids.map((id) => project.requirements.find((one) => one.id === id));
    return all.map((one) => (one ? labelOf(one) : "one of another project")).join(", ");
  };
  return (
    <>
      <Fact name="Project" none={!name} change={over("project")}>{name ? `${name}${item.project ? "" : ", as its roadmap item"}` : "None"}</Fact>
      <ItsRelease item={item} change={over("release")} />
      {item.in_project && (item.kind || !!item.serves?.length) && <Fact name="Serves" none={!item.serves?.length} change={over("serves")}>{item.serves?.length ? labels(item.serves) : "No requirement"}</Fact>}
      {!!item.breaks?.length && <Fact name="Breaks" change={over("breaks")}>{labels(item.breaks)}</Fact>}
    </>
  );
}

/** What it goes out in, or went out in: its own releases, or those of its roadmap item. */
function ItsRelease({ item, change }: { item: Item; change: (event: MouseEvent) => void }) {
  const goes = goesOutIn(useShown(), item);
  if (!goes) return null;
  const { releases, by, isAsked } = goes;
  const [one] = releases.length === 1 ? releases : [];
  const how = by === "own" && releases.length > 1 && releases.every(({ id }) => item.in_releases?.[id] === "without") ? "which came out without it" : one?.published && {
    planned: undefined, carried: `out since ${dayOf(one.published)}`, unsaid: "not said whether it was in it", without: "which came out without it", earlier: "until it was opened again",
  }[isAsked ? "unsaid" : by === "carried" ? "carried" : item.in_releases?.[one.id] || "planned"];
  return (
    <Fact name="Release" none={releases.length === 0} change={change}>
      <span>{releases.length === 0 ? "None" : listed(releases.map(releaseName))}{by === "roadmap" && !isAsked && ", as its roadmap item"}{how && <span className="quiet">, {how}</span>}</span>
    </Fact>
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

/** `isOn`: of one that is on or off, and is turned over at once where the others ask for another value. */
function Fact({ name, none, isOn, change, children }: { name: string; none?: boolean; isOn?: boolean; change: (event: MouseEvent) => void; children: ReactNode }) {
  return (
    <div className={none ? "none" : undefined} data-fact={name}>
      <dt>{name}</dt>
      <dd><button type="button" className="plain" {...(isOn === undefined ? { "aria-haspopup": "dialog" } : { "aria-pressed": isOn })} onClick={change}><span className="said">{name}: </span>{children}</button></dd>
    </div>
  );
}

function Description({ id, whole, at, setAt }: { id: string; whole: ItemWhole | null | undefined; at: At | undefined; setAt: Dispatch<SetStateAction<At | undefined>> }) {
  const takesFiles = useTrial("files") !== undefined;
  if (whole === undefined) return <p className="quiet" role="status">Reading the rest…</p>;
  if (whole === null) return <p role="alert">The rest of this work item could not be read. Open it again.</p>;
  return (
    <section className="description" aria-label="Description">
      <TwoTexts id={id} field="description" />
      <Text id={id} field="description" text={whole.description ?? ""} at={at} setAt={setAt} also={takesFiles && <AddFile id={id} />}>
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
          <p><b>{waitName(shown, wait)}</b> {"release" in wait || ("item" in wait && shown.byId.get(wait.item)?.stands === "dropped") ? "was dropped" : "ended, and nobody said how"}. Is it still needed here?</p>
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
              <ItemMark shown={shown} item={one} /><span className="number">{numbered(one)}</span> <Title item={one}>{one.title}</Title>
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
    return (["lists", "later", "ended", "done", "dropped"] as const).flatMap((stands) => urgentFirst(all.filter((one) => one.stands === stands)));
  }, [shown, item.id]);
  return (
    <>
      {partOf(shown, item.id) === "settle" && (
        <div className="lost" role="note">
          <p>Nothing of it is left on the lists. Has it ended?</p>
          <button type="button" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "state", id: item.id, at: atOf(event) })}>Say how it stands</button>
        </div>
      )}
      <Short name="Under it" count={under.length > 0 ? inWords(countsOf(under)) : "nothing yet"} items={under}>
        {!hasEnded(item) && <button type="button" className="quiet-act" aria-label="Add a work item under it" title="Add a work item under it (Shift+C)" onClick={() => ui.setOver({ is: "add", under: item.id })}><Icon is="add" /></button>}
      </Short>
    </>
  );
}

/** What was said of it and what happened to it. */
function Said({ item, whole, sought, found }: { item: Item; whole: ItemWhole | null | undefined; sought?: Sought; found: () => void }) {
  return (
    <section aria-labelledby="said">
      <h2 id="said">Comments and history <span className="quiet">{item.comments}</span></h2>
      <Story on={item.id} comments={whole?.comments ?? NOTHING} history={whole?.history ?? NOTHING} had={whole?.had} isAsked={item.stands === "lists"} hasNotes {...(sought && { sought })} found={found} />
    </section>
  );
}
const NOTHING: never[] = [];
