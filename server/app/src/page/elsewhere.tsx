// What a work item says of the card that it comes from in another tool, such as Trello, and what is said of whoever is known from there alone.

import { useNavigate } from "@tanstack/react-router";
import { useContext, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { andOf, cameWith, cardWords, dueWords, hasWayThere, inTool, markedThere, numbered, rowsOf, toolName } from "../core/elsewhere.ts";
import { becomes, goingTo, readBy, takesNew, thereToo } from "../core/goes-there.ts";
import { allStays, isAsked, isUnclear, staysSaid, type Has } from "../core/in-step.ts";
import { tellsOf } from "../core/look.ts";
import type { Shown } from "../core/store.ts";
import type { AddedLine, BoardFollowed, Elsewhere, Event, Item, ItemWhole, StaysHere } from "../shapes.ts";
import { Pick, type At, type Option } from "./dialog.tsx";
import { useFollowed } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { called, Face, PeopleContext } from "./looks.tsx";
import { useOwns } from "./owners.tsx";
import { useShown, useTeam, When } from "./team.tsx";
import { useFollows, useTrial } from "./timeline.tsx";
import { useOpenItem, useWhere } from "./ui.tsx";

const Is = ({ name, children }: { name: string; children: ReactNode }) => (
  <div data-fact={name}>
    <dt>{name}</dt>
    <dd><span className="as-it-is"><span className="said">{name}: </span>{children}</span></dd>
  </div>
);

/** The others on the card, beside whoever it is assigned to. It is read here, and changed there. */
export function AlsoOnIt({ of, assignee }: { of: Elsewhere; assignee: string | undefined }) {
  const shown = useShown();
  // Two persons who became one are the later one.
  const known = (person: string) => shown.people.find(({ id, former_ids }) => id === person || former_ids?.includes(person));
  const now = (person: string) => known(person)?.id ?? person;
  // Whom the team knows has the name of today, as whoever it is assigned to does; the card's is only for somebody else.
  const others = (of.people ?? []).filter(({ person_id }) => !person_id || !assignee || now(person_id) !== now(assignee))
    .map((one) => ({ ...one, name: (one.person_id && called(shown, known(one.person_id)?.name)) || one.name }));
  if (others.length === 0) return null;
  return (
    <Is name="And on it">
      {others.map(({ id, name, person_id }, at) => <span key={id ?? at} className="somebody"><Face name={name} id={person_id} isUnsure={person_id === undefined} />{name}{at < others.length - 1 && <span className="said">, </span>}</span>)}
    </Is>
  );
}

/** Where it comes from, and the way there, where it still leads to the card. `list`: what its list is called here. */
export function OfCard({ id, number, state, of, list, history }: { id: string; number: number; state: Item["state"]; of: Elsewhere; list: string | undefined; history: readonly Event[] }) {
  const followed = useFollowed();
  const isOn = useFollows();
  const apart = (isOn ? followed : undefined)?.boards.flatMap(({ apart = [] }) => apart).find((one) => one.id === id);
  const words = cardWords(of, list, history, apart?.what.some((one) => one === "list" || one === "ended") ? apart.there : undefined, state === "dropped");
  // Its number is said where it is another than here: whoever has read it there looks for it.
  const its = of.board && !of.key && of.number && of.number !== number ? `card ${of.number}` : "";
  const says = <><b>{of.board || of.key || (of.number ? `Card ${of.number}` : "Its card")}</b>{(its || words) && <span className="quiet">, {[its, words].filter(Boolean).join(", ")}</span>}</>;
  return (
    <Is name={toolName(of.tool)}>
      {of.link && hasWayThere(of) ? <a href={of.link} target="_blank" rel="noopener noreferrer" title={of.key ? `Open it ${inTool(of.tool)}` : `Open the card on ${toolName(of.tool)}`}>{says}<Icon is="out" /></a> : <span>{says}</span>}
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
                ? <a href={open.address(item.id)} data-id={item.id} onClick={(event) => open.click(event, item.id)}><span className="quiet">{numbered(shown.byId.get(item.id) ?? item)}</span> <b>{item.title}</b></a>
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
  const marked = markedThere(of, history, useContext(PeopleContext));
  if (!marked) return null;
  const { who, at } = marked;
  const on = inTool(of.tool);
  return (
    <div className="lost" role="note">
      <p><b>{who ? `${who} marked it complete ${on}` : at ? `It was marked complete ${on}` : `It is marked complete ${on}`}</b>{at && <>, <When at={at} /></>}. Is it done here too?</p>
      <button type="button" onClick={yes}>Yes, it is done</button>
    </div>
  );
}

/** Why something that changed here is another on its card, on a board where what changes here goes there, and why it has none yet. */
export function StaysOf({ item, whole, then }: { item: Item; whole: ItemWhole; /** Before something is pressed that goes with it. */ then: (event: MouseEvent) => void }) {
  const shown = useShown();
  const boards = useBoards();
  const all = boards.flatMap((board) => (board.stays ?? []).filter(({ number }) => number === item.number).map((one) => ({ ...one, board })));
  const says = [...new Set(all.map(({ board }) => board))].map((board) => allStays(all.filter((one) => one.board === board && !isOfItsCard(one)), hasHere(shown, item, board))).filter(Boolean).join(" ");
  const card = whole.elsewhere ? undefined : all.find((one) => isOfItsCard(one) && (!isAsked(one) || isUnclear(one, whole)));
  if (!card) return says ? <p className="quiet small when-done"><b>Does not go to {tellsOf(all[0]!.board).tool}:</b> {says}</p> : null;
  const words = staysSaid(card, hasHere(shown, item, card.board));
  if (card.why === "waits") return <p className="quiet small when-done">{words}</p>;
  return (
    <div className="lost" role="note">
      <p>{words}</p>
      {isAsked(card) && <TwoWays item={item} whole={whole} of={card} then={then} />}
    </div>
  );
}
/** Whether that says why something has no card yet, and not what of it does not go to one. */
const isOfItsCard = (one: StaysHere): boolean => one.why === "waits" || one.why === "unread" || isAsked(one);

/** Where nobody knows whether something has a card: the way to where that can be, and the way to one all the same. */
function TwoWays({ item, whole, of, then }: { item: Item; whole: ItemWhole; of: StaysHere; then: (event: MouseEvent) => void }) {
  const { act } = useTeam();
  const boards = useBoards();
  const to = goingTo(item, whole, boards)?.board;
  const link = boards.find(({ name }) => name === of.on)?.link;
  const isJira = toolHere(boards) === "Jira";
  return (
    <>
      {link && <a className="button" href={link} target="_blank" rel="noopener noreferrer">Look {isJira ? "in" : "on"} {of.on} <Icon is="out" /></a>}
      {to && <button type="button" onClick={(event) => (then(event), act({ do: "onto", id: item.id, board: { id: to.id, name: to.name }, ...(of.asked_at && { unclear: of.asked_at }) }))}>{isJira ? "Put it there" : "Make a card"}</button>}
    </>
  );
}

/** The boards of another tool that are followed, while that is on. */
export function useBoards(): readonly BoardFollowed[] {
  const followed = useFollowed();
  const isOn = useFollows();
  return (isOn && followed?.boards) || NO_BOARDS;
}
const NO_BOARDS: readonly BoardFollowed[] = [];
/** The name of the tool whose boards these are: a team follows one tool. */
export const toolHere = (boards: readonly BoardFollowed[]): string => tellsOf(boards[0] ?? {}).tool;

/** Whether an open work item that has no card goes on a board there too, in the words of its line; nothing where there is nothing to say. */
export function whetherItGoes(item: Item, whole: ItemWhole, boards: readonly BoardFollowed[]): string | undefined {
  if (item.kind || item.state !== "open" || whole.elsewhere) return undefined;
  const to = goingTo(item, whole, boards);
  if (!to) return boards.some(takesNew) ? "Only here" : undefined;
  const { board: { name, tool, stays = [] }, waits } = to;
  // Why stands under it.
  if (stays.some((one) => one.number === item.number && (!isAsked(one) || isUnclear(one, whole)))) return `Not ${tool === "jira" ? "in" : "on"} ${name} yet`;
  return waits ? `Waits to go to ${name}` : `On its way to ${name}`;
}

const HERE = "here";
/** Whether a work item goes on a board there too, and on which. `chosen` is a board's id, "" for none, and `item` one that is here already. */
export function PickBoard({ label, about, list, chosen, item, over, at, close, pick }: { label: string; /** What is to be said before it can go on any. */ over?: ReactNode; about?: string; list: string; chosen: string; item?: Item; at?: At | undefined; close: () => void; pick: (board: BoardFollowed | undefined) => void }) {
  const all = useBoards();
  const boards = all.filter(takesNew);
  const hasFiles = useTrial("files") !== undefined;
  const [only] = boards;
  const options: Option[] = [{ key: HERE, name: "Only here", mark: <Icon is="home" /> }, ...boards.map((board): Option => ({ key: board.id, name: thereToo(board), mark: <Icon is="board" />, isOff: !!over }))];
  return (
    <Pick
      label={label} about={about} hint="Where does it go?" at={at} close={close} digits options={options} chosen={chosen || HERE} over={over}
      under={boards.length === 0 ? `No ${tellsOf(all[0] ?? {}).board} ${tellsOf(all[0] ?? {}).at} takes new work now.` : item ? becomes(item, boards, hasFiles) : boards.length === 1 ? readBy(only!, list) : "Everybody who can read a board on Trello reads what goes there."}
      pick={(key) => key !== (chosen || HERE) && pick(boards.find(({ id }) => id === key))}
    />
  );
}

/** The same choice for a work item that is there already and has no card. */
export function Onto({ item, at, close }: { item: Item; at?: At | undefined; close: () => void }) {
  const { act, store } = useTeam();
  const boards = useBoards();
  const whole = store.whole(item.id);
  if (!whole) return null;
  const unclear = boards.flatMap(({ stays = [] }) => stays).find((one) => one.number === item.number && isUnclear(one, whole));
  const over = unclear && (
    <div className="lost" role="note">
      <p>{toolHere(boards) === "Jira" ? `First say whether it is in ${unclear.on} already.` : `First say whether it has a card on ${unclear.on} already.`}</p>
      <TwoWays item={item} whole={whole} of={unclear} then={close} />
    </div>
  );
  return <PickBoard label={`Where ${item.number || "it"} goes`} about={`${item.number || ""} ${item.title}`.trim()} list={item.list} item={item} over={over} chosen={goingTo(item, whole, boards)?.board.id ?? ""} at={at} close={close} pick={(board) => act({ do: "onto", id: item.id, board: board ? { id: board.id, name: board.name } : null })} />;
}

/** What is said of a work item that does not go to its card on a board. */
export const hasHere = (shown: Shown, { list, assignee, assignee_id }: Item, { name, tool, writes }: BoardFollowed): Has =>
  ({ board: name, list: shown.lists.find(({ key }) => key === list)?.name, who: called(shown, assignee), isYou: assignee_id !== undefined && assignee_id === shown.you, ...(tool === "jira" && { jira: { again_hours: writes?.again_hours ?? 1 } }) });

/** What the card says that has no place in a work item. It is no part of the description, so it stands under it, and is changed there. */
export function Added({ of }: { of: Elsewhere }) {
  const { added } = of;
  const shown = useShown();
  const open = useOpenItem();
  const rows = rowsOf(of);
  const due = rows.length > 0 ? undefined : dueWords(of);
  // That it is marked as complete stands at its card.
  if (!added || !(added.title || added.ticks || due || rows.length > 0)) return null;
  const on = toolName(of.tool);
  // One that is here has its title and opens here. Of another only its key is said: whoever reads this may not be let in to it there.
  const named = ({ key, link }: AddedLine) => {
    const item = shown.items.find((one) => one.key === key);
    if (item) return <a href={open.address(item.id)} data-id={item.id} onClick={(event) => open.click(event, item.id)}>{key} {item.title}</a>;
    return link ? <a href={link} target="_blank" rel="noopener noreferrer">{key}</a> : key;
  };
  return (
    <section className="added" aria-label={of.key ? `What ${on} says too` : `What the card on ${on} says too`}>
      {added.title && <p><span className="quiet">The whole title: </span>{added.title}</p>}
      {added.ticks?.map(({ name, items }, at) => (
        <div key={at}>
          {name && <h2>{name}</h2>}
          <ul aria-label={name || "Checklist"}>
            {items.map(({ text, done }, nth) => <li key={nth}><span role="img" aria-label={done ? "Done:" : "Not done:"} className={done ? "box done" : "box"} /><span>{text}</span></li>)}
          </ul>
        </div>
      ))}
      {rows.length > 0 && (
        <dl>
          {rows.map(({ name, all }) => (
            <div key={name}>
              <dt className="quiet">{name}</dt>
              <dd>{all.map((one, nth) => <div key={nth}>{one.text}{one.text && one.key && " "}{one.key && named(one)}</div>)}</dd>
            </div>
          ))}
        </dl>
      )}
      {due && <p>{due}</p>}
      <p className="quiet small">You can change {added.ticks || [added.title, due].filter(Boolean).length + rows.length > 1 ? "these" : "this"} {inTool(of.tool)}.</p>
    </section>
  );
}

/** How many comments stayed there. Why is not said: it is another reason for each. */
export const LeftThere = ({ of }: { of: Elsewhere }) => of.comments_left ? (
  <p className="quiet small left-there">{of.comments_left === 1 ? "1 comment" : `${of.comments_left} comments`} stayed {inTool(of.tool)}.</p>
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
