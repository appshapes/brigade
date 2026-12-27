// What the sessions at an open work item in progress say of it, and since when it is in its list.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Item, ItemWhole, Saying } from "../shapes.ts";
import { dayOf } from "../core/project.ts";
import { agoOf, nearDay, sayingsOn, sessionOf } from "../core/sayings.ts";
import { isInProgress } from "../core/view.ts";
import { Icon } from "./icons.tsx";
import { listName } from "./looks.tsx";
import { useShown } from "./team.tsx";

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
  const keys = new Map<string, number>();
  const keyOf = ({ by, by_id, text }: Saying) => {
    const key = `${by_id ?? by} ${text}`;
    keys.set(key, (keys.get(key) ?? 0) + 1);
    return `${key} ${keys.get(key)}`;
  };
  return (
    <section className="at-work" aria-label={isOne ? "What a session says of it" : "What sessions say of it"}>
      <ul ref={list}>
        {some.map((one) => (
          <li key={keyOf(one)} tabIndex={-1}>
            <Icon is="session" />
            <p>“{one.text}”</p>
            <span className="quiet small">
              {sessionOf(shown, one)}{one.at && <>, <time dateTime={one.at} title={new Date(one.at).toLocaleString(undefined, { dateStyle: "long", timeStyle: "short" })}>{agoOf(one.at, now)}</time></>}{isOne && since && <> · {since}</>}
            </span>
          </li>
        ))}
      </ul>
      {some.length < said.length && <button type="button" className="plain more" onClick={() => setAll(true)}>Show {said.length - some.length} more<Icon is="open" /></button>}
      {!isOne && since && <p className="quiet small since">{since}</p>}
    </section>
  );
}
