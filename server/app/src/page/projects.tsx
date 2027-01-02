// Every project of the team: how each stands, and below them all that waits for an answer, by what caused the question.

import { useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { flushSync } from "react-dom";
import type { Project, ProjectRow } from "../shapes.ts";
import { answerTo, asksOf, follow, grouped, headOf, isOfProject, linesOf, othersOf, saysOf, toAnswer, yesTo, type Group, type Line } from "../core/answers.ts";
import { ofProject, onProject } from "../core/named.ts";
import { dayOf, isToAnswer, labelOf, listed, nextOf, released, releaseName, releasesOf, requirementOf, standingOf, type Standing } from "../core/project.ts";
import type { Shown } from "../core/store.ts";
import { isInProgress, roadmapOf } from "../core/view.ts";
import { useRows } from "./aim.ts";
import { Empty, isPlain } from "./bar.tsx";
import { atOf } from "./dialog.tsx";
import { News } from "./home.tsx";
import { numbered, whose } from "./looks.tsx";
import { areConfirmed, Part } from "./project.tsx";
import { countWords, inFull, Sign } from "./requirement.tsx";
import { useLastShown, useTeam, When } from "./team.tsx";
import { useStaysNear } from "./focus.ts";
import { useReads, useToProject, useUi, useWhere } from "./ui.tsx";

/** So many of a group are on the page until somebody asks for the others. */
const FIRST = 6;

export function ProjectsPage(): ReactNode {
  const shown = useLastShown();
  const ui = useUi();
  const page = useRef<HTMLDivElement>(null);
  const onKeyDown = useRows(page);
  const rows = shown.projects ?? [];
  useReads(rows.map(({ id }) => ofProject(id)));
  const { lines, count, late, take } = useToAnswer(shown);
  const { store } = useTeam();
  useLayoutEffect(() => {
    store.named_doubts = lines && new Map(lines.filter(({ isOver }) => !isOver).map(({ id, causes }) => [id, causes]));
    return () => void (store.named_doubts = undefined);
  }, [store, lines]);
  if (rows.length === 0) {
    return (
      <div className="page">
        <h1 className="said">Projects</h1>
        <Empty icon="page" title="What does the team make?">
          <p className="quiet">A project says what a product is to do, and which of it is so already. Each stands here with how far it is.</p>
          <button type="button" className="first" onClick={() => ui.setOver({ is: "add-project" })}>Add the first project</button>
        </Empty>
      </div>
    );
  }
  return (
    <div className="page projects" ref={page} onKeyDown={onKeyDown}>
      <h1 className="said">Projects</h1>
      <News late={late} take={take} />
      <section className="part" aria-label="How each project stands">
        <ul className="lines">{rows.map((row) => <Stands key={row.id} shown={shown} row={row} />)}</ul>
      </section>
      <Part name="To answer" count={lines && count > 0 ? count : undefined}>
        {!lines ? <p className="nothing quiet" role="status">Reading the projects…</p>
          : lines.length === 0 ? <p className="nothing quiet">Nothing waits for an answer.</p>
          : grouped(lines).map((group) => <Asked key={group.key} shown={shown} group={group} />)}
      </Part>
    </div>
  );
}

/** What waits, once every project was read: nothing on the page moves for what somebody else does, or for an answer that is given here. */
function useToAnswer(shown: Shown): { lines: Line[] | undefined; count: number; late: number; take: () => void } {
  const { store } = useTeam();
  const rows = shown.projects ?? [];
  const isRead = rows.every(({ id }) => shown.pages.has(id) || store.isMissing(ofProject(id)));
  const all = useMemo(() => toAnswer((shown.projects ?? []).flatMap(({ id }) => shown.pages.get(id) ?? [])), [shown]);
  const [taken, setTaken] = useState<Line[]>();
  const { lines, news } = follow(taken ?? [], all);
  const isAway = document.visibilityState !== "visible";
  // Where no line stands there is none to move, and what the page says of that is no longer true.
  const isBehind = lines.length === 0 ? news > 0 : isAway && (news > 0 || lines.some(({ isOver }) => isOver));
  const next = !taken ? (isRead ? linesOf(all) : undefined) : isBehind ? linesOf(all, taken) : lines;
  if (next !== taken) setTaken(next);
  const [, again] = useReducer((times: number) => times + 1, 0);
  useEffect(() => {
    document.addEventListener("visibilitychange", again);
    return () => document.removeEventListener("visibilitychange", again);
  }, []);
  return { lines: next, count: all.length, late: taken && !isBehind ? news : 0, take: () => setTaken(linesOf(all, lines)) };
}

const COUNTED: Standing[] = ["holds", "in_part", "not_yet", "no_longer", "awaits", "unsaid"];

/** How many requirements stand in each way: by the page that was read, which has what is done here at once, else by the board's own row. */
function countsOf(row: ProjectRow, page: Project | undefined): [Standing, number][] {
  const { holds, in_part, does_not_hold, no_longer = 0, awaits = 0, unsaid } = row;
  const counts: Partial<Record<Standing, number>> = { holds, in_part, not_yet: does_not_hold - no_longer, no_longer, awaits, unsaid: unsaid - awaits };
  return COUNTED.flatMap((is) => {
    const count = page ? page.requirements.filter((one) => standingOf(page, one) === is).length : counts[is]!;
    return count > 0 ? [[is, count]] : [];
  });
}

function Stands({ shown, row }: { shown: Shown; row: ProjectRow }) {
  const page = shown.pages.get(row.id);
  const counts = countsOf(row, page);
  const answers = page?.requirements.filter((one) => isToAnswer(page, one)).length ?? 0;
  const { last } = released({ releases: row.releases ?? [] });
  const next = nextOf(row.releases ?? []);
  const [now, ...others] = roadmapOf(shown).parts.now.filter(({ in_project }) => in_project === row.id);
  // Work that is under no roadmap item is in progress as well.
  const isAtWork = shown.items.some((item) => item.in_project === row.id && isInProgress(shown, item));
  const about: ReactNode[] = [
    last.length > 0 ? `Released: ${listed(last.map(releaseName))}` : "No release yet",
    ...(typeof next === "number" ? [`Next: ${next} releases`] : next.length > 0 ? [`Next: ${listed(next.map(releaseName))}`] : []),
    ...(now ? [<>Now: {numbered(now)} <span className="of-now" data-title={now.title}><span>{now.title}</span></span>{others.length > 0 && ` and\u00a0${others.length}\u00a0more`}</>] : isAtWork ? [] : ["Nothing is in progress"]),
  ];
  return (
    <li>
      <To project={row.id} className="standing">
        <span className="title">{row.name}</span>
        {answers > 0 && <span className="small to-answer">{answers} to answer</span>}
        <span className="counts small">{counts.length === 0 ? <span className="quiet">No requirement yet</span> : counts.map(([is, count]) => <span key={is}><Sign is={is} />{countWords(is, count)}</span>)}</span>
        <span className="quiet small released-now">{about.map((words, nth) => <span key={nth}>{nth > 0 && <span className="between"> · </span>}{words}</span>)}</span>
      </To>
    </li>
  );
}

/** A row that leads to a project, or to a requirement on its page. */
function To({ project, requirement, className, children }: { project: string; requirement?: string; className?: string; children: ReactNode }) {
  const { team } = useWhere();
  const to = useToProject();
  const way = `projects/${project}${requirement ? `#${requirement}` : ""}`;
  const go = (event: MouseEvent) => {
    if (!isPlain(event)) return;
    event.preventDefault();
    to(project, requirement);
  };
  return <a href={`/app/${team}/${way}`} data-way={way} className={className} onClick={go}>{children}</a>;
}

/** What one thing put to the question: each with its answer, and one answer for all of them once all are on the page. */
function Asked({ shown, group }: { shown: Shown; group: Group }) {
  const { answerAll } = useTeam();
  const [isWhole, setWhole] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  const { first, lines } = group;
  const project = shown.pages.get(first.project);
  if (!project) return null;
  const some = isWhole ? lines : lines.slice(0, FIRST);
  const more = lines.length - some.length;
  const waits = lines.filter(({ isOver }) => !isOver);
  const linkOf = (nth: number) => list.current?.querySelectorAll<HTMLElement>("li[data-requirement] > a")[nth];
  const showMore = () => {
    flushSync(() => setWhole(true));
    linkOf(FIRST)?.focus({ preventScroll: true });
  };
  const yes = () => {
    const acts = waits.flatMap((line) => {
      const [page, one] = [shown.pages.get(line.project), requirementOf(shown.pages, line.id)?.one];
      return (page && one && yesTo(page, one, line)) || [];
    });
    const isOne = lines.every((line) => line.project === first.project);
    const names = first.kind === "confirm" ? listed(releasesOf(project, first.mark!.since).map(releaseName)) : "";
    // The button goes, and the one above it is the nearest.
    linkOf(some.length - 1)?.focus({ preventScroll: true });
    answerAll(acts as Parameters<typeof answerAll>[0], (count) =>
      first.kind === "confirm" ? areConfirmed(count, acts.length, names)
        : `${count} ${isOne ? `of ${project.name}` : count === 1 ? "requirement" : "requirements"} ${count === 1 ? "is" : "are"} still so`);
  };
  const all = waits.length < lines.length ? `the other ${waits.length}` : waits.length === 2 ? "both" : `all ${waits.length}`;
  const day = first.at && dayOf(first.at);
  return (
    <>
      <div className="cause">
        <h3>{headOf(project, group)}{day && <> <span className="quiet">{day}</span></>}</h3>
        <p className="quiet small">{asksOf(group)}</p>
      </div>
      <ul className="lines" ref={list}>
        {some.map((line) => <Unsure key={line.key} shown={shown} line={line} />)}
        {more > 0 ? <li className="for-all"><button type="button" className="plain more" onClick={showMore}>Show {more} more</button></li>
          // Of what nobody ever said each is a word of its own.
          : waits.length > 1 && first.kind !== "done" && <li className="for-all"><button type="button" onClick={yes}>Yes, {all} are {first.kind === "confirm" ? "so" : "still so"}</button></li>}
      </ul>
    </>
  );
}

function Unsure({ shown, line }: { shown: Shown; line: Line }) {
  const { id, project: of, isOver } = line;
  const page = shown.pages.get(of);
  const one = requirementOf(shown.pages, id)?.one;
  if (!page || !one) return null;
  const isNamed = !isOfProject(line);
  const others = isOver ? [] : othersOf(page, one, line);
  return (
    <li className="has-act unsure" data-requirement={id}>
      <To project={of} requirement={onProject(id)!.requirement!}>
        <Sign is={standingOf(page, one)} />
        <span className="change">
          <span className="title">{one.label && <><span className="number">{one.label}</span> </>}{one.title.text}</span>
          <span className="quiet small">{isNamed && `${page.name} · `}{saysOf(page, one, line)}</span>
          {others.length > 0 && <span className="quiet small">Also: {listed(others)}</span>}
        </span>
      </To>
      {isOver ? <Answered shown={shown} page={page} line={line} /> : <Answers page={page} line={line} />}
    </li>
  );
}

function Answers({ page, line }: { page: Project; line: Line }) {
  const { act } = useTeam();
  const ui = useUi();
  const one = page.requirements.find(({ id }) => id === onProject(line.id)!.requirement)!;
  const [yes, no] = [useStaysNear<HTMLButtonElement>(), useStaysNear<HTMLButtonElement>()];
  const says = () => {
    const answer = yesTo(page, one, line);
    if (answer) act(answer);
  };
  return (
    <span className="acts">
      <button ref={yes} type="button" aria-label={`Yes: ${labelOf(one)}`} onClick={says}>Yes</button>
      <button ref={no} type="button" className="plain" aria-haspopup="dialog" aria-label={`No, say how it is: ${labelOf(one)}`} onClick={(event) => ui.setOver({ is: "mark", id: line.id, of: line.mark?.version, at: atOf(event) })}>No</button>
    </span>
  );
}

/** Who answered it, where its answers stood: nothing moves there. */
function Answered({ shown, page, line }: { shown: Shown; page: Project; line: Line }) {
  const one = page.requirements.find(({ id }) => id === onProject(line.id)!.requirement)!;
  const said = answerTo(one, line);
  if (!said) return <span className="quiet small">Asked no more</span>;
  const who = said.by_id === shown.you ? "you" : whose(shown, said.by, said.by_id) || "somebody";
  return <span className="quiet small">{said.isSame ? "Still so" : inFull(standingOf(page, one))}, said by {who} <When at={said.at} /></span>;
}
