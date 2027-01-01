// One release, beside the page of its project: when it came out, what its notes say, and the work it carried. It opens from where it is named.

import { Fragment, useEffect, useRef, useSyncExternalStore, type ReactNode } from "react";
import type { Project, Release, ReleaseGoal, ReleaseName, Work } from "../shapes.ts";
import { countsOf, inWords } from "../core/view.ts";
import { unwrapped } from "../core/marks.ts";
import { inTool, releaseThere, textOf } from "../core/elsewhere.ts";
import { beforeIt, dayOf, listed, releaseName } from "../core/project.ts";
import { Icon } from "./icons.tsx";
import { called, ItemMark, numbered } from "./looks.tsx";
import { Marks } from "./marks.tsx";
import { isYou } from "./decision.tsx";
import { useProject } from "./project.tsx";
import { useShown, useTeam } from "./team.tsx";
import { addressOf, useOpenItem, useWhere } from "./ui.tsx";

/** What a link that opens a release has: its address, and what the focus comes back to it by. */
export function useToRelease(): (id: string) => { href: string; "data-release": string; onClick: (event: React.MouseEvent) => void } {
  const open = useOpenItem();
  return (id) => ({ href: open.address(addressOf(id)), "data-release": id, onClick: (event) => open.click(event, addressOf(id)) });
}

export function ReleaseLink({ one }: { one: ReleaseName }) {
  const to = useToRelease();
  return <a className="quiet-link how-much" {...to(one.id)}>{releaseName(one)}</a>;
}

/** Several as a sentence has them, as `listed` does with names alone. */
export const listedOf = (all: readonly ReactNode[]): ReactNode =>
  all.map((one, nth) => <Fragment key={nth}>{nth > 0 && (nth === all.length - 1 ? " and " : ", ")}{one}</Fragment>);

export const ReleaseLinks = ({ all }: { all: readonly ReleaseName[] }): ReactNode => listedOf(all.map((one) => <ReleaseLink one={one} />));

export function OneRelease({ id }: { id: string }) {
  const { project: here } = useWhere();
  const shown = useShown();
  const open = useOpenItem();
  // Its address can stand on another page than its project's.
  const of = here ?? shown.projects?.find(({ releases }) => releases?.some((one) => one.id === id))?.id;
  const project = useProject(of);
  const one = project?.releases.find((one) => one.id === id && !one.dropped);
  const isReading = !!of && project === undefined;
  const name = project && one && `${project.name} ${releaseName(one)}`;
  const panel = useRef<HTMLElement>(null);
  useEffect(() => {
    panel.current?.focus({ preventScroll: true });
    panel.current?.querySelector(".body")?.scrollTo(0, 0);
  }, [id]);
  return (
    <aside ref={panel} className="beside release" tabIndex={-1} aria-label={name ? `Release ${name}` : "Release"}>
      <header>
        <span className="number">Release</span>
        <span className="space" />
        <button type="button" className="quiet-act" aria-label="Hide this panel" title="Hide this panel (Esc)" onClick={() => open.go(undefined)}><Icon is="hide" /></button>
      </header>
      <div className="body">
        {project && one ? <Whole project={project} one={one} name={name!} /> : isReading ? <p className="quiet" role="status">Reading the release…</p> : (
          <>
            <h1>The board has no such release</h1>
            <p>It was dropped, or the link has lost its end on the way. Nothing else is gone from this board.</p>
            <button type="button" onClick={() => open.go(undefined)}>{here ? "To the project" : "Hide this"}</button>
          </>
        )}
      </div>
    </aside>
  );
}

function Whole({ project, one, name }: { project: Project; one: Release; name: string }) {
  const all = (one.published ? one.carried : one.planned) ?? [];
  const goals = one.roadmap ?? [];
  const work = all.filter(({ id }) => !goals.some((goal) => goal.id === id));
  const alone = work.filter(({ id }) => !goals.some((goal) => goal.work?.includes(id)));
  const none = !one.published ? "No work is in it yet." : one.without?.length && !one.unsaid?.length ? "It carried none of the work that was to go out with it." : "Nobody wrote down which work it carried.";
  const says = one.published ? "What it carried" : "What is to go out with it";
  // Epics have no order, and so none was the one before.
  const before = one.epic ? [] : beforeIt(project, one);
  const there = one.elsewhere;
  return (
    <>
      <div className="its-name">
        <h1>{one.epic ? releaseName(one) : name}</h1>
        <p className="quiet">{one.published ? `Came out on ${dayOf(one.published)}` : "Not out yet"}{there && <>. {releaseThere(there, one.name, project.name)}{there.link && <>, <a className="quiet-link how-much" href={there.link} target="_blank" rel="noopener noreferrer">open it {inTool(there.tool)}</a></>}</>}</p>
      </div>
      {there?.name && <p className="whole-name"><b>{there.name}</b></p>}
      {one.has_notes && <Notes key={one.id} of={one} />}
      <section className="part" aria-label={says}>
        <header><h2>{says} {work.length > 0 && <span className="quiet">{work.length}</span>}</h2></header>
        {all.length === 0 && <p className="nothing quiet">{none}</p>}
        {goals.map((goal) => <Under key={goal.id} goal={goal} work={work.filter(({ id }) => goal.work?.includes(id))} isOut={!!one.published} />)}
        {alone.length > 0 && (
          <div className="lines in-goal" {...(goals.length > 0 && { role: "group", "aria-label": "Under no roadmap item" })}>
            {goals.length > 0 && <p className="quiet no-goal">Under no roadmap item</p>}
            <Lines work={alone} />
          </div>
        )}
      </section>
      {before.length > 0 && <p className="quiet">The {before.length === 1 ? "one" : "ones"} before: <ReleaseLinks all={before} />{before.length === 1 && `, ${dayOf(before[0]!.published!)}`}</p>}
    </>
  );
}

/** A roadmap item with its work in the release, and how far that is. */
function Under({ goal, work, isOut }: { goal: ReleaseGoal; work: Work[]; isOut: boolean }) {
  const shown = useShown();
  const open = useOpenItem();
  const item = shown.byId.get(goal.id);
  const counts = countsOf(work.flatMap(({ id }) => shown.byId.get(id) ?? []));
  const title = item?.title ?? goal.title;
  const { more = 0, unsaid = 0 } = goal;
  const none = shown.items.some((one) => !one.kind && one.roadmap === goal.id) ? "None of its work is in this release" : "Nothing under it";
  const were = unsaid === 1 ? "it was" : "they were";
  const says = work.length === 0 ? [unsaid === 0 ? none : "Nobody has said whether its finished work was in this release"] : [
    isOut ? `${work.length} done` : inWords(counts),
    more > 0 && `${more} more under it ${more === 1 ? "is" : "are"} not in this release`,
    unsaid > 0 && `Nobody has said of ${unsaid} more whether ${were}${more > 0 ? "" : " in this release"}`,
  ];
  return (
    <div className="lines in-goal" role="group" aria-label={title}>
      <a className="goal-of" href={open.address(goal.id)} data-id={goal.id} onClick={(event) => open.click(event, goal.id)}>
        <span className="title"><span className="number">{item ? numbered(item) : goal.number}</span> {title}</span>
        {!isOut && work.length > 0 && <progress max={work.length} value={counts.done} aria-hidden="true" />}
        <span className="quiet">{says.filter(Boolean).join(". ")}</span>
      </a>
      {work.length > 0 && <Lines work={work} />}
    </div>
  );
}

function Lines({ work }: { work: Work[] }) {
  const shown = useShown();
  const open = useOpenItem();
  return (
    <ul>
      {work.map((one) => {
        const { id, title } = one;
        const item = shown.byId.get(id);
        return (
          <li key={id}>
            <a href={open.address(id)} data-id={id} onClick={(event) => open.click(event, id)}>
              {item && <ItemMark shown={shown} item={item} />}<span className="number">{numbered(item ?? one)}</span><span className="title">{item?.title ?? title}</span>
            </a>
          </li>
        );
      })}
    </ul>
  );
}

/** What the project's page says only that it has. Notes are written with the command, and so is settled there which of two stand. */
function Notes({ of: { id, name, elsewhere } }: { of: Release }) {
  const { store } = useTeam();
  const shown = useShown();
  useEffect(() => store.openedNotes(id), [store, id]);
  const notes = useSyncExternalStore(store.subscribe, () => store.notesOf(id));
  if (!notes) return <p className="quiet" role="status">Reading its notes…</p>;
  const others = [...new Set(notes.beside?.map(({ by, by_id }) => (isYou(shown, by_id) ? "You" : (called(shown, by) ?? "Somebody"))))];
  const who = [...others.filter((one) => one === "You"), ...others.filter((one) => one !== "You")];
  const text = elsewhere ? textOf(elsewhere, name, notes.text) : notes.text;
  if (who.length === 0 && !text) return null;
  return (
    <section className="notes" aria-label="Its notes">
      {who.length > 0 && <p className="quiet">{listed(who)} wrote other notes at the same time. {notes.beside!.length === 1 ? "Both" : "All"} are kept until somebody says which ones stand.</p>}
      {text && <Marks text={unwrapped(text)} level={2} />}
    </section>
  );
}
