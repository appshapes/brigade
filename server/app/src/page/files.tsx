// The files on a work item: where they stand, how one is added, and how one is seen, read, downloaded and removed.
//
// A file is where the work item is: its texts name those that stand in them, and every other picture and file stands under the
// description. Whoever has the trial off sees none of it.

import { type ClipboardEvent, type DragEvent, type KeyboardEvent, type MouseEvent, type ReactNode, type TouchEvent, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { flushSync } from "react-dom";
import { useRouter } from "@tanstack/react-router";
import { sentence } from "../core/ask.ts";
import { addressOf, comesByItself, goesUp, goOn, inBytes, isPicture, looksOf, nameIn, onUploads, opens, partOf, shownIn, stop, uploadsNow, type Added, type Upload } from "../core/files.ts";
import type { Store } from "../core/store.ts";
import type { BoardFile, ItemWhole } from "../shapes.ts";
import { isPlain } from "./bar.tsx";
import { Dialog } from "./dialog.tsx";
import { choose, chosen, draftOf, type ForWhom } from "./drafts.ts";
import { useCard, useFilesGo } from "./files-go.tsx";
import { Icon } from "./icons.tsx";
import { isShown, keep, keyOf, textIn, type as typed, whenRead } from "./keeping.ts";
import { called } from "./looks.tsx";
import { Marks } from "./marks.tsx";
import { useShown, useTeam, useWhole, When } from "./team.tsx";
import { useTrial } from "./timeline.tsx";
import { FilesContext, useUi, type FilesHere } from "./ui.tsx";

/** How high every picture in the row is, and how narrow and wide one can be. */
const HIGH = 92;
const [NARROW, WIDE] = [60, 164];
const widthOf = ({ wide, high }: { wide: number; high: number }): number => Math.round(Math.min(WIDE, Math.max(NARROW, (HIGH * wide) / high)));
/** The highest that a picture stands in a text. */
const IN_TEXT = 320;
/** So long a file that was removed can be put back. */
const BACK_FOR = 30 * 24 * 60 * 60 * 1000;

/** What of a work item's files its texts and its history show. */
export function FilesOf({ whole, children }: { whole: ItemWhole | null | undefined; children: ReactNode }) {
  const isOn = useTrial("files") !== undefined;
  const id = whole?.id;
  const { files, files_gone } = whole ?? {};
  const { store } = useTeam();
  const isAway = isOn && !!files?.some((one) => one.is_away);
  useEffect(() => {
    if (!isAway) return;
    const timer = setInterval(() => document.visibilityState === "visible" && store.looksForFiles(id!), 30_000);
    return () => clearInterval(timer);
  }, [isAway, store, id]);
  const here = useMemo<FilesHere | undefined>(() => (isOn && id !== undefined ? { id, files: files ?? [], gone: files_gone ?? [] } : undefined), [isOn, id, files, files_gone]);
  return <FilesContext value={here}>{children}</FilesContext>;
}

function useUploads(id: string, as: Upload["as"]): Upload[] {
  const { store } = useTeam();
  const all = useSyncExternalStore(onUploads, uploadsNow);
  return all.filter((one) => one.team_ref === store.team_ref && one.as === as && store.now(one.on) === id);
}

// Adding

function addTo(store: Store, id: string, files: Iterable<File>): void {
  const adds = adding(store, id);
  for (const file of files) void goesUp(store, { on: id, as: "item" }, file, adds);
}

/** Puts those that were chosen together on a work item, each as it arrives, and tells of them as one. That one of them may show where it was taken is told here alone, so it stays to be read. */
function adding(store: Store, id: string, batch: string = crypto.randomUUID()): (file: Added) => void {
  let [all, show] = [0, 0];
  return (file) => {
    all++;
    if (file.may_show) show++;
    store.act({ do: "files", id: store.now(id), add: [file] }, { batch, ...(show > 0 && { also: showsPlace(all, show), stays: true }) });
  };
}
/** What is told with them, of those that may show it. */
export const showsPlace = (all: number, show: number): string =>
  `${all === 1 ? "It" : show === all ? "They" : show === 1 ? "One of them" : `${show} of them`} may show where ${show === 1 ? "it was" : "they were"} taken`;

const commentKey = (store: Store, id: string): string => `${store.team_ref} ${store.now(id)} comment`;
/** They go with the comment that is being written, and are on the work item once that is. */
function addToComment(store: Store, id: string, files: Iterable<File>): void {
  for (const file of files) {
    void goesUp(store, { on: id, as: "comment" }, file, (file) => {
      const at = commentKey(store, id);
      const had = chosen<ForWhom>(at);
      choose(at, { ...had, files: [...(had.files ?? []), file] } satisfies ForWhom);
    });
  }
}

/** A place in a text: what is before it and what is behind it. */
interface Place {
  before: string;
  after: string;
}
/** Where it is by now: with what was before it still there, or else with what was behind it, or else between the same few letters, and at the end when all of that is another text. */
function placeIn(text: string, { before, after }: Place): number {
  if (text.startsWith(before)) return before.length;
  if (text.endsWith(after)) return text.length - after.length;
  const [left, right] = [before.slice(-20), after.slice(0, 20)];
  const at = text.indexOf(left + right);
  return at < 0 ? text.length : at + left.length;
}
const placeAt = (text: string, at: number): Place => ({ before: text.slice(0, at), after: text.slice(at) });

/** Where each picture stands once it has arrived, by the text that it goes into, the first pasted first. */
const comes = new Map<string, Place[]>();
/** A picture that is pasted into a description stands where the cursor was. */
function addToText(store: Store, id: string, box: HTMLTextAreaElement, files: Iterable<File>, most: number): void {
  const batch = crypto.randomUUID();
  const adds = adding(store, id, batch);
  let mayShow = false;
  const puts = (one: Place, file: Added, board: string) => {
    const key = keyOf(store, id, "description");
    const text = textIn("description", draftOf(key), board);
    const at = placeIn(text, one);
    const { before: head, after: tail } = placeAt(text, at);
    const put = `${head === "" || head.endsWith("\n") ? "" : "\n"}${nameIn(file)}${tail.startsWith("\n") ? "" : "\n"}`;
    // It is on the work item all the same.
    if (text.length + put.length > most) return;
    const is = head + put + tail;
    // Those that were pasted behind it stand behind it, however late it comes.
    const all = comes.get(key) ?? [];
    const nth = all.indexOf(one);
    for (const [its, other] of all.entries()) {
      const place = placeIn(text, other);
      Object.assign(other, placeAt(is, place > at || (place === at && its > nth) ? place + put.length : place));
    }
    comes.set(key, all.filter((other) => other !== one));
    // The one that is there now: it can have been left and opened again.
    const box = isShown(key) ? document.querySelector<HTMLTextAreaElement>(".text.description textarea") : null;
    const [from, to] = [box?.selectionStart ?? 0, box?.selectionEnd ?? 0].map((caret) => (caret >= at ? caret + put.length : caret)) as [number, number];
    flushSync(() => typed(store, id, "description", is));
    if (box) return box.setSelectionRange(from, to);
    keep(store, id, "description", true);
    // That the text was edited is told of now, over what is said here alone.
    if (mayShow) store.saysAgain(batch);
  };
  const key = keyOf(store, id, "description");
  for (const file of files) {
    const one = placeAt(box.value, box.selectionStart);
    comes.set(key, [...(comes.get(key) ?? []), one]);
    void goesUp(store, { on: id, as: "item" }, file, (file) => {
      adds(file);
      mayShow ||= !!file.may_show;
      whenRead(store, id, "description", (board) => board !== undefined && puts(one, file, board));
    });
  }
}

const hasFiles = (of: DataTransfer | null): boolean => !!of && [...of.types].includes("Files");

/** What the panel of a work item does with files that are dropped on it or pasted into it. `isOver`: some are held over it now. */
export function useTakesFiles(id: string | undefined): { isOver: boolean; takes: object } {
  const isOn = useTrial("files") !== undefined && id !== undefined;
  const { store } = useTeam();
  const shown = useShown();
  const [isOver, setOver] = useState(false);
  const leaves = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(leaves.current), []);
  if (!isOn) return { isOver: false, takes: {} };
  const over = (event: DragEvent) => {
    if (!hasFiles(event.dataTransfer)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    clearTimeout(leaves.current);
    setOver(true);
  };
  const takes = {
    onDragEnter: over,
    onDragOver: over,
    // It leaves one part of the panel for another as well, and no browser says that of every one.
    onDragLeave: () => {
      clearTimeout(leaves.current);
      leaves.current = setTimeout(() => setOver(false), 100);
    },
    onDrop: (event: DragEvent) => {
      if (!hasFiles(event.dataTransfer)) return;
      event.preventDefault();
      setOver(false);
      addTo(store, id, event.dataTransfer.files);
    },
    onPaste: (event: ClipboardEvent) => {
      const { files } = event.clipboardData;
      const box = event.target instanceof HTMLTextAreaElement || event.target instanceof HTMLInputElement ? event.target : undefined;
      // What is copied from a document has a picture of its words beside them, and the words are meant.
      if (files.length === 0 || (box && event.clipboardData.getData("text/plain") !== "")) return;
      event.preventDefault();
      if (box?.closest(".write")) addToComment(store, id, files);
      else if (box instanceof HTMLTextAreaElement && box.closest(".text.description")) addToText(store, id, box, files, shown.limits.description);
      else addTo(store, id, files);
    },
  };
  return { isOver, takes };
}

/** A file that is let go of beside a work item opens nowhere: the browser would go to it and leave the page. */
export function useNoFileOpens(): void {
  const isOn = useTrial("files") !== undefined;
  useLayoutEffect(() => {
    if (!isOn) return;
    const holds = (event: globalThis.DragEvent) => {
      if (event.defaultPrevented || !hasFiles(event.dataTransfer) || (event.target instanceof Element && event.target.closest("input[type=file]"))) return;
      event.preventDefault();
      event.dataTransfer!.dropEffect = "none";
    };
    addEventListener("dragover", holds);
    addEventListener("drop", holds);
    return () => {
      removeEventListener("dragover", holds);
      removeEventListener("drop", holds);
    };
  }, [isOn]);
}

export function DropHere({ name }: { name: string }) {
  return <div className="drop-here"><p><Icon is="clip" />Drop it to add it to {name}</p></div>;
}

/** Beside "Edit", and only there. */
export function AddFile({ id }: { id: string }) {
  const { store } = useTeam();
  const input = useRef<HTMLInputElement>(null);
  return (
    <>
      <button type="button" className="plain" data-add-file onClick={() => input.current!.click()}><Icon is="clip" />Add a file</button>
      <input
        ref={input} type="file" hidden multiple tabIndex={-1} aria-hidden="true"
        onChange={({ currentTarget }) => {
          addTo(store, id, [...currentTarget.files!]);
          // The same file can be chosen again.
          currentTarget.value = "";
        }}
      />
    </>
  );
}

// Where they stand

/** A picture as it is shown small. One that was added here just now is shown from this page until the server has it on the work item. */
function Shot({ file, isWhole }: { file: BoardFile; isWhole?: boolean }) {
  const { store } = useTeam();
  const looks = looksOf(file.id);
  if (looks && file.is_coming) return <img src={looks} alt={file.name} draggable={false} />;
  if (!isWhole && !comesByItself(file)) return <span className="grey"><b>{file.name}</b>{inBytes(file.size)}</span>;
  return <img src={addressOf(store.team_ref, file.id, !isWhole && !!file.small)} alt={file.name} draggable={false} {...(looks && { style: { backgroundImage: `url(${looks})` } })} />;
}

function useSees(): (file: string) => (event: MouseEvent<HTMLElement>) => void {
  const ui = useUi();
  const here = useContext(FilesContext);
  return (file) => (event) => {
    if (!here || !isPlain(event)) return;
    event.preventDefault();
    // Safari gives no focus to a button that is pressed, and the dialog gives it back to what had it.
    event.currentTarget.focus();
    ui.setOver({ is: "file", id: here.id, file });
  };
}

/** A file that a text names, by the id it has there. */
export function InText({ id, name }: { id: string; name: string }) {
  const { store } = useTeam();
  const here = useContext(FilesContext);
  const sees = useSees();
  const file = here?.files.find((one) => one.id === id);
  if (!file) return here?.gone.some((one) => one.id === id) ? <span className="quiet">{here.gone.some((one) => one.id === id && one.for_good) ? "A file that is not here any more." : `${name} was removed.`}</span> : name;
  if (file.is_away) return <span className="quiet">{file.name} is not on this server yet.</span>;
  if (isPicture(file)) {
    const { wide, high } = file as { wide: number; high: number };
    return <button type="button" className="in-text" data-file={id} title="See it large" style={{ width: Math.round(Math.min(wide, (IN_TEXT * wide) / high)), aspectRatio: `${wide} / ${high}` }} onClick={sees(id)}><Shot file={file} /></button>;
  }
  return <a className="names-file" data-file={id} href={addressOf(store.team_ref, id)} title={opens(file) ? "Read it" : "Download it"} {...(opens(file) ? { onClick: sees(id) } : { download: file.name })}><Icon is="clip" />{file.name}</a>;
}

/** A picture that a text from Trello shows, by its id there, also one that was put there from here. One that is not here is at Trello, and its address leads there. */
export function InTextThere({ there, name, to }: { there: string; name: string; to: string }) {
  const here = useContext(FilesContext);
  const isIt = (one: BoardFile) => one.there === there || one.went === there;
  const file = here?.files.find(isIt) ?? here?.gone.find(isIt);
  return file ? <InText id={file.id} name={file.name} /> : <a href={to} target="_blank" rel="noopener noreferrer">{name}</a>;
}

function Bar({ of: { sent, size } }: { of: Upload }) {
  return <span className="up" aria-hidden="true"><i style={{ width: `${partOf(sent, size)}%` }} /></span>;
}

const saysOf = (one: Upload): string => one.why || `${partOf(one.sent, one.size)} % of ${inBytes(one.size)}`;

/** Brings the focus to the file that stands where one stood that is gone, or to where one is added. */
function toNext(nth: number): void {
  requestAnimationFrame(() => {
    const all = document.querySelectorAll<HTMLElement>(".files [data-file]");
    (all[Math.min(nth, all.length - 1)] ?? document.querySelector<HTMLElement>("[data-add-file]") ?? document.querySelector<HTMLElement>(".beside"))?.focus();
  });
}
const placeOf = (id: string): number => Math.max(0, [...document.querySelectorAll<HTMLElement>(".files [data-file]")].findIndex(({ dataset }) => dataset.file === id));

function Of({ file }: { file: BoardFile }) {
  const shown = useShown();
  return <span className="words"><span className="name">{file.name}</span> <span className="quiet small of-it">{inBytes(file.size)}, {called(shown, file.by, file.theirs) ?? "somebody"}, <When at={file.at} />{file.is_away && ", not on this server yet"}</span></span>;
}

/** Those that no text of the work item shows, and what is on its way to it. */
export function Files({ whole, left, goes }: { whole: ItemWhole; /** What is said of those that are not here. */ left?: ReactNode; /** What is said of them and the card in another tool. */ goes?: ReturnType<typeof useFilesGo> }) {
  const { store, act } = useTeam();
  const sees = useSees();
  const coming = useUploads(whole.id, "item");
  const isOn = useContext(FilesContext) !== undefined;
  const { removal } = useCard(whole);
  const { files = NOTHING, description = "", comments } = whole;
  const inTexts = useMemo(() => shownIn([description, ...comments.map(({ text }) => text)], files), [description, comments, files]);
  if (!isOn) return null;
  const here = files.filter((one) => !(isPicture(one) && inTexts.has(one.id)));
  if (here.length === 0 && coming.length === 0 && !left && !goes?.isAsked) return null;
  const isShot = (one: BoardFile) => isPicture(one) && !one.is_away;
  const [pictures, others] = [here.filter(isShot), here.filter((one) => !isShot(one))];
  const isDrawn = (one: Upload) => !!one.looks && one.is === "goes";
  const remove = (file: BoardFile) => {
    const nth = placeOf(file.id);
    act({ do: "files", id: whole.id, remove: [file] });
    toNext(nth);
  };
  return (
    <section className="files" aria-labelledby="files">
      <h2 id="files">Files {here.length > 0 && <span className="quiet">{here.length}</span>}</h2>
      {(pictures.length > 0 || coming.some(isDrawn)) && (
        <ul className="shots">
          {pictures.map((file) => (
            <li key={file.id}><button type="button" data-file={file.id} title={`${file.name}, ${inBytes(file.size)}: see it large`} style={{ width: widthOf(file as { wide: number; high: number }), height: HIGH }} onClick={sees(file.id)}><Shot file={file} /></button></li>
          ))}
          {coming.filter(isDrawn).map((one) => (
            <li key={one.key} className="coming" style={{ width: widthOf(one.looks!), height: HIGH }}><img src={one.looks!.url} alt="" /><span className="said">{one.name}, {saysOf(one)}</span><Bar of={one} /><Ends one={one} /></li>
          ))}
        </ul>
      )}
      {(others.length > 0 || coming.some((one) => !isDrawn(one))) && (
        <ul className="others">
          {others.map((file) => (
            <li key={file.id} className={file.is_away && "no"}>
              {file.is_away ? <span className="as" data-file={file.id} tabIndex={-1}><Icon is="page" /><Of file={file} /></span> : <a href={addressOf(store.team_ref, file.id)} data-file={file.id} title={opens(file) ? "Read it" : "Download it"} {...(opens(file) ? { onClick: sees(file.id) } : { download: file.name })}>
                <Icon is={opens(file) ? "page" : "down"} />
                <Of file={file} />
              </a>}
              <button type="button" className="quiet-act" aria-label={removal(file).replace("it", file.name)} title={removal(file)} onClick={() => remove(file)}><Icon is="close" /></button>
            </li>
          ))}
          {coming.filter((one) => !isDrawn(one)).map((one) => (
            <li key={one.key} className={one.is === "goes" ? undefined : "no"}>
              <span className="as"><Icon is="page" /><span className="name">{one.name}</span><span className={one.is === "goes" ? "quiet small" : "warn small"}>{saysOf(one)}</span>{one.is === "goes" && <Bar of={one} />}</span>
              <Ends one={one} />
            </li>
          ))}
        </ul>
      )}
      {left}
      {goes?.says}
      <p role="alert" className="said">{coming.flatMap((one) => (one.why ? `${one.name}: ${one.why}` : [])).join(" ")}</p>
    </section>
  );
}
const NOTHING: never[] = [];

/** What was pressed is gone with it. The focus goes to the comment that is written there, or to where a file is added: from the page's body the next letter is a key of the board's. */
function leaves(event: MouseEvent<HTMLElement>): void {
  const box = event.currentTarget.closest("form")?.querySelector<HTMLElement>("textarea");
  if (box) box.focus();
  else toNext(Infinity);
}

/** What can be done with one that is on its way, or did not arrive. */
function Ends({ one }: { one: Upload }) {
  const word = one.is === "not" ? "Put this away" : "Stop";
  return (
    <>
      {one.is === "off" && <button type="button" className="plain" onClick={() => void goOn(one.key)}>Go on</button>}
      <button type="button" className="quiet-act" aria-label={`${word}: ${one.name}`} title={word} onClick={(event) => (leaves(event), stop(one.key))}><Icon is="close" /></button>
    </>
  );
}

/** What goes with the comment that is being written on a work item: each stands under the box, and nobody sees how the text names it. */
export function useWithComment(id: string | undefined): { files: Added[]; isComing: boolean; stands: ReactNode } {
  const { store } = useTeam();
  const coming = useUploads(id ?? "", "comment");
  const files = (id !== undefined && chosen<ForWhom>(commentKey(store, id)).files) || NOTHING;
  if (id === undefined || files.length + coming.length === 0) return { files, isComing: false, stands: null };
  const without = (file: Added) => {
    const at = commentKey(store, id);
    choose(at, { ...chosen<ForWhom>(at), files: files.filter((one) => one !== file) } satisfies ForWhom);
  };
  return {
    files,
    isComing: coming.some((one) => one.is !== "not"),
    stands: (
      <ul className="with-it" aria-label="Goes with the comment">
        {files.map((file) => (
          <li key={file.id}>{looksOf(file.id) ? <img src={looksOf(file.id)} alt="" /> : <Icon is="page" />}<span className="name">{file.name}{file.may_show && <span className="quiet small"> may show where it was taken</span>}</span><button type="button" className="quiet-act" aria-label={`Leave it out: ${file.name}`} title="Leave it out" onClick={(event) => (leaves(event), without(file))}><Icon is="close" /></button></li>
        ))}
        {coming.map((one) => (
          <li key={one.key} className={one.is === "goes" ? undefined : "no"}>{one.looks ? <img src={one.looks.url} alt="" /> : <Icon is="page" />}<span className="name">{one.name} <span className={one.is === "goes" ? "quiet small" : "warn small"} {...(one.is !== "goes" && { role: "alert" })}>{saysOf(one)}</span></span><Ends one={one} /></li>
        ))}
      </ul>
    ),
  };
}

// The history

/** What a change removed can be put back for 30 days, where it says so. */
export function PutBack({ of = [], at }: { of?: string[] | undefined; at: string }) {
  const { act } = useTeam();
  const here = useContext(FilesContext);
  const gone = here?.gone.filter(({ id, gone_at, for_good }) => !for_good && of.includes(id) && gone_at === at && Date.now() - Date.parse(at) < BACK_FOR) ?? [];
  if (!here || gone.length === 0) return null;
  return <> · <button type="button" className="quiet-link how-much" onClick={(event) => (event.currentTarget.closest<HTMLElement>(".beside")?.focus({ preventScroll: true }), act({ do: "files", id: here.id, back: gone }))}>{gone.length === 1 ? "Put it back" : "Put them back"}</button></>;
}

// One of them, large

/** Those that open here, as they stand on the work item: the pictures of the description, those below it and those of the comments, and then the texts. */
function inOrder({ files = [], description = "", comments }: ItemWhole): BoardFile[] {
  const [first, last] = [[...shownIn([description], files)], [...shownIn(comments.map(({ text }) => text), files)]];
  const place = ({ id }: BoardFile): number => (first.includes(id) ? first.indexOf(id) - first.length : last.includes(id) ? 1 + last.indexOf(id) : 0);
  const every = files.filter((one) => opens(one) && !one.is_away);
  return [...every.filter(isPicture).sort((a, b) => place(a) - place(b)), ...every.filter((one) => !isPicture(one))];
}

const markOf = ({ location: { state } }: { location: { state: object } }): unknown => ("isOver" in state ? state.isOver : undefined);
/** The step of what is over the page now. */
let standing: string | undefined;

/** Steps back over one that has nothing over the page any more, after a reload or by the way forward: the one before it is the same page. */
export function useNoStepLeft(): void {
  const { history } = useRouter();
  useEffect(() => {
    const look = () => {
      const mark = markOf(history);
      if (mark !== undefined && mark !== standing) history.back();
    };
    look();
    return history.subscribe(look);
  }, [history]);
}

/**
 * What is over the page is a step of its own, so that the way back, which a phone has a gesture for, closes it and stays on the work item,
 * also when nothing was open before that. Closed in another way, it takes the step back.
 */
function useStep(close: () => void) {
  const { history } = useRouter();
  const closes = useRef(close);
  closes.current = close;
  useEffect(() => {
    const mark = crypto.randomUUID();
    const isOurs = () => markOf(history) === mark;
    standing = mark;
    history.push(history.location.href, { isOver: mark } as object);
    const off = history.subscribe(() => isOurs() || closes.current());
    return () => {
      off();
      standing = undefined;
      if (isOurs()) history.back();
    };
  }, [history]);
  return history;
}

/** A picture or a text, over the whole page. The arrows go through all that open here. */
export function FileOver({ id: asked, file: at, close }: { id: string; file: string; close: () => void }) {
  const { store, act } = useTeam();
  const shown = useShown();
  const ui = useUi();
  const id = store.now(asked);
  const whole = useWhole(id);
  const { removal: removes, isThere } = useCard(whole);
  const all = useMemo(() => (whole ? inOrder(whole) : []), [whole]);
  const nth = all.findIndex((one) => one.id === at);
  const file = all[nth];
  const isGone = !!whole && !file;
  const began = useRef<number>(undefined);
  const history = useStep(close);
  // What had the focus is gone with the file before, or is the arrow at the end: the keys go on all the same.
  const stands = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const has = document.activeElement;
    if (has instanceof HTMLButtonElement && !has.disabled && stands.current?.contains(has)) return;
    stands.current?.querySelector<HTMLElement>("[data-first]")?.focus();
  }, [file?.id]);
  // Somebody else has removed it.
  useEffect(() => void (isGone && close()), [isGone]);
  if (!file) return null;
  const go = (by: number) => all[nth + by] && ui.setOver({ is: "file", id, file: all[nth + by]!.id });
  const remove = () => {
    const place = placeOf(file.id);
    act({ do: "files", id, remove: [file] });
    close();
    toNext(place);
  };
  const keys = (event: KeyboardEvent) => {
    if (event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return;
    if (event.key === "ArrowLeft") go(-1);
    else if (event.key === "ArrowRight") go(1);
  };
  const swipe = {
    onTouchStart: ({ touches }: TouchEvent) => void (began.current = touches.length === 1 ? touches[0]!.clientX : undefined),
    onTouchEnd: ({ changedTouches }: TouchEvent) => {
      const by = began.current === undefined ? 0 : changedTouches[0]!.clientX - began.current;
      // With two fingers somebody looks closer, and goes nowhere.
      if (Math.abs(by) > 60 && (visualViewport?.scale ?? 1) === 1) go(by > 0 ? -1 : 1);
      began.current = undefined;
    },
  };
  // A link of the text leads on from the work item, and not from what is over it.
  const goes = (event: MouseEvent) => {
    const link = (event.target as Element).closest<HTMLAnchorElement>("a[href]");
    if (!link || !isPlain(event) || link.target || link.origin !== location.origin || !link.pathname.startsWith("/app/") || link.hasAttribute("download")) return;
    event.preventDefault();
    event.stopPropagation();
    history.replace(link.pathname + link.search + link.hash);
  };
  const isText = !isPicture(file);
  const removal = removes(file);
  return (
    <Dialog label={file.name} as="seen-large" close={close}>
      <header>
        <span className="cut"><b>{file.name}</b><span className="quiet"> {inBytes(file.size)}, {called(shown, file.by, file.theirs) ?? "somebody"}, <When at={file.at} />{isThere(file) && ", on the card on Trello too"}</span></span><span className="space" />
        <a className="button plain" href={addressOf(store.team_ref, file.id)} download={file.name} title="Download it"><Icon is="down" /><span>Download</span></a>
        <button type="button" className="plain" title={removal} aria-label={removal} onClick={remove}><Icon is="minus" /><span>Remove</span></button>
        <button type="button" className="quiet-act" aria-label="Close" title="Close (Esc)" onClick={close}><Icon is="close" /></button>
      </header>
      <div ref={stands} className={isText ? "whole reads" : "whole"} onKeyDown={keys} onClickCapture={goes} {...swipe}>
        <button type="button" className="quiet-act" aria-label="The one before" title="The one before (←)" disabled={nth === 0} onClick={() => go(-1)}><Icon is="back" /></button>
        {isText ? <Reads key={file.id} file={file} /> : <div key={file.id} className="picture" tabIndex={-1} data-first><Shot file={file} isWhole /></div>}
        <button type="button" className="quiet-act" aria-label="The next one" title="The next one (→)" disabled={nth === all.length - 1} onClick={() => go(1)}><Icon is="next" /></button>
      </div>
      {all.length > 1 && <p className="quiet small" role="status">{nth + 1} of {all.length}</p>}
    </Dialog>
  );
}

function Reads({ file }: { file: BoardFile }) {
  const { store } = useTeam();
  const [text, setText] = useState<string>();
  const [error, setError] = useState("");
  useEffect(() => {
    const over = new AbortController();
    // It can be put away while the answer is still being read.
    fetch(addressOf(store.team_ref, file.id), { signal: over.signal })
      .then(async (answer) => (answer.ok ? setText(await answer.text()) : setError(sentence((await answer.text()).trim()))))
      .catch(() => over.signal.aborted || setError("The server could not be reached."));
    return () => over.abort();
  }, [store, file.id]);
  return (
    <article tabIndex={0} data-first aria-busy={text === undefined && !error}>
      {error ? <p role="alert">{error}</p> : text === undefined ? <p className="quiet" role="status">Reading it…</p> : /\.(md|markdown)$/i.test(file.name) ? <Marks text={text} level={2} /> : <pre>{text}</pre>}
    </article>
  );
}
