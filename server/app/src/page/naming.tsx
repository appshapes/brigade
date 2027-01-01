// The name that the board shows somebody with, in place of their label, and the line that the page People has of what they do: one's own, or
// anybody's for the team's owner.

import { useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import { ask, Failed, sentence } from "../core/ask.ts";
import { oneLine } from "../core/acts.ts";
import { called } from "../core/called.ts";
import type { Person } from "../shapes.ts";
import { Dialog, type At } from "./dialog.tsx";
import { Grows } from "./grows.tsx";
import { useShown, useTeam } from "./team.tsx";

/** What somebody goes by where nobody gave them a name, and beside it where somebody did. */
export const labelOf = ({ name, named }: Pick<Person, "name" | "named">): string => named?.label || name;

/** The most characters of what is said of somebody, and with how few left the window counts them. */
const MOST = 80;
const FEW = 15;

export function NameIt({ person: id, not, at, close }: { person: string; not?: string | undefined; at?: At | undefined; close: () => void }): ReactNode {
  const { store } = useTeam();
  const shown = useShown();
  const person = shown.people.find((one) => one.id === id);
  // What stood here when the window came. What nobody touched is not sent, so that it takes nothing from somebody else's hand.
  const [had] = useState({ name: person?.named ? person.name : "", says: person?.says ?? "" });
  const [name, setName] = useState(had.name);
  const [says, setSays] = useState(had.says);
  const [error, setError] = useState<string>();
  const [isSent, setSent] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  const line = useRef<HTMLTextAreaElement>(null);
  const [isOfLine, setOfLine] = useState(false);
  if (!person) return null;
  const label = labelOf(person);
  const isOwn = id === shown.you;
  const { gateway } = person;
  // As an answer, the window can be sent with a name alone: without one, and with their label, they have none of their own.
  const isNone = !!not && ["", label].includes(oneLine(name));
  const send = async (event: FormEvent) => {
    event.preventDefault();
    if (isSent || isNone) return;
    const whom = { team_ref: store.team_ref, person_id: id, ...(oneLine(name) !== had.name && { name: oneLine(name) }) };
    const isSaid = oneLine(says) !== had.says;
    if (!isSaid && whom.name === undefined) return close();
    setSent(true);
    try {
      await (isSaid ? ask("describe-person", { ...whom, says: oneLine(says) }) : ask("name-person", whom));
      close();
    } catch (error) {
      setSent(false);
      setError(error instanceof Failed && error.reason === "name_taken" ? "Somebody else in the team has that name, or had it." : sentence(error));
      const isOfLine = error instanceof Failed && error.field === "says";
      setOfLine(isOfLine);
      (isOfLine ? line : field).current?.focus();
    }
  };
  const ofName = !oneLine(name)
    ? `Without a name the board shows ${gateway?.name ?? called(shown, label)}.`
    : gateway ? `Everybody in ${shown.team_name} sees this name for ${gateway.name}.`
    : `Everybody in ${shown.team_name} sees this name${isOwn ? `. ${label.includes("@") ? "Your address" : `“${label}”`} stays on the page People.` : ` for ${label}.`}`;
  // The server counts characters. A browser counts some of them, as an emoji, for two, and would refuse one as the last.
  const left = MOST - [...says].length;
  const ofLine = left <= FEW ? `${left} ${left === 1 ? "character" : "characters"} left.`
    : gateway && !oneLine(says) ? `Without a description the page People shows “${gateway.says}”.`
    : `Everybody in ${shown.team_name} sees it on the page People, below the name.`;
  const saves = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
    event.preventDefault();
    event.currentTarget.form!.requestSubmit();
  };
  const isWrong = (ofLine: boolean) => (error && isOfLine === ofLine ? true : undefined);
  return (
    <Dialog label={isOwn ? `You in ${shown.team_name}` : person.name} close={close} as="picker" at={at}>
      <form className="what-for" onSubmit={(event) => void send(event)}>
        {not && <p className="quiet">With a name from you, “{person.name}” stays a person and is not the gateway {not}.</p>}
        <label htmlFor="person-name">{isOwn ? "Your name" : "Name"}</label>
        <input
          ref={field} id="person-name" type="text" autoFocus autoComplete="off" maxLength={128} value={name}
          aria-describedby={isWrong(false) ? "person-name-says person-name-error" : "person-name-says"} aria-invalid={isWrong(false)}
          onChange={({ target }) => (setName(target.value), setError(undefined))}
        />
        <p id="person-name-says" className="quiet small">{ofName}</p>
        <label htmlFor="person-line">{isOwn ? "What you do" : gateway ? "What it does" : "What they do"} <span className="quiet">optional</span></label>
        <Grows
          box={line} id="person-line" autoComplete="off" value={says} set={(text) => (setSays([...text.replace(/\s*\n\s*/g, " ")].slice(0, MOST).join("")), setError(undefined))} onKeyDown={saves}
          aria-describedby={isWrong(true) ? "person-line-says person-name-error" : "person-line-says"} aria-invalid={isWrong(true)}
        />
        <p id="person-line-says" className="quiet small">{ofLine}</p>
        {error && <p id="person-name-error" role="alert">{error}</p>}
        <button type="submit" className="first" disabled={isNone}>Save</button>
      </form>
    </Dialog>
  );
}
