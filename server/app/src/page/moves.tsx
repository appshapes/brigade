// A card that goes to another place is seen to go. The page is as it will be at once: what is drawn on the way is laid over it,
// and nothing waits for it.

import { Component, type ReactNode, type RefObject } from "react";
import type { Column, View } from "../core/view.ts";

/** More that go to another list in one change than this are just there: nobody follows so many. */
const FOLLOWED = 8;

interface Drawn {
  card: HTMLElement;
  box: DOMRect;
  list: string | undefined;
  /** How far its list was scrolled. */
  scrolled: number;
}

interface Before {
  drawn: Map<string, Drawn>;
  /** Those that have another list or another place now. */
  gone: Set<string>;
  /** The one that was let go: it can come from anywhere, and any other stays over the lists. */
  from?: string | undefined;
}

interface Props {
  root: RefObject<HTMLElement | null>;
  all: Column[];
  view: View;
  /** The card that is held, if one is. */
  held: string | undefined;
  /** Where a card was let go, from which it goes on. */
  dropped: RefObject<{ id: string; card: HTMLElement } | undefined>;
  children: ReactNode;
}

interface At {
  list: string;
  place: string;
  index: number;
}
const places = (all: Column[]): Map<string, At> =>
  new Map(all.flatMap(({ list, items }) => items.map(({ id, place }, index) => [id, { list: list.key, place, index }] as const)));
const isInOrder = (one: Props, other: Props): boolean =>
  one.all === other.all ||
  (one.all.length === other.all.length &&
    one.all.every(({ list, items }, at) => {
      const now = other.all[at]!;
      return list.key === now.list.key && items.length === now.items.length && items.every(({ id }, at) => id === now.items[at]!.id);
    }));

/** A class, because only one is asked before the page changes. */
export class Moves extends Component<Props> {
  private going = new Map<string, () => void>();
  /** The copies of cards that are between two lists: a list cuts off what leaves it. */
  private copies = new Map<string, HTMLElement>();
  private over: HTMLElement | undefined;
  /** What nobody has seen change yet: it is drawn with the next frame, when the lists have scrolled as well. */
  private next: Before | undefined;
  private frame = 0;

  override getSnapshotBeforeUpdate(was: Props): Before | null {
    const { held, view, all } = this.props;
    const letGo = was.held !== undefined && held === undefined;
    // While a card is held the others make room for it by themselves.
    if (held !== undefined || was.view !== view) return this.forget();
    if (!letGo && isInOrder(was, this.props)) return null;
    const { current: root } = this.props.root;
    // Behind an open work item that stands alone nobody sees the lists, and a card on its way would be drawn over it.
    const isUnseen = document.hidden || (root !== null && getComputedStyle(root).visibility === "hidden");
    if (isUnseen || matchMedia("(prefers-reduced-motion: reduce)").matches) return this.forget();
    const [before, now] = [places(was.all), places(all)];
    const gone = new Set<string>();
    let others = 0;
    for (const { list, items } of all) {
      const moved = items.filter(({ id, place }) => before.has(id) && (before.get(id)!.list !== list.key || before.get(id)!.place !== place));
      others += moved.filter(({ id }) => before.get(id)!.list !== list.key).length;
      // Where the place says nothing, as with the last changed first, it is the one that went furthest: those that make room
      // for it go one step. Of two that change places it is the one that goes up.
      const steps = moved.length > 0 ? [] : items.filter(({ id }) => before.has(id)).map(({ id }) => ({ id, by: now.get(id)!.index - before.get(id)!.index }));
      const most = steps.reduce((most, { by }) => Math.max(most, Math.abs(by)), 0);
      for (const { id } of moved) gone.add(id);
      for (const { id, by } of steps) if (most > 0 && Math.abs(by) === most && (most > 1 || by < 0)) gone.add(id);
    }
    if (others > FOLLOWED) return this.forget();
    // Of two changes before one frame the first says where the cards are seen to be.
    if (this.next && !letGo) return { drawn: this.next.drawn, gone: new Set([...this.next.gone, ...gone]), from: this.next.from };
    const drawn = this.drawn();
    for (const [id, card] of this.copies) drawn.set(id, { card, box: card.getBoundingClientRect(), list: undefined, scrolled: 0 });
    const { current: dropped } = this.props.dropped;
    if (letGo && dropped) drawn.set(dropped.id, { card: dropped.card, box: dropped.card.getBoundingClientRect(), list: undefined, scrolled: 0 });
    return { drawn, gone, from: letGo ? dropped?.id : undefined };
  }

  override componentDidUpdate(_: Props, __: unknown, before: Before | null): void {
    if (before) {
      if (!this.next) {
        // A frame from here on comes after that of `useWanted`, which this change may have asked for.
        queueMicrotask(() => {
          this.frame = requestAnimationFrame(() => {
            const next = this.next;
            this.next = undefined;
            if (next) this.go(next);
          });
        });
      }
      this.next = before;
    }
    if (this.props.held === undefined) this.props.dropped.current?.card.remove();
  }

  override componentWillUnmount(): void {
    this.forget();
    cancelAnimationFrame(this.frame);
    for (const stop of [...this.going.values()]) stop();
    this.over?.remove();
  }

  override render(): ReactNode {
    return this.props.children;
  }

  private forget(): null {
    if (this.next) this.next = { drawn: new Map(), gone: new Set() };
    return null;
  }

  /** The cards that somebody sees, and the names of the lists between them. */
  private drawn(): Map<string, Drawn> {
    const drawn = new Map<string, Drawn>();
    for (const card of this.props.root.current?.querySelectorAll<HTMLElement>("[data-id], .rows h2") ?? []) {
      const list = card.closest<HTMLElement>("[data-list]")?.dataset.list;
      const { scrollTop: scrolled } = card.closest(".cards, .rows")!;
      drawn.set(card.dataset.id ?? `list ${list}`, { card, box: card.getBoundingClientRect(), list, scrolled });
    }
    return drawn;
  }

  private go({ drawn: before, gone, from }: Before): void {
    const root = this.props.root.current;
    if (!root) return;
    for (const stop of [...this.going.values()]) stop();
    const [takes = "", ...as] = getComputedStyle(root).getPropertyValue("--moves").trim().split(" ");
    const timing = { duration: parseFloat(takes) * (takes.endsWith("ms") ? 1 : 1000), easing: as.join(" ") };
    const now = this.drawn();
    for (const [id, { card, box, list, scrolled }] of before) {
      const is = now.get(id);
      const isRow = is?.card.closest(".rows");
      if (is && (is.list === list || (isRow && list !== undefined))) {
        // A list that is somewhere else by now takes its cards with it, and cuts off what is beside it.
        // So does one that scrolled meanwhile, but for the card that went: that one goes from where it was seen.
        const y = box.top - is.box.top + (gone.has(id) ? 0 : scrolled - is.scrolled);
        if (Math.abs(y) < 1) continue;
        // The one that goes is over those that make room for it.
        const line = is.card.parentElement!;
        if (gone.has(id)) line.setAttribute("data-goes", "");
        this.run(id, is.card.animate([{ transform: `translateY(${y}px)` }, { transform: "none" }], timing), () => line.removeAttribute("data-goes"));
        continue;
      }
      // Between two lists, or out of sight in its own.
      if (list !== undefined && (!gone.has(id) || !this.isSeen(box, this.scroller(list)))) continue;
      const to = is ? this.seenAt(is) : this.edge(id, box);
      if (to) this.fly(id, is?.card ?? card, is?.card, box, to, timing, id === from);
    }
  }

  /** Whether a card is in sight there: more are drawn than are seen. */
  private isSeen(box: DOMRect, scroller: HTMLElement | null | undefined): boolean {
    const seen = scroller?.getBoundingClientRect();
    return !!seen && box.bottom > seen.top && box.top < seen.bottom;
  }

  private scroller(list: string): HTMLElement | null | undefined {
    const root = this.props.root.current;
    return root?.querySelector<HTMLElement>(".rows") ?? root?.querySelector<HTMLElement>(`[data-list="${CSS.escape(list)}"] .cards`);
  }

  /** The place of a card, or the edge of its list behind which it is. */
  private seenAt({ card, box, list }: Drawn): { left: number; top: number; gone: boolean } | undefined {
    const seen = (card.closest<HTMLElement>(".cards, .rows") ?? (list ? this.scroller(list) : undefined))?.getBoundingClientRect();
    if (!seen) return undefined;
    if (box.top >= seen.bottom) return { left: box.left, top: seen.bottom, gone: true };
    if (box.bottom <= seen.top) return { left: box.left, top: seen.top - box.height, gone: true };
    return { left: box.left, top: box.top, gone: false };
  }

  /** Where a card goes whose place is so far up or down that it is not on the page. */
  private edge(id: string, box: DOMRect): { left: number; top: number; gone: boolean } | undefined {
    const column = this.props.all.find(({ items }) => items.some((item) => item.id === id));
    const scroller = column && this.scroller(column.list.key);
    if (!scroller) return undefined;
    const seen = scroller.getBoundingClientRect();
    const near = [...scroller.querySelectorAll<HTMLElement>("[data-id]")].find((card) => this.isSeen(card.getBoundingClientRect(), scroller));
    const order = this.props.all.flatMap(({ items }) => items.map((item) => item.id));
    const isAbove = !!near && order.indexOf(id) < order.indexOf(near.dataset.id!);
    return { left: near?.getBoundingClientRect().left ?? seen.left, top: isAbove ? seen.top - box.height : seen.bottom, gone: true };
  }

  private fly(id: string, card: HTMLElement, real: HTMLElement | undefined, from: DOMRect, to: { left: number; top: number; gone: boolean }, timing: KeyframeAnimationOptions, isFrom: boolean): void {
    const copy = card.cloneNode(true) as HTMLElement;
    copy.removeAttribute("data-id");
    copy.removeAttribute("href");
    copy.classList.remove("ghost");
    copy.querySelector(".why")?.remove();
    copy.classList.add("going");
    copy.setAttribute("aria-hidden", "true");
    copy.tabIndex = -1;
    copy.style.transform = "";
    copy.style.width = `${from.width}px`;
    if (!this.over) document.body.append((this.over = Object.assign(document.createElement("div"), { className: "flight" })));
    const lists = this.props.root.current!.getBoundingClientRect();
    this.over.style.clipPath = isFrom ? "" : `inset(${lists.top}px ${innerWidth - lists.right}px ${innerHeight - lists.bottom}px ${lists.left}px)`;
    this.over.append(copy);
    this.copies.set(id, copy);
    const at = ({ left, top }: { left: number; top: number }) => `translate(${left}px, ${top}px)`;
    const flight = copy.animate([{ transform: at(from), opacity: 1 }, { transform: at(to), opacity: to.gone ? 0 : 1 }], { ...timing, fill: "forwards" });
    const waits = real?.animate([{ opacity: 0 }, { opacity: 0 }], timing);
    this.run(id, flight, () => {
      waits?.cancel();
      copy.remove();
      this.copies.delete(id);
    });
  }

  private run(id: string, animation: Animation, then: () => void): void {
    const stop = () => {
      if (this.going.get(id) !== stop) return;
      this.going.delete(id);
      animation.onfinish = null;
      animation.cancel();
      then();
    };
    this.going.set(id, stop);
    animation.onfinish = stop;
  }
}
