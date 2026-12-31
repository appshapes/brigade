// The team's own picture: left of its name in place of Brigade's mark, in the list of a person's teams, and on People, where the owner sets it.

import { useLayoutEffect, useRef, useState, useSyncExternalStore, type ChangeEvent, type ReactNode } from "react";
import { sentence } from "../core/ask.ts";
import { isUndrawn, onPictures, pictureOf, setPicture } from "../core/pictures.ts";
import { Dialog } from "./dialog.tsx";
import { Mark } from "./icons.tsx";
import { useShown, wasAnOwners } from "./team.tsx";
import { useWhere } from "./ui.tsx";

/** The square that the server keeps, in pixels: as large on a sharp screen as it is ever shown. */
const SIDE = 128;
/** What is smaller is blurred, and what is wider or higher by more than this is too small to see in a square. */
const [LEAST, MOST_WIDE] = [64, 1.5];
const MOST_BYTES = 20 << 20;
/** A larger picture is made this small before it is looked at: no browser draws one of any size. */
const LOOKED_AT = 1024;
/** From this many characters on the picture goes as a JPEG. */
const LONG = 30_000;

const usePicture = (team: string): string | undefined => useSyncExternalStore(onPictures, () => pictureOf(team));

function Picture({ url, large, other }: { url: string | undefined; large?: boolean; other: ReactNode }) {
  if (url === undefined) return other;
  // Its place is kept while it is on its way.
  if (!url) return <i className="team-picture coming" aria-hidden="true" />;
  return <i className={large ? "team-picture large" : "team-picture"} aria-hidden="true"><img src={url} alt="" decoding="sync" draggable={false} onError={() => isUndrawn(url)} /></i>;
}

export const TeamMark = ({ team }: { team: string }) => <Picture url={usePicture(team)} other={<Mark />} />;

export function TeamInList({ team, name }: { team: string; name: string }) {
  const parts = name.split(/[\s._-]+/).filter(Boolean);
  const letters = parts.length > 1 ? [parts[0], parts.at(-1)].map((part) => [...part!][0]) : [...(parts[0] ?? name)].slice(0, 2);
  return <Picture url={usePicture(team) || undefined} other={<i className="team-picture letters" aria-hidden="true">{letters.join("").toUpperCase()}</i>} />;
}

/** Brigade's mark, for a team whose picture stands where the mark was. */
export const MarkBeside = ({ team }: { team: string }) => usePicture(team) !== undefined && <Mark />;

/** The pictures as the tab has them, so that whoever goes back to a team sees its own at once. */
const onTabs = new Map<string, string>();

/** A picture with the corners of Brigade's own icon, which it stands beside: 3.52 of 16. Always a PNG, because a JPEG has no clear corners. */
async function onTab(url: string): Promise<string> {
  const picture = new Image();
  // Not by `decode()`: in a tab that nobody looks at, Chromium lets that wait until somebody does, and the picture is for such a tab.
  await new Promise((loads, fails) => Object.assign(picture, { onload: loads, onerror: fails, src: url }));
  const canvas = Object.assign(document.createElement("canvas"), { width: SIDE, height: SIDE });
  const context = canvas.getContext("2d")!;
  context.roundRect(0, 0, SIDE, SIDE, SIDE * 0.22);
  context.clip();
  context.drawImage(picture, 0, 0, SIDE, SIDE);
  const icon = canvas.toDataURL("image/png");
  onTabs.set(url, icon);
  return icon;
}

/** The browser's tab shows the team's picture for as long as the team is shown. Else it has the page's own icons, which are Brigade's mark. */
export function useTabIcon(team: string, isShown: boolean): void {
  const url = usePicture(team);
  useLayoutEffect(() => {
    if (!isShown || !url) return;
    let ends: (() => void) | undefined;
    let isOver = false;
    const shows = (href: string): void => {
      // It may come when another team is open, or none.
      if (isOver) return;
      // A browser takes the one of the size that it likes best, so the others go meanwhile.
      const own = [...document.head.querySelectorAll('link[rel="icon"]')];
      const its = Object.assign(document.createElement("link"), { rel: "icon", type: "image/png", href });
      for (const one of own) one.remove();
      document.head.append(its);
      ends = () => its.replaceWith(...own);
    };
    const had = onTabs.get(url);
    if (had) shows(had);
    // One that cannot be drawn leaves the mark, here as beside the team's name.
    else onTab(url).then(shows, () => undefined);
    return () => {
      isOver = true;
      ends?.();
    };
  }, [url, isShown]);
}

type Made = { url: string } | { no: string };

/** The small square of what was chosen, or why there is none. */
async function squareOf(file: File): Promise<Made> {
  // By how it begins: the browser goes by its name alone.
  const begins = [...new Uint8Array(await file.slice(0, 4).arrayBuffer().catch(() => new ArrayBuffer()))].join(" ");
  if (begins !== "137 80 78 71" && !begins.startsWith("255 216 255")) return { no: "Choose a PNG or a JPEG." };
  if (file.size > MOST_BYTES) return { no: "This file is larger than 20 MB. Choose a smaller one." };
  const picture = await createImageBitmap(file).catch(() => undefined);
  if (!picture) return { no: "This file could not be read as a picture. Choose another one." };
  const by = Math.min(1, LOOKED_AT / Math.max(picture.width, picture.height));
  const canvas = (width: number, height: number) => {
    const context = Object.assign(document.createElement("canvas"), { width, height }).getContext("2d", { willReadFrequently: true })!;
    context.imageSmoothingQuality = "high";
    return context;
  };
  const whole = canvas(Math.max(1, Math.round(picture.width * by)), Math.max(1, Math.round(picture.height * by)));
  const { width, height } = whole.canvas;
  whole.drawImage(picture, 0, 0, width, height);
  picture.close();
  const { data } = whole.getImageData(0, 0, width, height);
  // What there is to see of it, how light that is, and how much of it is clear.
  let [left, top, right, bottom, light, seen, clear] = [width, height, -1, -1, 0, 0, 0];
  for (let y = 0, i = 0; y < height; y++) for (let x = 0; x < width; x++, i += 4) {
    const alpha = data[i + 3]!;
    // The rim of one that is drawn half a pixel off is half clear, and is no clear ground.
    if (alpha < 100) clear++;
    if (alpha < 16) continue;
    [left, right, top, bottom] = [Math.min(left, x), Math.max(right, x), Math.min(top, y), Math.max(bottom, y)];
    light += ((0.2126 * data[i]! + 0.7152 * data[i + 1]! + 0.0722 * data[i + 2]!) / 255) * alpha;
    seen += alpha;
  }
  if (!seen) return { no: "There is nothing to see in this picture. Choose another one." };
  const [wide, high] = [right - left + 1, bottom - top + 1];
  const [longer, shorter] = [Math.max(wide, high), Math.min(wide, high)];
  if (Math.round(longer / by) < LEAST) return { no: `This picture is ${Math.round(longer / by)} pixels large. It has to have at least ${LEAST}, or it is blurred on a sharp screen. Choose a larger one.` };
  if (longer / shorter > MOST_WIDE) return { no: `This picture is too ${wide > high ? "wide" : "high"}: beside the team’s name there is room for a small square. Choose the sign alone, without the words.` };
  // The colour at its corner: the first that is whole on the way from there to the middle, because corners can be round and a rim half clear.
  const inward = Array.from({ length: Math.floor(shorter / 2) }, (_, step) => ((top + step) * width + left + step) * 4);
  // Two further than that: the outermost whole one can still have a little of the rim's colour in it.
  const first = inward.findIndex((i) => data[i + 3]! >= 250);
  const own = first < 0 ? undefined : inward[Math.min(first + 2, inward.length - 1)];
  const isClear = clear > 0.02 * width * height || own === undefined;
  const small = canvas(SIDE, SIDE);
  // One with no ground of its own gets one for good: dark under a light picture, white under any other.
  small.fillStyle = !isClear ? `rgb(${data[own!]} ${data[own! + 1]} ${data[own! + 2]})` : light / seen > 0.6 ? "#13315c" : "#ffffff";
  small.fillRect(0, 0, SIDE, SIDE);
  const scale = (isClear ? SIDE * 0.8 : SIDE) / longer;
  const [w, h] = [wide * scale, high * scale];
  small.drawImage(whole.canvas, left, top, wide, high, (SIDE - w) / 2, (SIDE - h) / 2, w, h);
  const png = small.canvas.toDataURL("image/png");
  return { url: png.length > LONG ? small.canvas.toDataURL("image/jpeg", 0.9) : png };
}

/** The owner's part of People. */
export function TeamPicture() {
  const team = useWhere().team!;
  const { team_name } = useShown();
  const now = usePicture(team);
  const file = useRef<HTMLInputElement>(null);
  const [made, setMade] = useState<Made>();
  const [error, setError] = useState("");
  const [isSending, setSending] = useState(false);
  const chooses = useRef<HTMLButtonElement>(null);
  // While one is on its way, no other is chosen: its answer would be taken for the other's.
  const choose = () => isSending || file.current!.click();
  const sets = async (url: string | undefined) => {
    if (isSending) return;
    const sent = made;
    setSending(true);
    setError("");
    try {
      await setPicture(team, url);
      // Another one may be shown by now, whose file took its time.
      setMade((now) => (now === sent ? undefined : now));
      // The button that took it away has gone with it. Whoever is elsewhere by now stays there.
      if (!url && document.activeElement === document.body) chooses.current?.focus();
    } catch (error) {
      if (!wasAnOwners(team, error)) setError(sentence(error));
    } finally {
      setSending(false);
    }
  };
  const chosen = async ({ target }: ChangeEvent<HTMLInputElement>) => {
    const one = target.files?.[0];
    // The same file can be chosen again.
    target.value = "";
    if (!one) return;
    setError("");
    setMade(await squareOf(one));
  };
  const url = made && "url" in made ? made.url : undefined;
  return (
    <section>
      <h2>The team’s picture</h2>
      <p className="quiet">It stands left of the team’s name, for everybody in the team. {now ? "Only owners can change it." : "While there is none, Brigade’s mark stands there. Only owners can set it."}</p>
      {error && !made && <p role="alert" className="warn">{error}</p>}
      <ul className="settings its-picture">
        <li>
          <Picture url={now} large other={<i className="large-mark"><Mark /></i>} />
          <span>
            <span className="cut">{now ? team_name : "No picture"}</span>
            <span className="small quiet">Works best: a square PNG, 512 by 512 pixels, your logo without its words.</span>
          </span>
          <span className="space" />
          <button ref={chooses} type="button" aria-haspopup="dialog" aria-disabled={isSending} onClick={choose}>{now ? "Replace…" : "Choose a picture…"}</button>
          {now && <button type="button" aria-disabled={isSending} onClick={() => void sets(undefined)}>Take it away</button>}
        </li>
      </ul>
      <input ref={file} type="file" hidden aria-label="The team’s picture" accept="image/png,image/jpeg" onChange={(event) => void chosen(event)} />
      {made && (
        <Dialog key={url ? "fits" : "no"} label="The team’s picture" close={() => (setMade(undefined), setError(""))}>
          <h2>{url ? "This is how it will stand" : "This picture does not fit"}</h2>
          {"no" in made ? <p role="alert">{made.no}</p> : (
            <div className="as-it-stands">
              {(["light", "dark"] as const).map((scheme) => <span key={scheme} className={`in-${scheme}`}><Picture url={url} other={<Mark />} /><b className="cut">{team_name}</b></span>)}
            </div>
          )}
          {error && <p role="alert" className="warn">{error}</p>}
          <div className="acts">
            {url ? (
              <>
                <button type="button" aria-disabled={isSending} onClick={choose}>Choose another…</button>
                <button type="button" className="first" data-first aria-disabled={isSending} onClick={() => void sets(url)}>Use this picture</button>
              </>
            ) : (
              <>
                <button type="button" onClick={() => setMade(undefined)}>Leave it</button>
                <button type="button" className="first" data-first onClick={choose}>Choose another…</button>
              </>
            )}
          </div>
        </Dialog>
      )}
    </section>
  );
}
