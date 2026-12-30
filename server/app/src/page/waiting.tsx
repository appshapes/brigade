// What something can wait on, for whoever picks it: the people, the work items, and what for.

import { useId, useState, type FormEvent } from "react";
import type { Item, Person } from "../shapes.ts";
import { oneLine } from "../core/acts.ts";
import { cameWith } from "../core/elsewhere.ts";
import { hasEnded, hasWords } from "../core/view.ts";
import type { Shown } from "../core/store.ts";
import { Dialog, type At, type Option } from "./dialog.tsx";
import { called, Face, ItemMark, numbered } from "./looks.tsx";
import { useShown } from "./team.tsx";

/** Somebody to whom something new can be put: who can read the board no more is not one, though they stay named on what they have. */
export const reached = (shown: Shown, id: string | undefined): Person | undefined => shown.people.find((one) => one.id === id && !shown.gone.includes(one.id));

/** The same, and they can be asked: one who came with another tool, such as Trello, and cannot read the board yet would never hear of it. */
export const askable = (shown: Shown, id: string | undefined): Person | undefined => {
  const person = reached(shown, id);
  return person?.not_here ? undefined : person;
};

/** Those of them who can be asked. */
export const askableOf = (shown: Shown): Option[] => peopleOf(shown).filter(({ key }) => askable(shown, key));

/** The team's people to whom something new can be put, whoever reads first. */
export function peopleOf(shown: Shown): Option[] {
  const you = shown.people.find(({ id }) => id === shown.you);
  const people = [...(you ? [you] : []), ...shown.people.filter((person) => person !== you && !shown.gone.includes(person.id)).sort((a, b) => a.name.localeCompare(b.name))];
  return people.map(({ id, name, named, ...one }): Option => ({
    key: id, name: called(shown, name), also: id === shown.you ? `me ${name} ${named?.label ?? ""}` : `${name} ${named?.label ?? ""}`, mark: <Face name={name} id={id} />,
    ...(id === shown.you ? { hint: "you" } : cameWith(one) ? { hint: `on ${cameWith(one)}` } : called(shown, name) === name ? (named?.label ? { hint: named.label } : {}) : { hint: name }),
  }));
}

/** The work items with these words that something can wait on, and before anything is typed those that are `near`; `not` are left out. */
export function workFor(shown: Shown, typed: string, near: (item: Item) => boolean, not: (item: Item) => boolean): Option[] {
  const words = typed.trim();
  const all = shown.items.filter((one) => !not(one) && one.stands !== "done" && !hasEnded(one) && (words ? hasWords(one, words) : near(one)));
  return all.reverse().slice(0, 20).map((one): Option => ({ key: one.id, name: `${numbered(one)} ${one.title}`, also: words, mark: <ItemMark shown={shown} item={one} /> }));
}

/** What is waited for from somebody: without that they would not know what to do. */
export function WhatFor({ label, about, at, close, send }: { label: string; about?: string | undefined; at?: At | undefined; close: () => void; send: (words: string) => void }) {
  const shown = useShown();
  const [words, setWords] = useState("");
  const id = useId();
  const done = (event: FormEvent) => {
    event.preventDefault();
    const text = oneLine(words);
    if (!text) return;
    close();
    send(text);
  };
  return (
    <Dialog label={label} close={close} as="picker" at={at}>
      {about && <p className="about-it">{about}</p>}
      <form className="what-for" onSubmit={done}>
        <label htmlFor={id}>{label}</label>
        <input id={id} type="text" autoFocus required autoComplete="off" placeholder="a yes to the wording" maxLength={shown.limits.wait} value={words} onChange={({ target }) => setWords(target.value)} />
        <button type="submit" className="first" disabled={!words.trim()}>Wait for it</button>
      </form>
    </Dialog>
  );
}
