// What makes the app quick, each said once, when somebody has gone the long way a few times. The three are found again with the keys.

import { useEffect, useState, useSyncExternalStore, type ReactNode } from "react";
import { away, isDue, isShown, onOwn, type Quick } from "../core/once.ts";
import { useStarOf } from "./bar.tsx";
import { Keys } from "./commands.tsx";
import { Icon, type IconName } from "./icons.tsx";
import { isFor, useOnce } from "./once.ts";
import { useSide, whereStars, type Side } from "./sidebar.ts";
import { useLastShown, useTeam } from "./team.tsx";
import { useWhere } from "./ui.tsx";

const QUICK: Record<Quick, { icon: IconName; says: ReactNode | ((side: Side) => ReactNode) }> = {
  menu: { icon: "menu", says: <>There is a quicker way: <Keys keys="mod+k" /> finds any work item, and does whatever you can do here.</> },
  keys: { icon: "keys", says: <>Point at a card and press a key: <Keys keys="]" /> moves it on, <Keys keys="i" /> makes it yours, <Keys keys="m" /> comments. <Keys keys="?" /> shows them all.</> },
  stars: { icon: "star", says: (side) => <>You come to this filter often. With a star it stands {whereStars(side)}.</> },
};

/** So long, in milliseconds, one is due before it is on the page. */
const SETTLES = 500;

/**
 * What is said, where it is due, and one at a time. It is heard as well, once, and does not take the focus. It stands where the
 * app tells of things, so that neither lies over the other.
 */
export function Hints() {
  const { me, store } = useTeam();
  const account = me.account.id;
  const { page, item, release } = useWhere();
  const star = useStarOf();
  const side = useSide();
  const isEmpty = useLastShown().items.length === 0;
  const [isWelcomed] = useOnce("welcome");
  const isAway = useSyncExternalStore(away.subscribe, () => (["menu", "keys", "stars"] as const).filter((what) => away.has(store.team_ref, what)).join());
  // Nothing else is asked beside the welcome, nor over a work item or a release that is open.
  const isQuiet = (item ?? release) !== undefined || isEmpty || (page === "home" && !isWelcomed);
  const here: Quick[] = isQuiet ? [] : ["menu", ...(page === "board" ? ["keys" as const] : []), ...(star ? ["stars" as const] : [])];
  const of = (what: Quick) => (what === "stars" ? star?.to : undefined);
  const due = useSyncExternalStore(onOwn, () => here.find((what) => isFor(what) && !isAway.split(",").includes(what) && isDue(account, what, of(what))));
  const to = due && of(due);
  // A press that makes one due also leads somewhere, where it may have no place.
  const [on, setOn] = useState<Quick>();
  const [heard, setHeard] = useState<Quick>();
  useEffect(() => {
    if (!due) return;
    let isOn = false;
    const timer = setTimeout(() => {
      isOn = true;
      setOn(due);
      isShown(account, due, to);
    }, SETTLES);
    return () => {
      clearTimeout(timer);
      if (isOn) setHeard(due);
      setOn(undefined);
    };
  }, [account, due, to]);
  // The button goes with what it puts away, and the focus goes on at the page.
  const done = (act: () => void) => () => (act(), document.getElementById("main")?.focus({ preventScroll: true }));
  const says = due && QUICK[due].says;
  return (
    <div className="hints" aria-live={due && due === heard ? "off" : "polite"}>
      {due && due === on && (
        <aside className="hint" role="note" aria-label="A quicker way">
          <Icon is={QUICK[due].icon} />
          <p>{typeof says === "function" ? says(side) : says}</p>
          {due === "stars" && <button type="button" className="first" onClick={done(() => star!.toggle())}>Star it</button>}
          <button type="button" onClick={done(() => away.put(store.team_ref, due))}>Got it</button>
        </aside>
      )}
    </div>
  );
}
