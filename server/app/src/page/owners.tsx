// A team can have several owners, and each does here what the others do (work item 773): their part of the page People, what is asked before somebody becomes
// one or is none any more, and what the others are told of it on Home.

import { useNavigate } from "@tanstack/react-router";
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { OwnerSince, OwnerTold, OwnerWaits, TeamPerson } from "../shapes.ts";
import { ask } from "../core/ask.ts";
import { heardOfOwners, isOwner, onOwners, OWNERS, toldOfOwners } from "../core/owners.ts";
import { dayOf, listed } from "../core/project.ts";
import type { Shown } from "../core/store.ts";
import { isPlain } from "./bar.tsx";
import { atOf, Pick, Sure, type At } from "./dialog.tsx";
import { Icon } from "./icons.tsx";
import { called, Face, NotConfirmed, signed } from "./looks.tsx";
import { useShown } from "./team.tsx";
import { useWhere } from "./ui.tsx";

/** Whether whoever looks is an owner of the team that is open. */
export function useOwns(): boolean {
  const { team } = useWhere();
  return useSyncExternalStore(onOwners, () => isOwner(team));
}

/** What somebody is called in a sentence that has said their whole name already: by the first word of it, unless that is no name. */
export function shortOf(name: string): string {
  const [first = name, ...more] = name.split(/\s+/);
  return more.length === 0 || /\.$|^.$/u.test(first) ? name : first;
}

const isIn = ({ installations = [] }: TeamPerson) => installations.filter(({ active, confirmed }) => active && confirmed);
/** Whether somebody can become an owner: they are signed in to the board, or have a computer that is theirs for certain. */
const isKnown = (one: TeamPerson): boolean => !one.removed && (!!one.accounts?.length || isIn(one).length > 0);
/** What they are known by beside their name, which can be anything: what they sign in with, or the labels of their computers. */
const knownAs = (one: TeamPerson): { signsIn: string[]; computers: string[] } => ({
  signsIn: (one.accounts ?? []).map(({ address, name }) => address || name),
  computers: [...new Set(isIn(one).flatMap(({ human_label }) => human_label || []))],
});

/** Who is to be an owner, or none any more: a person, or the computer that owns the team. */
export type SetOwner = { owner: boolean } & ({ person_id: string } | { principal_ref: string });
type Asks = { is: "make"; person: string } | { is: "take"; person: string } | { is: "computer" };

/**
 * The owners' own part of People. `people`: who is in the team, `computer`: the one that owns it and is nobody's yet, and `set` asks the
 * server for it.
 */
export function Owners({ people, computer, nameOf, set: sets }: { people: TeamPerson[]; computer: OwnerWaits | undefined; nameOf: (id: string) => string; set: (of: SetOwner) => void }) {
  const shown = useShown();
  const [asks, setAsks] = useState<Asks>();
  const [picks, setPicks] = useState<At>();
  const isUnsure = (id: string) => shown.people.some((one) => one.id === id && one.waits);
  const owners = people.filter(({ owner }) => owner);
  const isAlone = owners.length + (computer ? 1 : 0) < 2;
  const others = people.filter(({ owner, removed }) => !owner && !removed);
  const could = others.filter((one) => isKnown(one) && !isUnsure(one.person_id));
  // The button that took it away has gone with its row, and the focus that was on it would be nowhere.
  const title = useRef<HTMLHeadingElement>(null);
  const all = [...owners.map(({ person_id }) => person_id), computer?.principal_ref].join(" ");
  const was = useRef(all);
  const isTheirs = useRef(false);
  const set = (of: SetOwner) => {
    isTheirs.current = true;
    sets(of);
  };
  useEffect(() => {
    if (was.current === all) return;
    was.current = all;
    const at = document.activeElement;
    // Safari gives a button that is clicked no focus, and the page has it instead: whoever pressed one here goes on here all the same.
    if (at === document.body || (isTheirs.current && at?.id === "main")) title.current?.focus({ preventScroll: true });
    isTheirs.current = false;
  }, [all]);
  const theirs = asks && asks.is !== "computer" ? people.find(({ person_id }) => person_id === asks.person) : undefined;
  const label = computer && (computer.human_label || "A computer");
  return (
    <section>
      <h2 id={OWNERS} ref={title} tabIndex={-1}>Owners</h2>
      <p className="quiet">{others.length === 0 && isAlone ? "You are the only owner. Once somebody else is in the team, you can make them an owner too." : isAlone ? "You are the only owner. With a second one, what waits for an owner does not have to wait until you are back." : "Every owner can do the same here. To remove an owner from the team, take the ownership away first."}</p>
      <ul className="settings owners">
        {owners.map(({ person_id, name, owner_since }) => (
          <li key={person_id}>
            <Face name={name} id={person_id} isUnsure={isUnsure(person_id)} />
            <span>
              {nameOf(person_id)}{isUnsure(person_id) && <NotConfirmed />}{person_id === shown.you && " (you)"}
              {!isAlone && owner_since && <span className="quiet small">{sinceWhen(shown, owner_since)}</span>}
            </span>
            <span className="space" />
            {!isAlone && <button type="button" aria-haspopup="dialog" onClick={() => setAsks({ is: "take", person: person_id })}>No longer an owner…<span className="said"> {person_id === shown.you ? "You" : nameOf(person_id)}</span></button>}
          </li>
        ))}
        {computer && (
          <li>
            <Face name={label} isUnsure />
            <span>
              {label}<NotConfirmed />
              <span className="quiet small">a computer in the team{computer.since && `, ${sinceWhen(shown, computer.since)}`}</span>
            </span>
            <span className="space" />
            {!isAlone && <button type="button" aria-haspopup="dialog" onClick={() => setAsks({ is: "computer" })}>No longer an owner…<span className="said"> {label}</span></button>}
          </li>
        )}
      </ul>
      {could.length > 0 && <button type="button" aria-haspopup="dialog" onClick={(event) => setPicks(atOf(event))}><Icon is="add" />Add an owner…</button>}
      {could.length < others.length && <p className="quiet small">Somebody who has not signed in yet, or whose name is not confirmed, can become an owner after that.</p>}
      {picks && (
        <Pick
          label="Add an owner" hint="Find somebody…" at={picks} close={() => setPicks(undefined)}
          options={could.map((one) => {
            const { signsIn, computers } = knownAs(one);
            const by = [...signsIn, ...computers];
            return { key: one.person_id, name: nameOf(one.person_id), also: by.join(" "), mark: <Face name={one.name} id={one.person_id} />, ...(by[0] && { hint: by[0] }) };
          })}
          pick={(person) => setAsks({ is: "make", person })}
        />
      )}
      {asks?.is === "make" && theirs && <Make of={theirs} name={nameOf(theirs.person_id)} close={() => setAsks(undefined)} run={() => set({ person_id: theirs.person_id, owner: true })} />}
      {asks?.is === "take" && theirs && (theirs.person_id === shown.you ? (
        <Sure label="Stop being an owner?" yes="Yes, I stop" close={() => setAsks(undefined)} run={() => set({ person_id: theirs.person_id, owner: false })}>
          You stay in the team, and all of your work stays as it is. You cannot take this back yourself: only {whoCan([...owners.filter((one) => one !== theirs).map(({ person_id }) => nameOf(person_id)), ...(label ? [label] : [])])} can make you an owner again.
        </Sure>
      ) : (
        <Sure label={`Take the ownership away from ${nameOf(theirs.person_id)}?`} yes="Yes, take it away" close={() => setAsks(undefined)} run={() => set({ person_id: theirs.person_id, owner: false })}>
          {knownAs(theirs).signsIn.length > 0 && `${shortOf(nameOf(theirs.person_id))} signs in as ${listed(knownAs(theirs).signsIn)}. `}{shortOf(nameOf(theirs.person_id))} is not asked first. {shortOf(nameOf(theirs.person_id))} stays in the team, and all of their work stays as it is. An owner can make {shortOf(nameOf(theirs.person_id))} an owner again.
        </Sure>
      ))}
      {asks?.is === "computer" && computer && (
        <Sure label={`Take the ownership away from ${label}?`} yes="Yes, take it away" close={() => setAsks(undefined)} run={() => set({ principal_ref: computer.principal_ref, owner: false })}>
          This is a computer, and nobody has said yet whose it is. It stays in the team. It can be an owner again once an owner has said whose it is.
        </Sure>
      )}
    </section>
  );
}

const MOST_NAMED = 3;
const whoCan = (others: string[]): string => (others.length > MOST_NAMED ? "another owner" : listed(others, true));

/** What it hands over is said with what they sign in with: a name can be anybody's. */
function Make({ of, name, close, run }: { of: TeamPerson; name: string; close: () => void; run: () => void }) {
  const short = shortOf(name);
  const { signsIn, computers } = knownAs(of);
  const can = "do everything that you can here: say who somebody is, remove people, change the team’s join secret and make other owners.";
  return (
    <Sure label={`Make ${name} an owner of the team?`} yes="Yes, an owner" close={close} run={run}>
      {signsIn.length > 0 ? `${short} signs in as ${listed(signsIn)}, and can then ${can}` : computers.length > 0 ? `${short}’s ${computers.length === 1 ? "computer is" : "computers are"} called ${listed(computers)}. ${short} can then ${can}` : `${short} can then ${can}`}
      {" "}{short} can also take the ownership away from you. Every owner can take it away from {short} again.
    </Sure>
  );
}

/** Whose word it was, as a sentence has them: with what is said of one whom no owner has confirmed. */
const byWhom = (shown: Shown, by: NonNullable<OwnerSince["by"]>): string => (by.person_id === shown.you ? "you" : signed(shown, by.name, by.person_id, called(shown, by.name)));

/** Since when somebody is an owner and by whose word, as far as that is known. */
const sinceWhen = (shown: Shown, { at, made, by }: OwnerSince): string => (made ? `made the team on ${dayOf(at)}` : `since ${dayOf(at)}${by ? `, by ${byWhom(shown, by)}` : ""}`);

/** What Home says of one change of the owners. */
function sayingOf(shown: Shown, { is, person_id, waits, name, by }: OwnerTold): { title: string; then: string } {
  const isYou = person_id === shown.you;
  const who = isYou ? "you" : person_id || waits ? signed(shown, name, person_id, called(shown, name)) : name;
  const theirs = "See who the owners are.";
  if (!is && by && person_id !== undefined && by.person_id === person_id) return { title: `${who} is no longer an owner of the team`, then: theirs };
  const whose = by ? byWhom(shown, by) : "Whoever runs the server";
  if (is) return { title: `${whose} made ${who} an owner of the team`, then: theirs };
  return { title: `${whose} took the ownership away from ${who}`, then: isYou ? "You stay in the team, and your work stays as it is." : theirs };
}

/**
 * What was said of the owners and this person has not opened. What comes while they look is announced, as everything on Home is, and what
 * stands there stays as it is until they do.
 */
export function useToldOfOwners(): { told: readonly OwnerTold[]; late: number; take: () => void } {
  const { team } = useWhere();
  const now = useSyncExternalStore(onOwners, () => toldOfOwners(team));
  const [told, setTold] = useState(now);
  const next = document.visibilityState === "visible" ? told : now;
  if (next !== told) setTold(next);
  const has = (one: OwnerTold) => next.some(({ nth }) => nth === one.nth);
  return { told: next, late: now.filter((one) => !has(one)).length, take: () => setTold(now) };
}

/** Each is a line that leads to who the owners are, the last first. Whoever opens one has seen them all: they are said together there. */
export function ToldOfOwners({ told }: { told: readonly OwnerTold[] }): ReactNode {
  const shown = useShown();
  const { team } = useWhere();
  const navigate = useNavigate();
  // The part with the owners is an owner's. To anybody else the list of the people says who they are.
  const at = useOwns() ? OWNERS : undefined;
  const opens = () => {
    const nth = Math.max(...told.map((one) => one.nth));
    heardOfOwners(team, toldOfOwners(team).filter((one) => one.nth > nth));
    // One that did not get there is told of again the next time.
    ask("owners-seen", { team_ref: team, nth }, undefined, true).then(({ owners_told }) => heardOfOwners(team, owners_told), () => {});
  };
  return told.toReversed().map((one) => {
    const { title, then } = sayingOf(shown, one);
    return (
      <li key={`owners ${one.nth}`} className="asked">
        <a href={`/app/${team}/people${at ? `#${at}` : ""}`} onClick={(event) => isPlain(event) && (event.preventDefault(), opens(), void navigate({ to: "/$team/people", params: { team }, ...(at && { hash: at }) }))}>
          <Icon is="people" /><span className="change"><span className="title">{title}</span><span className="quiet small">{then}</span></span><span className="end"><Icon is="next" /></span>
        </a>
      </li>
    );
  });
}
