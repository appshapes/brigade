// The name that the board shows somebody with, in place of their label: one's own, or anybody's for the team's owner.

import { useRef, useState, type FormEvent, type ReactNode } from "react";
import { ask, Failed, sentence } from "../core/ask.ts";
import { oneLine } from "../core/acts.ts";
import { called } from "../core/called.ts";
import type { Person } from "../shapes.ts";
import { Dialog, type At } from "./dialog.tsx";
import { useShown, useTeam } from "./team.tsx";

/** What somebody goes by where nobody gave them a name, and beside it where somebody did. */
export const labelOf = ({ name, named }: Pick<Person, "name" | "named">): string => named?.label || name;

export function NameIt({ person: id, at, close }: { person: string; at?: At | undefined; close: () => void }): ReactNode {
  const { store } = useTeam();
  const shown = useShown();
  const person = shown.people.find((one) => one.id === id);
  const [name, setName] = useState(person?.named ? person.name : "");
  const [error, setError] = useState<string>();
  const [isSent, setSent] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  if (!person) return null;
  const label = labelOf(person);
  const isOwn = id === shown.you;
  const send = async (event: FormEvent) => {
    event.preventDefault();
    if (isSent) return;
    setSent(true);
    try {
      await ask("name-person", { team_ref: store.team_ref, person_id: id, name: oneLine(name) });
      close();
    } catch (error) {
      setSent(false);
      setError(error instanceof Failed && error.reason === "name_taken" ? "Somebody else in the team has that name, or had it." : sentence(error));
      field.current?.focus();
    }
  };
  const says = !oneLine(name)
    ? `Without a name the board shows ${called(shown, label)}.`
    : `Everybody in ${shown.team_name} sees this name${isOwn ? `. ${label.includes("@") ? "Your address" : `“${label}”`} stays on the page People.` : ` for ${label}.`}`;
  const what = isOwn ? `Your name in ${shown.team_name}` : `The name of ${called(shown, label)}`;
  return (
    <Dialog label={what} close={close} as="picker" at={at}>
      <form className="what-for" onSubmit={(event) => void send(event)}>
        <label htmlFor="person-name">{what}</label>
        <input
          ref={field} id="person-name" type="text" autoFocus autoComplete="off" maxLength={128} value={name}
          aria-describedby={error ? "person-name-says person-name-error" : "person-name-says"} aria-invalid={error ? true : undefined}
          onChange={({ target }) => (setName(target.value), setError(undefined))}
        />
        <p id="person-name-says" className="quiet small">{says}</p>
        {error && <p id="person-name-error" role="alert">{error}</p>}
        <button type="submit" className="first">Save</button>
      </form>
    </Dialog>
  );
}
