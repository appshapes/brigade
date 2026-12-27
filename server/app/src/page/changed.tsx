// What changed for a project since a day, for whoever comes back to its page.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useState, useSyncExternalStore, type MouseEvent, type ReactNode } from "react";
import { flushSync } from "react-dom";
import type { Mark, Project } from "../shapes.ts";
import { askedFor, byDay, changedWords, daysAgo, isDay, type Told } from "../core/changed.ts";
import { lineWords } from "../core/lines.ts";
import { ofProject } from "../core/named.ts";
import { dayOf, listed, releaseName } from "../core/project.ts";
import { atOf, Pick, type At, type Option } from "./dialog.tsx";
import { Icon } from "./icons.tsx";
import { called, inShort, whose } from "./looks.tsx";
import { Part } from "./project.tsx";
import { Sign } from "./requirement.tsx";
import { useShown, useTeam } from "./team.tsx";
import { useOpenItem, useQuery, useWhere } from "./ui.tsx";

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
  const days = useMemo(() => (answer ? byDay(project, answer.changed, day, answer.more, (name, id) => whose(shown, name, id) ?? "somebody") : []), [project, answer, day, shown]);
  return { answer, asked, day, days, count: days.reduce((sum, { changed }) => sum + changed.length, 0) };
}

/** How much changed, near the top of the page: a press goes to what it was. Nothing when nothing did. */
export function HowMuchChanged({ project }: { project: Project }): ReactNode {
  const { answer, asked, count } = useChanged(project);
  const all = count + (answer?.more ?? 0);
  if (all === 0) return null;
  return <a href={`#${PLACE}`} className="quiet-link how-much" onClick={() => document.getElementById(PLACE)?.focus()}>{all === 1 ? "1 change" : `${all} changes`} {asked ? `since ${dayOf(asked)}` : `in the last ${DAYS} days`}</a>;
}

export function WhatChanged({ project }: { project: Project }): ReactNode {
  const { store } = useTeam();
  const { team, item } = useWhere();
  const navigate = useNavigate();
  const { answer, asked, day, days, count } = useChanged(project);
  const [all, setAll] = useState(false);
  const [at, setAt] = useState<At>();
  const isShort = !all && count > AT_FIRST + 1;
  const go = (since: string | undefined) => {
    setAll(false);
    const to = item ? "/$team/projects/$project/$item" : "/$team/projects/$project";
    void navigate({ to: to as "/$team/projects/$project", params: { team, project: project.id, ...(item && { item }) } as { team: string; project: string }, search: since ? { since } : {}, replace: true });
  };
  const showAll = ({ currentTarget }: MouseEvent) => {
    const part = currentTarget.closest<HTMLElement>(".part")!;
    flushSync(() => setAll(true));
    // The button is gone, and the focus goes on to the first that it showed.
    const shown = part.querySelectorAll<HTMLElement>(".lines li")[AT_FIRST];
    (shown?.querySelector<HTMLElement>("a") ?? part).focus();
  };
  let left = isShort ? AT_FIRST : count;
  return (
    <Part
      name="What changed" id={PLACE} count={answer && count > 0 ? count : undefined}
      end={<button type="button" className="plain quiet small" aria-haspopup="dialog" onClick={(event) => setAt(atOf(event))}>{asked ? `Since ${dayOf(asked)}` : `The last ${DAYS} days`}<Icon is="open" /></button>}
    >
      {!answer && (store.isMissing(ofProject(project.id)) ? null : <p className="nothing quiet" role="status">Reading what changed…</p>)}
      {answer && count === 0 && <p className="nothing quiet">Nothing to tell of the project, its requirements, its releases and its roadmap since {dayOf(day)}.</p>}
      {days.map(({ day, changed }) => {
        const some = changed.slice(0, Math.max(0, left));
        left -= some.length;
        return some.length > 0 && (
          <section key={day} className="day" aria-label={dayWords(day)}>
            <h3>{dayWords(day)}</h3>
            <ul className="lines">
              {some.map((one) => <li key={"says" in one ? [one.what, one.at, one.says].join() : [one.what, one.what === "commented" ? "" : one.at, one.requirement, one.item?.id, one.release, one.is, one.decision].join()}><Row project={project} one={one} /></li>)}
            </ul>
          </section>
        );
      })}
      {isShort && <button type="button" className="plain more" onClick={showAll}>Show all {count}<Icon is="open" /></button>}
      {!isShort && !!answer?.more && <p className="nothing quiet small">And {answer.more} older ones, which are not shown.</p>}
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
  const { says, title } = changedWords(project, one)!;
  const all = ("says" in one ? undefined : one.all_by) ?? [one.by];
  const names = [...new Set(all.map((by) => called(shown, by) || "Somebody"))];
  const who = names.length > 3 ? `${names[0]}, ${names[1]} and ${names.length - 2} others` : listed(names);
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
  // One in doubt asks for its answer where it stands.
  if (item && one.what !== "in_doubt") return <a href={open.address(item.id)} data-id={item.id} onClick={(event) => open.click(event, item.id)}>{words}</a>;
  return requirement ? <a href={`#${requirement}`}>{words}</a> : <div className="room">{words}</div>;
}

function Of({ one }: { one: Told }) {
  if ("says" in one) return <Icon is={one.what === "commented" ? "comment" : "edit"} />;
  const { what, is } = one;
  if (what === "marked" && is !== "same" && is !== "taken_back") return <Sign is={is === "does_not_hold" ? "not_yet" : (is as Exclude<Mark["is"], "does_not_hold">)} />;
  if (what === "decided") return <Icon is={is === "withdrawn" || is === "ended" || is === "taken_back" ? "back" : "ruled"} />;
  if (what === "commented" || what === "project") return <Icon is={what === "commented" ? "comment" : "edit"} />;
  return <Icon is={what === "published" || is === "same" ? "check" : what === "demanded" ? "add" : what === "broken" || is === "taken_back" ? "close" : what === "ended" ? "goal" : "waits"} />;
}
