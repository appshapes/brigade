// What a work item says of the card that it comes from in another tool, such as Trello, and what is said of whoever is known from there alone.

import { useNavigate } from "@tanstack/react-router";
import { useRef, useState, type MouseEvent, type ReactNode } from "react";
import { andOf, cameWith, cardWords, dueWords, markedThere, toolName } from "../core/elsewhere.ts";
import { allStays, type Has } from "../core/in-step.ts";
import type { Shown } from "../core/store.ts";
import type { Elsewhere, Event, Item } from "../shapes.ts";
import { useFollowed } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { called, Face } from "./looks.tsx";
import { useOwns } from "./owners.tsx";
import { useShown, When } from "./team.tsx";
import { useTrial } from "./timeline.tsx";
import { useOpenItem, useWhere } from "./ui.tsx";

const Is = ({ name, children }: { name: string; children: ReactNode }) => (
  <div data-fact={name}>
    <dt>{name}</dt>
    <dd><span className="as-it-is"><span className="said">{name}: </span>{children}</span></dd>
  </div>
);

/** The others on the card, beside whoever it is assigned to. It is read here, and changed there. */
export function AlsoOnIt({ of, assignee }: { of: Elsewhere; assignee: string | undefined }) {
  const { people } = useShown();
  // Two persons who became one are the later one.
  const now = (person: string) => people.find(({ id, former_ids }) => id === person || former_ids?.includes(person))?.id ?? person;
  const others = (of.people ?? []).filter(({ person_id }) => !person_id || !assignee || now(person_id) !== now(assignee));
  if (others.length === 0) return null;
  return (
    <Is name="And on it">
      {others.map(({ id, name, person_id }, at) => <span key={id ?? at} className="somebody"><Face name={name} id={person_id} isUnsure={person_id === undefined} />{name}{at < others.length - 1 && <span className="said">, </span>}</span>)}
    </Is>
  );
}

/** Where it comes from, and the way there, which a card that was deleted has no more. `list`: what its list is called here. */
export function OfCard({ id, number, of, list, history }: { id: string; number: number; of: Elsewhere; list: string | undefined; history: readonly Event[] }) {
  const followed = useFollowed();
  const isOn = useTrial("trello") !== undefined;
  const apart = (isOn ? followed : undefined)?.boards.flatMap(({ apart = [] }) => apart).find((one) => one.id === id);
  const words = cardWords(of, list, history, apart?.what.some((one) => one === "list" || one === "ended") ? apart.there : undefined);
  // Its number is said where it is another than here: whoever has read it there looks for it.
  const its = of.board && of.number && of.number !== number ? `card ${of.number}` : "";
  const says = <><b>{of.board || (of.number ? `Card ${of.number}` : "Its card")}</b>{(its || words) && <span className="quiet">, {[its, words].filter(Boolean).join(", ")}</span>}</>;
  return (
    <Is name={toolName(of.tool)}>
      {of.link && of.stands !== "deleted" ? <a href={of.link} target="_blank" rel="noopener noreferrer" title={`Open the card on ${toolName(of.tool)}`}>{says}<Icon is="out" /></a> : <span>{says}</span>}
    </Is>
  );
}

/** How many links stand there before somebody asks for all of them: a card can have dozens. */
const FIRST = 6;

/** The links on the card. One that leads to a card which is here too opens the work item, by its title here. */
export function LinksOf({ of: { links = [] } }: { of: Elsewhere }) {
  const shown = useShown();
  const open = useOpenItem();
  const [isWhole, setWhole] = useState(false);
  const list = useRef<HTMLSpanElement>(null);
  if (links.length === 0) return null;
  const some = isWhole || links.length <= FIRST ? links : links.slice(0, FIRST - 1);
  const all = () => {
    setWhole(true);
    // The button is gone then, and whoever pressed it goes on at the first that it brought.
    requestAnimationFrame(() => list.current?.querySelectorAll<HTMLElement>("a")[FIRST - 1]?.focus());
  };
  return (
    <Is name="Links to">
      <span className="links" ref={list}>
        {some.map(({ name, link, to }, at) => {
          const item = to && (shown.byId.get(to.id) ?? to);
          return (
            <span key={at}>
              {item
                ? <a href={open.address(item.id)} data-id={item.id} onClick={(event) => open.click(event, item.id)}><span className="quiet">{item.number}</span> <b>{item.title}</b></a>
                : <a href={link} target="_blank" rel="noopener noreferrer" title={link}><b>{name || cutAt(link.replace(/^https?:\/\//, ""))}</b><Icon is="out" /></a>}
            </span>
          );
        })}
        {some.length < links.length && <span><button type="button" className="quiet-link how-much" onClick={all}>{links.length - some.length} more links</button></span>}
      </span>
    </Is>
  );
}

/** An address that is no longer than two lines here. */
const cutAt = (address: string): string => (address.length > 60 ? `${address.slice(0, 59)}…` : address);

/** Somebody marked it as complete there, and here it stands on the lists: whoever reads it says whether it is done here too. */
export function MarkedThere({ of, history, yes }: { of: Elsewhere; history: readonly Event[]; yes: (event: MouseEvent) => void }) {
  const marked = markedThere(of, history);
  if (!marked) return null;
  const { who, at } = marked;
  const on = toolName(of.tool);
  return (
    <div className="lost" role="note">
      <p><b>{who ? `${who} marked it complete on ${on}` : at ? `It was marked complete on ${on}` : `It is marked complete on ${on}`}</b>{at && <>, <When at={at} /></>}. Is it done here too?</p>
      <button type="button" onClick={yes}>Yes, it is done</button>
    </div>
  );
}

/** Why something that changed here is another on its card, on a board where what changes here goes there. */
export function StaysOf({ item }: { item: Item }) {
  const shown = useShown();
  const followed = useFollowed();
  const isOn = useTrial("trello") !== undefined;
  const says = (isOn ? followed : undefined)?.boards.map(({ name, stays = [] }) => allStays(stays.filter(({ number }) => number === item.number), hasHere(shown, item, name))).filter(Boolean).join(" ");
  return says ? <p className="quiet small when-done"><b>Does not go to Trello:</b> {says}</p> : null;
}

/** What is said of a work item that does not go to its card on a board. */
export const hasHere = (shown: Shown, { list, assignee, assignee_id }: Item, board: string): Has =>
  ({ board, list: shown.lists.find(({ key }) => key === list)?.name, who: called(shown, assignee), isYou: assignee_id !== undefined && assignee_id === shown.you });

/** What the card says that has no place in a work item. It is no part of the description, so it stands under it, and is changed there. */
export function Added({ of }: { of: Elsewhere }) {
  const { added } = of;
  const due = dueWords(of);
  // That it is marked as complete stands at its card.
  if (!added || !(added.title || added.ticks || due)) return null;
  const on = toolName(of.tool);
  return (
    <section className="added" aria-label={`What the card on ${on} says too`}>
      {added.title && <p><span className="quiet">The whole title: </span>{added.title}</p>}
      {added.ticks?.map(({ name, items }, at) => (
        <div key={at}>
          {name && <h2>{name}</h2>}
          <ul aria-label={name || "Checklist"}>
            {items.map(({ text, done }, nth) => <li key={nth}><span role="img" aria-label={done ? "Done:" : "Not done:"} className={done ? "box done" : "box"} /><span>{text}</span></li>)}
          </ul>
        </div>
      ))}
      {due && <p>{due}</p>}
      <p className="quiet small">You can change {added.ticks || [added.title, due].filter(Boolean).length > 1 ? "these" : "this"} on {on}.</p>
    </section>
  );
}

/** How many comments stayed there. Why is not said: it is another reason for each. */
export const LeftThere = ({ of }: { of: Elsewhere }) => of.comments_left ? (
  <p className="quiet small left-there">{of.comments_left === 1 ? "1 comment" : `${of.comments_left} comments`} stayed on {toolName(of.tool)}.</p>
) : null;

/** Where on the page People those stand who came with another tool, or one of them. */
export const placeOfKnown = (person?: string): string => (person ? `known-${person}` : "known");

/** The way to where an owner of the team lets them in, or `who` of them, and for anybody else who does that. */
export function Invites({ children, who, then }: { children: string; who?: string; then?: () => void }) {
  const isYours = useOwns();
  const { team } = useWhere();
  const navigate = useNavigate();
  if (!isYours) return <>An owner of the team can invite them.</>;
  const go = (event: MouseEvent) => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
    event.preventDefault();
    then?.();
    void navigate({ to: "/$team/people" as "/$team/board", params: { team: team! }, hash: placeOfKnown(who) });
  };
  return <a href={`/app/${team}/people#${placeOfKnown(who)}`} onClick={go}>{children}</a>;
}

/** Why some of the team's people are not among those who can be asked. Nothing where there is nobody of the kind. */
export function notAsked(shown: Shown, then: () => void): ReactNode {
  const all = shown.people.filter((one) => one.not_here).sort((a, b) => a.name.localeCompare(b.name));
  if (all.length === 0) return undefined;
  const names = all.length > 4 ? [...all.slice(0, 3).map(({ name }) => called(shown, name)), `${all.length - 3} others`] : all.map(({ name }) => called(shown, name));
  const tools = [...new Set(all.map((one) => cameWith(one)!))];
  return <>{andOf(names)} came with {andOf(tools)} and cannot read this board yet, so {all.length === 1 ? `${names[0]} is` : "they are"} not here. <Invites then={then}>Invite them</Invites></>;
}

export const NotHere = ({ is }: { is: string | undefined }) => {
  const shown = useShown();
  const who = shown.people.find(({ id }) => id === is);
  const tool = who && cameWith(who);
  return tool ? <span className="quiet">, on {tool}</span> : null;
};
