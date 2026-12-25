// What the pages before the board are put together from. They are made without React: a page of a few words is there at once.

import { PRODUCT } from "../product.ts";
import { drawing, fromOurs, type Draws } from "./drawing.ts";

type Part = Node | string;

/** An element with its text and its children: nothing of anybody's is ever read as HTML. */
export function made<Tag extends keyof HTMLElementTagNameMap>(tag: Tag, content: Part | Part[] = [], of: Partial<HTMLElementTagNameMap[Tag]> = {}): HTMLElementTagNameMap[Tag] {
  const element = Object.assign(document.createElement(tag), of);
  element.append(...[content].flat());
  return element;
}

const MARK = `<svg xmlns="http://www.w3.org/2000/svg" class="our-mark" viewBox="0 0 20 20" aria-hidden="true"><rect width="20" height="20" rx="5" class="field"/><rect x="4" y="5" width="5" height="10" rx="1.25" class="card-of-it"/><rect x="11" y="5" width="5" height="10" rx="1.25" class="card-of-it"/><path d="M6.5 11.5h6m-2-2 2 2-2 2" class="hand-over"/></svg>`;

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

/** Shows a page in the place of the one before, says its title to whoever hears the page, and leaves the keyboard at its start. */
export function show({ title, lead, who, draws, place, body = [], small = [] }: Page): void {
  document.title = `${title} · ${PRODUCT}`;
  const heading = made("h1", title, { tabIndex: -1 });
  const words = made("div", [
    ...(who ? [made("p", [disc(who.name), who.says], { className: "who" })] : []),
    heading,
    ...(lead === undefined ? [] : [made("p", lead, { className: "lead" })]),
  ], { className: "words" });
  const sheet = made("div", [words, ...body, ...(small.length > 0 ? [made("div", small.map((text) => made("p", text, { className: "fine" })), { className: "small-print" })] : [])], { className: "sheet" });
  const main = made("main", [made("div", [made("p", [fromOurs(MARK), PRODUCT], { className: "name" }), sheet], { className: "side-of" }), drawing(draws, place)], { className: "door" });
  const app = document.getElementById("app")!;
  const isFirst = !app.querySelector("main");
  app.replaceChildren(main);
  // A page that comes by a button takes the keyboard with it. The first one was opened by its address, which every reader says.
  if (!isFirst) heading.focus();
}

export type Deed = [text: string, act: () => unknown];

/** One thing to do, and at most a second. What one throws is said under them. */
export function deeds(first: Deed, ...others: Deed[]): HTMLElement {
  const said = made("p", "", { className: "went-wrong" });
  said.setAttribute("role", "alert");
  const buttons = [first, ...others].map(([text, act], at) =>
    made("button", text, { type: "button", className: at === 0 ? "first" : "second", onclick: () => void does(act, buttons, said) }));
  return made("div", [made("div", buttons, { className: "deeds" }), said]);
}

/** Does what a button is for: none can be pressed again meanwhile, and why it was not done is said. */
export async function does(act: () => unknown, buttons: HTMLButtonElement[], said: HTMLElement): Promise<void> {
  const had = document.activeElement;
  for (const button of buttons) button.disabled = true;
  said.textContent = "";
  try {
    await act();
  } catch (error) {
    said.textContent = error instanceof Error ? error.message : String(error);
  }
  for (const button of buttons) button.disabled = false;
  // A button that cannot be pressed loses the keyboard.
  if (had instanceof HTMLElement && had.isConnected && document.activeElement === document.body) had.focus();
}

export const bold = (text: string): HTMLElement => made("b", text);
export const day = (time: string): string => new Date(time).toLocaleString(undefined, { dateStyle: "long", timeStyle: "short" });
