// What the pages before the board are put together from. They are made without React: a page of a few words is there at once.

import { MARK, MARK_BOX } from "../mark.ts";
import { PRODUCT } from "../product.ts";
import { drawing, fromOurs, type Draws } from "./drawing.ts";

type Part = Node | string;

/** An element with its text and its children: nothing of anybody's is ever read as HTML. */
export function made<Tag extends keyof HTMLElementTagNameMap>(tag: Tag, content: Part | Part[] = [], of: Partial<HTMLElementTagNameMap[Tag]> = {}): HTMLElementTagNameMap[Tag] {
  const element = Object.assign(document.createElement(tag), of);
  element.append(...[content].flat());
  return element;
}

const ourMark = (): Element =>
  fromOurs(`<svg xmlns="http://www.w3.org/2000/svg" class="our-mark" viewBox="${MARK_BOX}" aria-hidden="true">${MARK.map(([tag, of]) => `<${tag} ${Object.entries(of).map(([name, is]) => `${name}="${is}"`).join(" ")}/>`).join("")}</svg>`);

export interface Page {
  title: string;
  /** Under the title: what this is, or what happened. */
  lead?: Part | Part[] | undefined;
  /** Over it: whoever invites, or is signed in. */
  who?: { name: string; says: string } | undefined;
  draws: Draws;
  /** Whose place the drawing has. */
  place?: string | undefined;
  body?: Node[] | undefined;
  small?: (Part | Part[])[] | undefined;
}

const letter = (name: string): string => [...name.trim()][0]?.toUpperCase() ?? "";
const disc = (name: string): HTMLElement => {
  const face = made("span", letter(name), { className: "disc" });
  face.setAttribute("aria-hidden", "true");
  return face;
};

/** A page: its words, and the board beside them. */
export function pageOf({ title, lead, who, draws, place, body = [], small = [] }: Page): HTMLElement {
  const heading = made("h1", title, { tabIndex: -1 });
  // Whoever hears the page hears what it says with its title.
  if (lead !== undefined) heading.setAttribute("aria-describedby", "lead");
  const words = made("div", [
    ...(who ? [made("p", [disc(who.name), who.says], { className: "who" })] : []),
    heading,
    ...(lead === undefined ? [] : [made("p", lead, { className: "lead", id: "lead" })]),
  ], { className: "words" });
  const sheet = made("div", [words, ...body, ...(small.length > 0 ? [made("div", small.map((text) => made("p", text, { className: "fine" })), { className: "small-print" })] : [])], { className: "sheet" });
  return made("main", [made("div", [made("p", [ourMark(), PRODUCT], { className: "name" }), sheet], { className: "side-of" }), drawing(draws, place)], { className: "door" });
}

/** Shows a page in the place of the one before, says its title to whoever hears the page, and leaves the keyboard at its start. */
export function show(page: Page, at: Element = document.getElementById("app")!): void {
  document.title = `${page.title} · ${PRODUCT}`;
  const made = pageOf(page);
  at.replaceChildren(made);
  // The page was empty until now, or was another one: whoever hears it hears its title, and the keyboard goes on from there.
  made.querySelector("h1")!.focus();
}

/** What one gives as text is said, as what went wrong is. */
export type Deed = [text: string, act: () => unknown];

/** One thing to do, and at most a second. What one throws is said under them. */
export function deeds(first: Deed | HTMLElement, ...others: (Deed | HTMLElement)[]): HTMLElement {
  const said = made("p", "", { className: "fine" });
  said.setAttribute("role", "alert");
  const buttons: HTMLButtonElement[] = [];
  const all = [first, ...others].map((one, at) => {
    const className = at === 0 ? "first" : "second";
    if (one instanceof HTMLElement) return Object.assign(one, { className });
    const button = made("button", one[0], { type: "button", className, onclick: () => void does(one[1], buttons, said) });
    buttons.push(button);
    return button;
  });
  return made("div", [made("div", all, { className: "deeds" }), said]);
}

/** Does what a button is for: none can be pressed again meanwhile, and why it was not done is said. */
export async function does(act: () => unknown, buttons: HTMLButtonElement[], said: HTMLElement): Promise<void> {
  const had = document.activeElement;
  for (const button of buttons) button.disabled = true;
  said.textContent = "";
  try {
    const done = await act();
    said.classList.remove("went-wrong");
    if (typeof done === "string") said.textContent = done;
  } catch (error) {
    said.classList.add("went-wrong");
    said.textContent = error instanceof Error ? error.message : String(error);
  }
  for (const button of buttons) button.disabled = false;
  // A button that cannot be pressed loses the keyboard.
  if (had instanceof HTMLElement && had.isConnected && document.activeElement === document.body) had.focus();
}

export const bold = (text: string): HTMLElement => made("b", text);
/** What copies a text, and says that it did. */
export const copies = (label: string, text: string): Deed => [label, async () => {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    throw new Error("The browser did not copy it. Mark it and copy it yourself.");
  }
  return "It is copied.";
}];

export const day = (time: string): string => new Date(time).toLocaleString(undefined, { dateStyle: "long", timeStyle: "short" });

/** What somebody wrote and has not sent: the page says of each text that it is safe, or that it is nowhere but here. */
export interface Mine {
  texts: string[];
  isOnlyHere: boolean;
  /** There is a text in this browser, and nobody has said yet who is here: it may be somebody else's, and is not shown. */
  isSomebodys?: boolean;
}
const CHECK = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" aria-hidden="true"><path d="m3.25 8.4 3.1 3.1 6.4-7"/></svg>';
export function keptCard({ texts, isOnlyHere }: Mine): HTMLElement[] {
  if (texts.length === 0) return [];
  const title = made("h2", isOnlyHere ? "On this page only" : [fromOurs(CHECK), "Kept in this browser"]);
  // One that is longer than its box is read on with the keyboard.
  return [made("section", [title, ...texts.map((text) => made("pre", text, { tabIndex: 0 }))], { className: `kept-card${isOnlyHere ? " only-here" : ""}` })];
}

let wait = 5000;
/** When something was opened last because there was an answer. */
let openedAt = 0;
/**
 * Asks again by itself, a little later each time, and as soon as the browser is back in the network: `asks` until it is answered, and
 * then `opens` what was not there. It ends with the page it stands on. When what was opened did not come either, `asks` is told that it
 * is again, and the wait goes on from what it was: this page is not made anew every few seconds under whoever reads it.
 */
export function tries(asks: (isAgain: boolean) => Promise<unknown>, opens: () => unknown, says: (seconds: number) => string): { line: HTMLElement; now: () => Promise<void> } {
  const text = made("span");
  const line = made("p", [made("i"), text], { className: "fine trying" });
  const isAgain = Date.now() - openedAt < 2 * 60_000;
  if (!isAgain) wait = 5000;
  let at = Date.now() + wait;
  let isAsking = false;
  const write = () => (text.textContent = says(Math.max(1, Math.ceil((at - Date.now()) / 1000))));
  const now = async () => {
    if (isAsking) return;
    isAsking = true;
    text.textContent = "We are trying now.";
    try {
      await asks(isAgain);
    } catch {
      wait = Math.min(wait * 2, 60_000);
      at = Date.now() + wait;
      write();
      throw new Error("There is no answer yet.");
    } finally {
      isAsking = false;
    }
    end();
    // Another page may stand here by now.
    if (!line.isConnected) return;
    openedAt = Date.now();
    wait = Math.min(wait * 2, 60_000);
    opens();
  };
  const byItself = () => {
    if (!line.isConnected) return end();
    if (isAsking) return;
    if (Date.now() >= at) return void now().catch(() => {});
    write();
  };
  const back = () => line.isConnected && void now().catch(() => {});
  const timer = setInterval(byItself, 1000);
  addEventListener("online", back);
  const end = () => {
    clearInterval(timer);
    removeEventListener("online", back);
  };
  write();
  return { line, now };
}
