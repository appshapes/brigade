// What stands in the place of the board when there is none to show: the pages of `door/wrong.ts`, with what this person wrote and has
// not sent.

import { Component, useEffect, useLayoutEffect, useRef, useSyncExternalStore, type ReactNode } from "react";
import { ask, Failed } from "../core/ask.ts";
import { show, type Mine, type Page } from "../door/parts.ts";
import { answers, failed, stopped, told } from "../door/wrong.ts";
import { isOnlyHere, isSomebodys, useUnanswered } from "./drafts.ts";
import { leaveNothing, useTelling } from "./stores.ts";

/** What is shown is another one with another `is`, or when what is written changes. */
export function Wrong({ is, page, isAnothers = false }: { is: string; page: (mine: Mine) => Page; isAnothers?: boolean }) {
  const at = useRef<HTMLDivElement>(null);
  const drafts = useUnanswered();
  const { refused } = useTelling();
  const texts = isAnothers ? [] : [...new Set([...drafts, ...refused.flatMap(({ written }) => written)])];
  const mine: Mine = { texts, isOnlyHere: isOnlyHere(), isSomebodys: !isAnothers && isSomebodys() };
  useLayoutEffect(() => show(page(mine), at.current!), [is, JSON.stringify(mine)]);
  return <div ref={at} className="instead" />;
}

const follows = (tell: () => void): (() => void) => {
  for (const name of ["online", "offline"]) addEventListener(name, tell);
  return () => ["online", "offline"].forEach((name) => removeEventListener(name, tell));
};

/** What was asked for did not come. An error that is no answer of the server's is this page's own. */
export function DidNotCome({ error, again, team_ref }: { error: unknown; again: () => void; team_ref?: string | undefined }) {
  const isOnline = useSyncExternalStore(follows, () => navigator.onLine);
  const wasOnline = useRef(isOnline);
  useEffect(() => {
    // The page is another one once the connection is back, and that one waits before it asks.
    if (isOnline && !wasOnline.current) void answers("me", {}).then(again, () => {});
    wasOnline.current = isOnline;
  }, [isOnline]);
  if (!(error instanceof Failed)) return <Stopped error={error} />;
  return <Wrong is={`failed ${isOnline} ${error.code} ${error.message}`} page={(mine) => failed(error, { asks: (isAgain) => (isAgain && team_ref ? answers("board", { team_ref }) : answers("me", {})), again, mine })} />;
}

export async function signOut(): Promise<void> {
  await ask("sign-out", { everywhere: false });
  leaveNothing();
  location.assign("/app/sign-in");
}

function Stopped({ error }: { error: unknown }) {
  return <Wrong is="stopped" page={(mine) => stopped(told(error), mine)} />;
}

/** Nothing that breaks on a page leaves it empty. */
export class Unbroken extends Component<{ children: ReactNode }, { broke?: { error: unknown } }> {
  override state: { broke?: { error: unknown } } = {};
  static getDerivedStateFromError = (error: unknown) => ({ broke: { error } });
  override render() {
    return this.state.broke ? <Stopped error={this.state.broke.error} /> : this.props.children;
  }
}
