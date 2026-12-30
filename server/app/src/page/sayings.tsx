// What sessions say of their work: on an open work item in progress, and on the page People for each person.

import { useRouterState } from "@tanstack/react-router";
import { Fragment, useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type FocusEvent, type MouseEvent } from "react";
import type { Item, ItemWhole, Saying } from "../shapes.ts";
import { dayOf } from "../core/project.ts";
import { agoOf, nearDay, sayingsOf, sayingsOn, sessionOf } from "../core/sayings.ts";
import { isInProgress } from "../core/view.ts";
import { Icon } from "./icons.tsx";
import { listName, numbered } from "./looks.tsx";
import { useShown } from "./team.tsx";
import { useOpenItem } from "./ui.tsx";

/** How many stand there at once. */
const MOST = 3;

/** The time, and again each minute: a page can stay open for a day. */
function useNow(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 60_000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

const Ago = ({ at, now }: { at: string; now: number }) => (
  <time dateTime={at} title={new Date(at).toLocaleString(undefined, { dateStyle: "long", timeStyle: "short" })}>{agoOf(at, now)}</time>
);

/** Names each sentence for React: two sessions of one person can say the same, and nothing tells them apart. */
function namer(): (one: Saying) => string {
  const keys = new Map<string, number>();
  return ({ by, by_id, text }) => {
    const key = `${by_id ?? by} ${text}`;
    keys.set(key, (keys.get(key) ?? 0) + 1);
    return `${key} ${keys.get(key)}`;
  };
}

export function Sayings({ item, whole }: { item: Item; whole: ItemWhole | null | undefined }) {
  const shown = useShown();
  const now = useNow();
  const [all, setAll] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  // Who asks for the rest with a key goes on at the first that was not there.
  useLayoutEffect(() => {
    if (all) list.current?.querySelectorAll("li")[MOST]?.focus();
  }, [all]);
  // Both come with the rest of the work item, so that nothing below them moves.
  if (whole === undefined || item.kind || !isInProgress(shown, item)) return null;
  const said = sayingsOn(shown.sayings, item.id);
  const day = (at: string) => nearDay(at, now) ?? dayOf(at);
  const from = whole?.list === item.list ? whole.in_progress_since : undefined;
  const since = from && <>In “{listName(shown, item.list)}” since <span className="day">{day(from)}</span></>;
  if (said.length === 0) {
    if (!from) return null;
    const last = day(item.updated_at);
    return <p className="at-work quiet small">{since}{last !== day(from) && <>, last change <span className="day">{last}</span></>}</p>;
  }
  const some = all ? said : said.slice(0, MOST);
  const isOne = said.length === 1;
  const keyOf = namer();
  return (
    <section className="at-work" aria-label={isOne ? "What a session says of it" : "What sessions say of it"}>
      <ul ref={list}>
        {some.map((one) => (
          <li key={keyOf(one)} tabIndex={-1}>
            <Icon is="session" />
            <p>“{one.text}”</p>
            <span className="quiet small">
              {sessionOf(shown, one)}{one.at && <>, <Ago at={one.at} now={now} /></>}{isOne && since && <> · {since}</>}
            </span>
          </li>
        ))}
      </ul>
      {some.length < said.length && <button type="button" className="plain more" onClick={() => setAll(true)}>Show {said.length - some.length} more<Icon is="open" /></button>}
      {!isOne && since && <p className="quiet small since">{since}</p>}
    </section>
  );
}

/** How the page People was left: whose sessions were open, and the work item that was pressed, in which sentence of whose. */
interface Left {
  open: Set<string>;
  pressed?: { id: string; said: string; work: string } | undefined;
}
/** By its place in the browser's history: somebody who goes back finds it as it was, and somebody who comes to it afresh does not. */
const lefts = new Map<string, Left>();

function useLeft(): Left {
  const place = useRouterState({ select: ({ location }) => location.state.__TSR_key ?? "" });
  // The place is the page's own from its first moment: it is another by the time that the page goes.
  const [left] = useState(() => {
    const had = lefts.get(place) ?? { open: new Set() };
    lefts.set(place, had);
    return had;
  });
  return left;
}

/** How many sessions a person has on the roster now, and what each says. Nothing stands there for somebody with none. */
export function SessionsOf({ id, name }: { id: string; name: string }) {
  const shown = useShown();
  const open = useOpenItem();
  const now = useNow();
  const left = useLeft();
  const [isOpen, setOpen] = useState(() => left.open.has(id));
  const list = useId();
  const button = useRef<HTMLButtonElement>(null);
  // Puts the focus on the link of a work item, in the sentence that had it, in another one, or on the count: whichever is there.
  const back = useCallback((work: string | undefined, said?: string) => {
    const main = document.getElementById("main");
    if (![document.body, main].includes(document.activeElement as HTMLElement)) return;
    const links = [...(document.getElementById(list)?.querySelectorAll<HTMLElement>("a[data-id]") ?? [])].filter((link) => link.dataset.id === work);
    const to = links.find((link) => link.closest("li")?.dataset.said === said) ?? links[0] ?? button.current;
    (to ?? main)?.focus({ preventScroll: true });
    to?.scrollIntoView({ block: "nearest" });
  }, [list]);
  useEffect(() => {
    if (left.pressed?.id === id) back(left.pressed.work, left.pressed.said);
  }, [left, id, back]);
  // A sentence that is said anew is another row, and takes the link away that had the focus.
  const had = useRef<HTMLElement>(undefined);
  useLayoutEffect(() => {
    const gone = had.current;
    if (!gone || gone.isConnected) return;
    had.current = undefined;
    back(gone.dataset.id);
  });
  const keeps = {
    onFocus: ({ target }: FocusEvent<HTMLElement>) => void (had.current = target),
    onBlur: ({ target }: FocusEvent<HTMLElement>) => target.isConnected && (had.current = undefined),
  };
  const said = sayingsOf(shown, id);
  if (said.length === 0) return null;
  const keyOf = namer();
  const fold = () => {
    if (isOpen) left.open.delete(id);
    else left.open.add(id);
    setOpen(!isOpen);
  };
  return (
    <>
      <span className="folds-it">
        <button ref={button} type="button" className="plain quiet small" aria-expanded={isOpen} aria-controls={isOpen ? list : undefined} onClick={fold} {...keeps}>
          {said.length} {said.length === 1 ? "session" : "sessions"}<span className="said"> of {name}</span><Icon is={isOpen ? "open" : "next"} />
        </button>
      </span>
      {isOpen && (
        <ul id={list} className="its-sessions" aria-label={`What the sessions of ${name} say`} {...keeps}>
          {said.map((one) => {
            const works = one.on.flatMap((work) => shown.byId.get(work) ?? []);
            const key = keyOf(one);
            const click = (event: MouseEvent, work: string) => {
              left.pressed = { id, said: key, work };
              open.click(event, work);
            };
            return (
              <li key={key} data-said={key}>
                <p className={one.text ? undefined : "quiet"}>{one.text ? `“${one.text}”` : "says nothing"}</p>
                {(works.length > 0 || one.at) && (
                  <span className={one.many ? "quiet small many" : "quiet small"}>
                    {one.at && <Ago at={one.at} now={now} />}{works.length > 0 && one.at && " ·\u00a0"}
                    {works.map((work, nth) => (
                      <Fragment key={work.id}>
                        {nth > 0 && ", "}
                        <a href={open.address(work.id)} data-id={work.id} title={one.many ? work.title : undefined} onClick={(event) => click(event, work.id)}>
                          {numbered(work)}{one.many ? <span className="said"> {work.title}</span> : ` ${work.title}`}
                        </a>
                      </Fragment>
                    ))}
                  </span>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </>
  );
}
