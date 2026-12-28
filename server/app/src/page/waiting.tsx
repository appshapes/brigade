// What something can wait on, for whoever picks it: the people, the work items, and what for.

import { useId, useState, type FormEvent } from "react";
import type { Item } from "../shapes.ts";
import { oneLine } from "../core/acts.ts";
import { onProject } from "../core/named.ts";
import { requirementOf } from "../core/project.ts";
import { hasEnded, hasWords } from "../core/view.ts";
import type { Shown } from "../core/store.ts";
import { Dialog, type At, type Option } from "./dialog.tsx";
import { called, Face, ItemMark, numbered } from "./looks.tsx";
import { useShown } from "./team.tsx";

/** Whether a question there asks somebody: there is anybody else, and it is work on the lists, or something that is asked for still. */
export function canAsk(shown: Shown, id: string): boolean {
  if (!shown.people.some((one) => one.id !== shown.you)) return false;
  const item = shown.byId.get(id);
  if (item) return item.stands === "lists";
  const { project, requirement } = onProject(id) ?? {};
  if (!shown.projects?.some((one) => one.id === project)) return false;
  return !requirement || !["dropped", "replaced"].includes(requirementOf(shown.pages, id)?.one.reads ?? "dropped");
}

/** The team's people, whoever reads first. */
export function peopleOf(shown: Shown): Option[] {
  const you = shown.people.find(({ id }) => id === shown.you);
  const people = [...(you ? [you] : []), ...shown.people.filter((person) => person !== you).sort((a, b) => a.name.localeCompare(b.name))];
  return people.map(({ id, name, named }): Option => ({
    key: id, name: called(shown, name), also: id === shown.you ? `me ${name} ${named?.label ?? ""}` : `${name} ${named?.label ?? ""}`, mark: <Face name={name} id={id} />,
    ...(id === shown.you ? { hint: "you" } : called(shown, name) === name ? (named?.label ? { hint: named.label } : {}) : { hint: name }),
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
