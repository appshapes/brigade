// What was refused goes back to the form it was written in: the way there, and why it was refused, which stands in the form while that is open.

import { useLayoutEffect, type ReactNode } from "react";
import { isDecided } from "../core/acts.ts";
import { ofProject, onProject } from "../core/named.ts";
import { requirementOf } from "../core/project.ts";
import type { Store } from "../core/store.ts";
import { isRenamed } from "../core/texts.ts";
import { Icon } from "./icons.tsx";
import { read, useTelling, type Refused } from "./stores.ts";
import { useTeam } from "./team.tsx";
import type { Over } from "./ui.tsx";

/** The form that something refused was written in, or none: it was written on the page, or only chosen. */
export function formOf(store: Store, { store: its, notice: { act, draft, kind, several } }: Refused): Over | undefined {
  if (its !== store || kind !== "refused" || several !== undefined) return undefined;
  switch (act?.do) {
    case "add":
      // The requirement that it was added for is written after it, and is no part of what was refused.
      return { is: "add", ...(draft && { serves: draft }) };
    case "add-project":
      return { is: "add-project" };
    case "edit":
      return isRenamed(act) ? { is: "rename-project", id: store.now(act.id) } : undefined;
    case "add-requirement":
      return { is: "add-requirement", project: onProject(store.now(act.project))!.project };
    case "mark-requirement": {
      const id = store.now(act.id);
      // What was said for a release that somebody is asked about is written where that is answered.
      const asked = draft && requirementOf(store.shown?.pages, id)?.one.coming?.find(({ since }) => since && "releases" in since && since.releases.join() === draft);
      return { is: "mark", id, of: asked ? asked.version : undefined };
    }
    case "withdraw-decision":
      return { is: "withdraw", id: store.now(act.id), version: act.version };
    case "add-decision":
      return { is: isDecided(act) ? "decide" : "ask", id: store.now(act.id) };
    default:
      return undefined;
  }
}

/** What tells two forms of one kind apart. What is said of a requirement for a release has a form, and a draft, of its own. */
const about = (store: Store, form: Over, draft: string | undefined): string => {
  const on = "id" in form ? store.now(form.id) : form.is === "add-requirement" ? store.now(ofProject(form.project)) : "";
  return [form.is, on, "version" in form ? store.now(form.version) : "", (form.is === "mark" && draft) || ""].join(" ");
};

/** Says which refusals the form tells of that is open, for as long as it does: they stand nowhere else then. */
export function useToldHere(here: Refused[]): void {
  const keys = here.map(({ key }) => key).join(" ");
  useLayoutEffect(() => {
    if (!keys) return;
    read.inForm(keys.split(" ").map(Number));
    return () => read.inForm([]);
  }, [keys]);
}

/** For a form: why what was sent from it before was refused. `again` is for when it is sent once more. */
export function useRefusedHere(form: Over, what = "This was not done.", draft?: string): { why: ReactNode; again: () => void; tells: (one: Refused) => boolean } {
  const { store } = useTeam();
  const tells = (one: Refused) => {
    const its = formOf(store, one);
    return !!its && about(store, its, one.notice.draft) === about(store, form, draft);
  };
  const here = useTelling().refused.filter(tells);
  useToldHere(here);
  return {
    tells,
    // What could not go back into the form is nowhere but there.
    again: () => here.forEach(({ key, written }) => written.length === 0 && read.refused(key)),
    why: here.map(({ key, notice, written }) => (
      <div key={key} className="refused" role="alert">
        <div>
          <p><b>{what}</b> {notice.text}</p>
          {written.length > 0 && <p>This is what you wrote. Copy it before you put this away.</p>}
          {written.map((text, at) => <pre key={at} tabIndex={0}>{text}</pre>)}
        </div>
        <button
          type="button" className="quiet-act" aria-label="I have read this" title="I have read this"
          onClick={({ currentTarget }) => (currentTarget.closest("dialog")?.querySelector<HTMLElement>("[data-first], textarea, input")?.focus(), read.refused(key))}
        ><Icon is="close" /></button>
      </div>
    )),
  };
}
