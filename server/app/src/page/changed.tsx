// What changed for a project since a day, for whoever comes back to its page.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type MouseEvent, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { inShort } from "../core/marks.ts";
import type { Mark, Project } from "../shapes.ts";
import { askedFor, atFirst, backWords, batchWords, byDay, changedWords, daysAgo, isDay, linesOf, workTold, type Batch, type By, type Told } from "../core/changed.ts";
import { inTool } from "../core/elsewhere.ts";
import { lineWords } from "../core/lines.ts";
import type { Shown } from "../core/store.ts";
import { ofProject } from "../core/named.ts";
import { dayOf, listed, releaseName } from "../core/project.ts";
import { atOf, Pick, type At, type Option } from "./dialog.tsx";
import { Icon } from "./icons.tsx";
import { called, numbered, OverMark, signed, whose } from "./looks.tsx";
import { Part } from "./project.tsx";
import { useToRelease } from "./release.tsx";
import { Sign } from "./requirement.tsx";
import { useShown, useTeam } from "./team.tsx";
import { addressOf, useOpenItem, useQuery, useWhere } from "./ui.tsx";

/** How many days back it goes until somebody asks for a day. */
const DAYS = 7;
const AT_FIRST = 6;
const EVERY = "every";

const PLACE = "what-changed";

/** What changed since the day that the address names, read now and whenever it is more. */
function useChanged(project: Project) {
  const { store } = useTeam();
  const shown = useShown();
  const { since } = useQuery();
  const asked = isDay(since) ? since : undefined;
  const day = asked ?? daysAgo(DAYS);
  const from = askedFor(day);
  useEffect(() => store.openedSince(project.id, from), [store, project.id, from]);
  const answer = useSyncExternalStore(store.subscribe, () => store.changedSince(project.id, from));
  // Until the answer is there nothing is told: what the page has itself is a part of it alone.
  const work = useMemo(() => (answer ? workTold(answer) : { finished: [], older: 0 }), [answer]);
  const days = useMemo(() => (answer ? byDay(project, answer.changed, day, answer.more, (name, id) => whose(shown, name, id) ?? "somebody", work.finished) : []), [project, answer, day, shown, work]);
  return { answer, asked, day, days, count: linesOf(days), more: answer?.more ?? 0, olderWork: work.older };
}

/** How much changed, near the top of the page: a press goes to what it was. Nothing when nothing did. */
export function HowMuchChanged({ project }: { project: Project }): ReactNode {
  const { asked, count, more, olderWork } = useChanged(project);
  if (count === 0) return null;
  // It counts the lines there, and what is not among them is no line yet.
  const all = more + olderWork > 0 ? `More than ${count} ${count === 1 ? "change" : "changes"}` : count === 1 ? "1 change" : `${count} changes`;
  return <a href={`#${PLACE}`} className="quiet-link how-much" onClick={() => document.getElementById(PLACE)?.focus()}>{all} {asked ? `since ${dayOf(asked)}` : `in the last ${DAYS} days`}</a>;
}

export function WhatChanged({ project }: { project: Project }): ReactNode {
  const { store } = useTeam();
  const { team, item: work, release } = useWhere();
  const item = release === undefined ? work : addressOf(release);
  const navigate = useNavigate();
  const { answer, asked, day, days, count, more, olderWork } = useChanged(project);
  const [all, setAll] = useState(false);
  const [at, setAt] = useState<At>();
  const some = all ? days : atFirst(days, AT_FIRST);
  const isShort = linesOf(some) < count;
  const go = (since: string | undefined) => {
    setAll(false);
    const to = item ? "/$team/projects/$project/$item" : "/$team/projects/$project";
    void navigate({ to: to as "/$team/projects/$project", params: { team, project: project.id, ...(item && { item }) } as { team: string; project: string }, search: since ? { since } : {}, replace: true });
  };
  const showAll = ({ currentTarget }: MouseEvent) => {
    const part = currentTarget.closest<HTMLElement>(".part")!;
    const lines = () => [...part.querySelectorAll<HTMLElement>(".day > .lines > li")];
    const had = new Set(lines());
    flushSync(() => setAll(true));
    // The button is gone, and the focus goes on to the first that it showed.
    const shown = lines().find((line) => !had.has(line));
    (shown?.querySelector<HTMLElement>("a, button") ?? part).focus();
  };
  return (
    <Part
      name="What changed" id={PLACE} count={answer && count > 0 ? count : undefined}
      end={<button type="button" className="plain quiet small" aria-haspopup="dialog" onClick={(event) => setAt(atOf(event))}>{asked ? `Since ${dayOf(asked)}` : `The last ${DAYS} days`}<Icon is="open" /></button>}
    >
      {!answer && (store.isMissing(ofProject(project.id)) ? null : <p className="nothing quiet" role="status">Reading what changed…</p>)}
      {answer && count === 0 && <p className="nothing quiet">Nothing to tell of the project, its requirements, its releases and its work since {dayOf(day)}.</p>}
      {some.map(({ day, changed, work }) => (
          <section key={day} className="day" aria-label={dayWords(day)}>
            <h3>{dayWords(day)}</h3>
            <ul className="lines">
              {changed.map((one) => <li key={"says" in one ? [one.what, one.at, one.says].join() : [one.what, one.what === "commented" ? "" : one.at, one.requirement, one.item?.id, one.release, one.is, one.decision].join()}><Row project={project} one={one} /></li>)}
              {work.map((one) => <OfWork key={one.key} batch={one} />)}
            </ul>
          </section>
      ))}
      {isShort && <button type="button" className="plain more" onClick={showAll}>Show all {count}<Icon is="open" /></button>}
      {!isShort && more > 0 && <p className="nothing quiet small">And {more} older {more === 1 ? "one, which is" : "ones, which are"} not shown.</p>}
      {!isShort && olderWork > 0 && <p className="nothing quiet small">And {olderWork} older {olderWork === 1 ? "work item that was finished, put off or dropped, which is" : "work items that were finished, put off or dropped, which are"} not shown.</p>}
      {at && (
        <Pick
          label="Since when" hint="Since when? A day, as 2026-12-24" at={at} close={() => setAt(undefined)} options={daysOf(project)} chosen={asked ?? EVERY}
          make={(words) => (isDay(words.trim()) ? { key: words.trim(), name: `Since ${dayOf(words.trim())}` } : undefined)} none="Write a day as 2026-12-24, one that has begun."
          pick={(key) => go(key === EVERY ? undefined : key)}
        />
      )}
    </Part>
  );
}

const dayWords = (day: string): string => (day === daysAgo(0) ? "Today" : day === daysAgo(1) ? "Yesterday" : dayOf(day));

/** The days that somebody most often comes back to: one a release came out on is a day too, and is found by its name. */
function daysOf({ releases }: Project): Option[] {
  const out = new Map<string, string[]>();
  for (const one of releases) {
    const day = one.published && !one.dropped ? (one.published.length === 10 ? one.published : new Date(one.published).toLocaleDateString("sv")) : undefined;
    if (isDay(day)) out.set(day, [...(out.get(day) ?? []), releaseName(one)]);
  }
  const fixed = [[daysAgo(1), "Since yesterday"], [daysAgo(30), "The last 30 days"]].map(([day, name]): Option => {
    const names = out.get(day!);
    out.delete(day!);
    return { key: day!, name: name!, ...(names && { hint: `${listed(names)} came out`, also: names.join(" ") }) };
  });
  const days = [...out].sort(([a], [b]) => (a < b ? 1 : -1));
  return [{ key: EVERY, name: `The last ${DAYS} days` }, ...fixed, ...days.map(([day, names]) => ({ key: day, name: `Since ${listed(names)} came out`, hint: dayOf(day) }))];
}

function Row({ project, one }: { project: Project; one: Told }) {
  const shown = useShown();
  const open = useOpenItem();
  const toRelease = useToRelease();
  const { says, title: about } = changedWords(project, one)!;
  const back = !("says" in one) && one.what === "not_out" ? project.releases.find(({ id }) => id === one.release) : undefined;
  const title = back ? backWords(shown, back) : about;
  const all = ("says" in one ? undefined : one.all_by) ?? [one];
  // Of a version Jira does not say who released it or took it back.
  const there = !("says" in one) && !one.by && one.theirs ? (back ? "Taken back" : one.what === "published" ? "Out" : undefined) : undefined;
  const who = there && !("says" in one) ? `${there} ${inTool(one.theirs!.tool)}` : everybody(shown, all);
  // Whose word a decision is, which is not always whoever wrote it down.
  const line = "says" in one ? undefined : one.line;
  const word = line && !["withdrawn", "ended", "taken_back"].includes(line.kind) && lineWords(line, (name, id) => whose(shown, name, id) ?? "somebody");
  const words = (
    <>
      <Of one={one} />
      <span className="change">
        <span className="title">{"says" in one ? `“${inShort(says)}”` : says}</span>
        <span className="quiet small">{"says" in one ? `${who} commented on the project` : [one.what === "decided" && word ? word : who, title, one.what !== "decided" && word].filter(Boolean).join(" · ")}</span>
      </span>
    </>
  );
  // What was written on the project is at the foot of its page, whole.
  if ("says" in one) return <a href="#comments" onClick={() => document.getElementById("comments")?.focus()}>{words}</a>;
  const { item, requirement } = one;
  // What was decided on the project, and what became of its texts, is at the foot of its page too.
  if (one.what === "project" || (one.what === "decided" && !item && !requirement)) return <a href="#comments" onClick={() => document.getElementById("comments")?.focus()}>{words}</a>;
  if ((one.what === "published" || one.what === "not_out") && project.releases.some(({ id }) => id === one.release)) return <a {...toRelease(one.release!)}>{words}</a>;
  // One in doubt asks for its answer where it stands.
  if (item && one.what !== "in_doubt") return <a href={open.address(item.id)} data-id={item.id} onClick={(event) => open.click(event, item.id)}>{words}</a>;
  return requirement ? <a href={`#${requirement}`}>{words}</a> : <div className="room">{words}</div>;
}

const nameOf = (shown: Shown, { by, by_id }: By): string => (by ? signed(shown, by, by_id, called(shown, by)) : "Somebody");

const namesOf = (shown: Shown, all: readonly By[]): string[] => [...new Set(all.map((one) => nameOf(shown, one)))];

/** Those people in a few words, each once. */
function everybody(shown: Shown, all: readonly By[]): string {
  const names = namesOf(shown, all);
  return names.length > 3 ? `${names[0]}, ${names[1]} and ${names.length - 2} others` : listed(names);
}

/** Work of one day that nobody has to do any more, in one line. One work item opens at once, and several open to each of them. */
function OfWork({ batch }: { batch: Batch }) {
  const shown = useShown();
  const open = useOpenItem();
  const [isOpen, setOpen] = useState(false);
  const { is, all } = batch;
  const { says, title } = batchWords(batch);
  // Where one person did all of it, the line above has said who.
  const isOfSeveral = namesOf(shown, all).length > 1;
  // One line becomes several, or one again, while somebody is at it: the focus stays.
  const line = useRef<HTMLLIElement>(null);
  const isAt = useRef(false);
  useLayoutEffect(() => {
    if (isAt.current && document.activeElement === document.body) line.current?.querySelector<HTMLElement>("a, button")?.focus({ preventScroll: true });
  });
  const at = { ref: line, onFocus: () => void (isAt.current = true), onBlur: () => void (isAt.current = false) };
  const words = (
    <>
      <OverMark stands={is} />
      <span className="change">
        <span className="title">{says}</span>
        <span className="quiet small">{everybody(shown, all)} · {title}</span>
      </span>
    </>
  );
  const link = (id: string, inner: ReactNode) => <a href={open.address(id)} data-id={id} onClick={(event) => open.click(event, id)}>{inner}</a>;
  if (all.length === 1) return <li {...at}>{link(all[0]!.item.id, words)}</li>;
  return (
    <li {...at}>
      <button type="button" className="batch" data-holds={all.map(({ item }) => item.id).join(" ")} aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>{words}<Icon is="next" /></button>
      {isOpen && (
        <ul>
          {all.map(({ item, ...by }) => <li key={item.id}>{link(item.id, <><span className="number">{numbered(item)}</span><span className="title">{item.title}</span>{isOfSeveral && <span className="end quiet small">{nameOf(shown, by)}</span>}</>)}</li>)}
        </ul>
      )}
    </li>
  );
}

function Of({ one }: { one: Told }) {
  if ("says" in one) return <Icon is={one.what === "commented" ? "comment" : "edit"} />;
  const { what, is } = one;
  if (what === "marked" && is !== "same" && is !== "taken_back") return <Sign is={is === "does_not_hold" ? "not_yet" : (is as Exclude<Mark["is"], "does_not_hold">)} />;
  if (what === "decided") return <Icon is={is === "withdrawn" || is === "ended" || is === "taken_back" ? "back" : "ruled"} />;
  if (what === "commented" || what === "project" || what === "not_out") return <Icon is={what === "commented" ? "comment" : "edit"} />;
  return <Icon is={what === "published" || is === "same" ? "check" : what === "demanded" ? "add" : what === "broken" || is === "taken_back" ? "close" : what === "ended" ? "goal" : "waits"} />;
}
