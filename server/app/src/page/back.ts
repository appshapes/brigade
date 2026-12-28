// A work item that was opened beside a page gives the focus back to the page when it is closed.

import { useEffect, useRef } from "react";
import { useTeam } from "./team.tsx";
import { useWhere } from "./ui.tsx";

type From = { link: HTMLElement; id: string; row: string | undefined };

/**
 * The focus goes to the link that opened it, or to another one of the same work item where that is gone. Stepped on to another
 * from there, it goes to that one's. What is given back is for a page's `onFocus` and `onClick`: the link that had it last, or was pressed.
 */
export function useFocusBack(): (at: Element) => void {
  const { store } = useTeam();
  const { item: beside } = useWhere();
  const was = useRef(beside);
  const opened = useRef<From>(undefined);
  useEffect(() => {
    const closed = was.current;
    was.current = beside;
    if (!closed || beside || document.activeElement !== document.body) return;
    const from = opened.current && store.now(opened.current.id) === store.now(closed) ? opened.current : undefined;
    // What waits stands on a project's page twice, and one of the two is not drawn.
    const isDrawn = (one: HTMLElement | undefined) => !!one && one.isConnected && one.getClientRects().length > 0;
    const drawn = (which: string, within: Document | HTMLElement | null) => [...(within?.querySelectorAll<HTMLElement>(`${which}:not(.beside *)`) ?? [])].find(isDrawn);
    // Its line can be one of several in the meantime, which are folded.
    const link = (id: string, within: Document | HTMLElement | null) =>
      drawn(`a[data-id="${CSS.escape(store.now(id))}"]`, within) || drawn(`button[data-holds~="${CSS.escape(store.now(id))}"]`, within);
    const row = from?.row ? document.getElementById(from.row) : null;
    const to = (isDrawn(from?.link) && from!.link) || (from && link(from.id, row)) || link(closed, document) || row || (isDrawn(opened.current?.link) && opened.current!.link);
    if (!to) return;
    to.focus({ preventScroll: true });
    to.scrollIntoView({ block: "nearest" });
  }, [beside, store]);
  return (at) => {
    const link = at.closest<HTMLElement>("a[data-id]");
    opened.current = link ? { link, id: link.dataset.id!, row: link.closest("[data-requirement]")?.id } : undefined;
  };
}
