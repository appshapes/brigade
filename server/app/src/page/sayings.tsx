// What sessions say of their work: on an open work item in progress, and on the page People for each person.

import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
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
  const since = from && <>In {listName(shown, item.list)} since <span className="day">{day(from)}</span></>;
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

/** How many sessions a person has on the roster now, and what each says. Nothing stands there for somebody with none. */
export function SessionsOf({ id, name }: { id: string; name: string }) {
  const shown = useShown();
  const open = useOpenItem();
  const now = useNow();
  const [isOpen, setOpen] = useState(false);
  const list = useId();
  const said = sayingsOf(shown, id);
  if (said.length === 0) return null;
  const keyOf = namer();
  return (
    <>
      <span className="folds-it">
        <button type="button" className="plain quiet small" aria-expanded={isOpen} aria-controls={isOpen ? list : undefined} onClick={() => setOpen(!isOpen)}>
          {said.length} {said.length === 1 ? "session" : "sessions"}<span className="said"> of {name}</span><Icon is={isOpen ? "open" : "next"} />
        </button>
      </span>
      {isOpen && (
        <ul id={list} className="its-sessions" aria-label={`What the sessions of ${name} say`}>
          {said.map((one) => {
            const works = one.on.flatMap((work) => shown.byId.get(work) ?? []);
            return (
              <li key={keyOf(one)}>
                <p className={one.text ? undefined : "quiet"}>{one.text ? `“${one.text}”` : "says nothing"}</p>
                {(works.length > 0 || one.at) && (
                  <span className="quiet small">
                    {works.map((work, nth) => (
                      <Fragment key={work.id}>{nth > 0 && ", "}<a href={open.address(work.id)} data-id={work.id} onClick={(event) => open.click(event, work.id)}>{numbered(work)} {work.title}</a></Fragment>
                    ))}
                    {works.length > 0 && one.at && " · "}{one.at && <Ago at={one.at} now={now} />}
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
