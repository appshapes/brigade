// Files on work items (roadmap item 780): what one is to the page, and how one goes up.
//
// A file goes up in pieces, and is on a work item once an act names it. What breaks off goes on by itself while it can, from where the
// server says it is; whoever adds it sees how far it is, and nobody else does.

import type { BoardFile, NewFile } from "../shapes.ts";
import { ask, Failed, sentence } from "./ask.ts";
import { read, type Block, type Span } from "./marks.ts";
import { isHeic, mayShowPlace, NoPicture, withoutPlace } from "./photo.ts";
import type { Store } from "./store.ts";
import { trialEnded } from "./trials.ts";

/** The four kinds that a browser shows as a picture. */
const PICTURES = new Set(["image/png", "image/jpeg", "image/gif", "image/webp"]);
/** A picture with no small version that is larger than this comes when somebody asks for it. */
const COMES_BY_ITSELF = 5_000_000;

type Is = Pick<BoardFile, "size"> & Partial<Pick<BoardFile, "kind" | "wide" | "high" | "small">>;
export const isPicture = ({ kind = "", wide, high }: Is): boolean => PICTURES.has(kind) && !!wide && !!high;
/** Whether a press opens it here. Everything else is downloaded. */
/** These are texts to the server, and nothing that anybody reads. */
const NOT_READ = /\.(svg|pdf|eps|ps|rtf)$/i;
export const opens = (file: Is & { name: string }): boolean => isPicture(file) || (file.kind === "text/plain" && !NOT_READ.test(file.name));
export const comesByItself = ({ size, small }: Is): boolean => !!small || size <= COMES_BY_ITSELF;

export const addressOf = (team_ref: string, id: string, isSmall = false): string => `/app/file/${id}?team_ref=${team_ref}${isSmall ? "&small=1" : ""}`;

/** "6 KB", "1.2 MB". */
export function inBytes(bytes: number): string {
  if (bytes < 1000) return bytes === 1 ? "1 byte" : `${bytes} bytes`;
  const [value, unit] = bytes < 999_500 ? [bytes / 1000, "KB"] : bytes < 999_500_000 ? [bytes / 1_000_000, "MB"] : [bytes / 1_000_000_000, "GB"];
  return `${unit === "KB" || value >= 9.95 ? Math.round(value) : Math.round(value * 10) / 10} ${unit}`;
}

const NAMED = /!\[[^\]\n]*\]\((file:[0-9a-f]{16}\)|https:\/\/trello\.com\/1\/cards\/)/;
/** How a text names a file. */
export const nameIn = ({ id, name }: NewFile): string => `![${name.replace(/[[\]\\]/g, " ")}](file:${id})`;

/** The ids of those of the files that texts show, in the order of the texts. One that is on a card at Trello can be named there by its id at Trello. */
export function shownIn(texts: readonly string[], files: readonly Pick<BoardFile, "id" | "there" | "went">[]): Set<string> {
  const all = new Set<string>();
  const ofSpans = (spans: readonly Span[]): void => {
    for (const span of spans) {
      if (typeof span === "string") continue;
      if (span.is === "file") all.add(span.id);
      else if (span.is === "file-there") for (const { id, there, went } of files) (there === span.there || went === span.there) && all.add(id);
      else if ("spans" in span) ofSpans(span.spans);
    }
  };
  const ofBlocks = (blocks: readonly Block[]): void => {
    for (const block of blocks) {
      if (block.is === "heading") ofSpans(block.spans);
      else if (block.is === "text") block.lines.forEach(ofSpans);
      else if (block.is === "quote") ofBlocks(block.blocks);
      else if (block.is === "table") [block.head, ...block.rows].forEach((row) => row.forEach(ofSpans));
      else if (block.is === "list") for (const { spans, blocks } of block.entries) ofSpans(spans), ofBlocks(blocks);
    }
  };
  for (const text of texts) if (NAMED.test(text)) ofBlocks(read(text));
  return all;
}

/** The most bytes of a file that the server takes, as `me` says it. */
let most: number | undefined;
export const readFileBytes = (bytes: number | undefined): void => void (most = bytes);

/** A file as an act has it: the server takes its id and its name, and the page knows the rest until the server says it. */
export type Added = Omit<BoardFile, "at" | "is_coming"> & {
  /** It may show where it was taken. Only whoever adds it is told so, and the server is not. */
  may_show?: true;
};

/** A file that somebody adds in this tab. */
export interface Upload {
  key: string;
  team_ref: string;
  /** The work item it goes on, by itself or with the comment that is being written there. */
  on: string;
  as: "item" | "comment";
  name: string;
  size: number;
  sent: number;
  /** `off`: it broke off. `waits`: the server takes more in a while. `not`: it is not taken. */
  is: "goes" | "off" | "waits" | "not";
  why?: string;
  /** How a picture looks, small, and its sides. */
  looks?: { url: string; wide: number; high: number };
}

let uploads: readonly Upload[] = [];
const listeners = new Set<() => void>();
const set = (next: readonly Upload[]): void => {
  uploads = next;
  for (const listener of listeners) listener();
};
export const onUploads = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};
export const uploadsNow = (): readonly Upload[] => uploads;
/** Whether something is on its way that would be gone with the page. */
export const isGoingUp = (): boolean => uploads.some((one) => one.is === "goes" || one.is === "waits" || one.is === "off");
/** How the pictures look that were added in this page, by the file's id. */
const looks = new Map<string, string>();
export const looksOf = (id: string): string | undefined => looks.get(id);

/** The first piece is small, so that a slow line shows soon that something goes; each one that goes fast is followed by a larger one. */
const PIECE = 128 << 10;
const [LEAST_PIECE, MOST_PIECE] = [64 << 10, 512 << 10];
const FAST = 2000;
const MOST_SMALL = 200 << 10;
/** A small version is this large at most, which is sharp on every screen where one stands. */
const SMALL = { wide: 1400, high: 640 };
/** So often a piece is sent again by itself, each time a little later. */
const TRIES = 5;

/** So many go up at a time. The server waits only so long for a piece, and with all of them at once on a slow line none would arrive. */
const AT_ONCE = 2;
let busy = 0;
const line: (() => void)[] = [];
async function inTurn(does: () => Promise<void>): Promise<void> {
  if (busy < AT_ONCE) busy++;
  else await new Promise<void>((then) => line.push(then));
  try {
    await does();
  } finally {
    const next = line.shift();
    if (next) next();
    else busy--;
  }
}

interface Goes {
  store: Store;
  bytes: Uint8Array<ArrayBuffer>;
  small: Uint8Array<ArrayBuffer> | undefined;
  prints: { whole: string; small?: string };
  may_show?: boolean;
  over: AbortController;
  then: (file: Added) => void;
}
const going = new Map<string, Goes>();
const change = (key: string, is: Partial<Upload>): void => set(uploads.map((one) => (one.key === key ? { ...one, ...is } : one)));

/** Stops one, or puts it away. What is at the server of it goes by itself. */
export function stop(key: string): void {
  going.get(key)?.over.abort();
  going.delete(key);
  set(uploads.filter((one) => one.key !== key));
}

async function print(bytes: Uint8Array<ArrayBuffer>): Promise<string> {
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return `sha256:${Array.from(digest, (byte) => byte.toString(16).padStart(2, "0")).join("")}`;
}

function in64(bytes: Uint8Array): string {
  let text = "";
  // A call takes only so many arguments.
  for (let at = 0; at < bytes.length; at += 8192) text += String.fromCharCode(...bytes.subarray(at, at + 8192));
  return btoa(text);
}

/** How a picture looks, and the small version of one that is large; nothing for what this browser cannot draw. */
async function drawn(bytes: Uint8Array<ArrayBuffer>, type: string): Promise<{ looks: NonNullable<Upload["looks"]>; small?: Uint8Array<ArrayBuffer> } | undefined> {
  if (!PICTURES.has(type)) return undefined;
  let picture: ImageBitmap;
  try {
    picture = await createImageBitmap(new Blob([bytes], { type }));
  } catch {
    return undefined;
  }
  const { width: wide, height: high } = picture;
  const at = (most: { wide: number; high: number }, under?: string): HTMLCanvasElement => {
    const by = Math.min(1, most.wide / wide, most.high / high);
    const canvas = Object.assign(document.createElement("canvas"), { width: Math.max(1, Math.round(wide * by)), height: Math.max(1, Math.round(high * by)) });
    const on = canvas.getContext("2d")!;
    on.imageSmoothingQuality = "high";
    if (under) (on.fillStyle = under), on.fillRect(0, 0, canvas.width, canvas.height);
    on.drawImage(picture, 0, 0, canvas.width, canvas.height);
    return canvas;
  };
  const looks = { url: at({ wide: 328, high: 184 }).toDataURL(), wide, high };
  let small: Uint8Array<ArrayBuffer> | undefined;
  // One that is all leaves or gravel takes fewer and fewer points until it fits.
  for (const [quality, of] of bytes.length > MOST_SMALL ? ([[0.82, 1], [0.6, 1], [0.5, 0.6], [0.4, 0.35]] as const) : []) {
    const size = { wide: SMALL.wide * of, high: SMALL.high * of };
    const blobOf = (canvas: HTMLCanvasElement, type: string) => new Promise<Blob | null>((then) => canvas.toBlob(then, type, quality));
    let blob = await blobOf(at(size), "image/webp");
    // Safari writes no WebP. A JPEG has nothing that is clear, so white stands under it.
    if (blob?.type !== "image/webp") blob = await blobOf(at(size, "#fff"), "image/jpeg");
    if (!blob || blob.size > MOST_SMALL) continue;
    small = new Uint8Array(await blob.arrayBuffer());
    break;
  }
  picture.close();
  return { looks, ...(small && { small }) };
}

async function asJpeg(bytes: Uint8Array<ArrayBuffer>, type: string): Promise<Uint8Array<ArrayBuffer> | undefined> {
  const picture = await createImageBitmap(new Blob([bytes], { type: type || "image/heic" }));
  const canvas = Object.assign(document.createElement("canvas"), { width: picture.width, height: picture.height });
  const on = canvas.getContext("2d")!;
  on.fillStyle = "#fff";
  on.fillRect(0, 0, canvas.width, canvas.height);
  on.drawImage(picture, 0, 0);
  picture.close();
  // Nothing comes back from one that is larger than this browser's canvas.
  const blob = await new Promise<Blob | null>((then) => canvas.toBlob(then, "image/jpeg", 0.9));
  return blob ? new Uint8Array(await blob.arrayBuffer()) : undefined;
}

/** Adds a file to a work item or to a comment on it, and hands it to `then` once all of it is at the server. */
export async function goesUp(store: Store, to: Pick<Upload, "on" | "as">, file: File, then: Goes["then"]): Promise<void> {
  const key = crypto.randomUUID();
  const name = file.name || "file";
  const one: Upload = { key, team_ref: store.team_ref, ...to, name, size: file.size, sent: 0, is: "goes" };
  if (most === undefined) return set([...uploads, { ...one, is: "not", why: "This server keeps no files." }]);
  if (file.size > most) {
    return set([...uploads, { ...one, is: "not", why: tooLarge(file.size) }]);
  }
  const over = new AbortController();
  going.set(key, { store, bytes: new Uint8Array(), small: undefined, prints: { whole: "" }, over, then });
  set([...uploads, one]);
  // It is read when its turn has come: twenty large ones are not in the page's memory at a time.
  await inTurn(() => begins(key, file, going.get(key)!));
}

/** Ends with an error once it is stopped: a file on a drive that went away is never read to its end, and would keep its turn. */
const isOver = (signal: AbortSignal): Promise<never> => new Promise((_, no) => signal.addEventListener("abort", () => no(new Error("stopped")), { once: true }));

const tooLarge = (size: number): string => `It has ${inBytes(size) === inBytes(most!) ? "a little over " : ""}${inBytes(size)}. This server takes files up to ${inBytes(most!)}.`;

async function begins(key: string, file: File, one: Goes): Promise<void> {
  if (!going.has(key)) return;
  const name = file.name || "file";
  let bytes: Uint8Array<ArrayBuffer>;
  try {
    bytes = withoutPlace(new Uint8Array(await Promise.race([file.arrayBuffer(), isOver(one.over.signal)])));
  } catch (error) {
    if (error instanceof NoPicture) return void (going.has(key) && (going.delete(key), change(key, { is: "not", why: "This picture is damaged, so what the camera wrote in it, such as the place, cannot be taken out. In a ZIP file it goes up as it is." })));
    // A folder is dropped as if it were a file.
    return void (going.has(key) && (going.delete(key), change(key, { is: "not", why: "It cannot be read. A folder goes up as an archive, such as a ZIP file." })));
  }
  // One that this browser has no room to draw goes up all the same.
  // What only some browsers draw becomes what all of them do, and says nothing any more of where it was taken.
  const jpeg = isHeic(bytes) ? await asJpeg(bytes, file.type).catch(() => undefined) : undefined;
  // One that this server would not take any more stays as it was chosen.
  if (jpeg && jpeg.length <= most!) (bytes = jpeg), change(key, { name: `${name.replace(/\.[^.]*$/, "")}.jpg`, size: jpeg.length });
  const picture = await drawn(bytes, bytes === jpeg ? "image/jpeg" : file.type).catch(() => undefined);
  if (picture) change(key, { looks: picture.looks });
  const small = picture?.small;
  const prints = { whole: await print(bytes), ...(small && { small: await print(small) }) };
  // It can have been stopped meanwhile.
  if (!going.has(key)) return;
  going.set(key, { ...one, bytes, small, prints, may_show: mayShowPlace(bytes, name, file.type) });
  change(key, { size: bytes.length });
  await sends(key);
}

/** Sends what the server does not have of one yet. */
export async function goOn(key: string): Promise<void> {
  if (!going.has(key)) return;
  change(key, { is: "goes", why: "" });
  await inTurn(() => sends(key));
}

async function sends(key: string): Promise<void> {
  const one = going.get(key);
  if (!one) return;
  const { store, bytes, small, prints, over, then } = one;
  const { team_ref } = store;
  let tries = 0;
  let most = PIECE;
  const send = async (all: Uint8Array, print: string, isSmall: boolean): Promise<Omit<Added, "name"> | undefined> => {
    for (let at = isSmall ? 0 : (uploads.find((one) => one.key === key)?.sent ?? 0); ; ) {
      try {
        const piece = all.subarray(at, at + most);
        const began = Date.now();
        const signal = AbortSignal.any([over.signal, AbortSignal.timeout(60_000)]);
        const answer = await ask("file", { team_ref, upload: key, size: all.length, print, at, bytes: in64(piece), ...(isSmall && { small: true }) }, signal);
        tries = 0;
        if (over.signal.aborted) return undefined;
        at = answer.here;
        if (Date.now() - began < FAST) most = Math.min(MOST_PIECE, most * 2);
        if (!isSmall) change(key, { sent: at });
        if (answer.file) return answer.file;
      } catch (error) {
        if (over.signal.aborted) return undefined;
        if (!(error instanceof Failed) || !error.retryable || error.code === "rate_limited" || ++tries >= TRIES) throw error;
        // On a slow line a smaller one arrives in time.
        most = Math.max(LEAST_PIECE, most / 2);
        await new Promise((over) => setTimeout(over, error.wait ?? 500 * 2 ** tries));
      }
    }
  };
  try {
    // The small one first: what the server says of the picture then has it.
    if (small && !(await send(small, prints.small!, true))) return;
    const file = await send(bytes, prints.whole, false);
    const { name, looks: drawn } = uploads.find((one) => one.key === key) ?? {};
    if (!file || name === undefined) return;
    if (drawn) looks.set(file.id, drawn.url);
    stop(key);
    then({ ...file, name, ...(one.may_show && { may_show: true }) });
  } catch (error) {
    if (error instanceof Failed && error.code === "rate_limited") {
      change(key, { is: "waits", why: sentence(error) });
      setTimeout(() => uploads.some((one) => one.key === key && one.is === "waits") && void goOn(key), error.wait ?? 60_000);
    } else if (error instanceof Failed && error.retryable) {
      const { sent = 0 } = uploads.find((one) => one.key === key) ?? {};
      change(key, { is: "off", why: `It broke off at ${partOf(sent, bytes.length)} %.` });
    } else if (error instanceof Failed && error.reason === "not_on") {
      // The owner turned them off since the page was loaded.
      const all = uploads.filter((one) => one.team_ref === team_ref && one.is !== "not");
      for (const { key } of all) stop(key);
      store.say(`Files were turned off for you, so ${all.length === 1 ? `${all[0]!.name} was` : `${all.length} files were`} not added.`, false);
      trialEnded(team_ref, "files");
    } else {
      going.delete(key);
      change(key, { is: "not", why: sentence(error) });
    }
  }
}
export const partOf = (sent: number, size: number): number => (size === 0 ? 0 : Math.floor((100 * sent) / size));

/** The network is back. */
globalThis.addEventListener?.("online", () => {
  for (const { key, is } of uploads) if (is === "off") void goOn(key);
});
