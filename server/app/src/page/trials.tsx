// The owner's switches of the features in trial (work item 751). It is one piece, so that it can stand elsewhere.

import { useCallback, useEffect, useMemo, useState } from "react";
import { ask, inTurn, sentence } from "../core/ask.ts";
import { setTrial } from "../core/trials.ts";
import type { PeopleAnswer, Switch, TrialsAnswer } from "../shapes.ts";
import { atOf, PickSome, type At } from "./dialog.tsx";
import { Face } from "./looks.tsx";
import { useShown } from "./team.tsx";
import { useWhere } from "./ui.tsx";

const NAMES: [Switch["is"], string][] = [["off", "Off"], ["some", "Chosen people"], ["everybody", "Everybody"]];
/** So many names stand beside a switch; of more, three and how many more there are. */
const FEW = 4;

const listed = (names: string[], more: number): string =>
  more > 0 ? `${names.join(", ")} and ${more} more` : names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names.join("");

/** `people` is who is in the team, as the page has them, and `nameOf` what it calls each. */
export function TrialSwitches({ people, nameOf }: { people: PeopleAnswer["people"]; nameOf: (id: string) => string }) {
  const team = useWhere().team!;
  const { you } = useShown();
  const [trials, setTrials] = useState<Switch[]>();
  const [error, setError] = useState("");
  const [isSending, setSending] = useState(false);
  const [picks, setPicks] = useState<{ name: Switch["name"]; at: At }>();
  // An answer that was asked for before another one says nothing after it.
  const [next] = useState(inTurn);
  const hear = useCallback(async (asking: Promise<TrialsAnswer>) => {
    const isNews = next();
    const answer = await asking;
    if (isNews()) setTrials(answer.trials);
  }, [next]);
  // Whoever left the team is off every list, so the lists are read again when the people are.
  useEffect(() => {
    hear(ask("trials", { team_ref: team })).catch((error) => setError(sentence(error)));
  }, [hear, team, people]);

  const sets = async (name: Switch["name"], to: { is: "off" | "everybody" } | { is: "some"; people: string[] }) => {
    if (isSending) return;
    setSending(true);
    setError("");
    try {
      await hear(setTrial({ team_ref: team, name, ...to }, you));
    } catch (error) {
      setError(sentence(error));
    } finally {
      setSending(false);
    }
  };
  const isYou = (id: string) => id === you;
  const youFirst = (a: string, b: string) => Number(isYou(b)) - Number(isYou(a));
  // Whom the server takes: somebody who is there by an account or a computer.
  const there = useMemo(() => people.filter(({ removed, accounts, installations }) => !removed && (accounts?.length || installations?.some(({ active }) => active))).map(({ person_id }) => person_id), [people]);
  if (!trials?.length) return error ? <p role="alert" className="warn">{error}</p> : null;
  const picked = trials.find(({ name }) => name === picks?.name);
  const chosen = picked?.people ?? (you ? [you] : []);
  return (
    <section className="trials">
      <h2>In trial</h2>
      <p className="quiet">New parts of the app that you can try before everybody gets them. Only you, who own the team, see these switches.</p>
      {error && <p role="alert" className="warn">{error}</p>}
      <ul className="switches">
        {trials.map(({ name, title, says, is, people = [] }) => {
          const ids = people.toSorted(youFirst);
          const first = ids.slice(0, ids.length > FEW ? 3 : FEW);
          return (
            <li key={name}>
              <span className="its-words"><b>{title}</b><span className="small quiet">{says}</span></span>
              <span className="either" role="group" aria-label={`${title} is on for`}>
                {NAMES.map(([key, says]) => (
                  <button
                    key={key} type="button" aria-pressed={is === key} aria-disabled={isSending} aria-haspopup={key === "some" ? "dialog" : undefined}
                    onClick={(event) => (key === "some" ? isSending || setPicks({ name, at: atOf(event) }) : is === key || void sets(name, { is: key }))}
                  >
                    {says}
                  </button>
                ))}
              </span>
              {is === "some" && (
                <span className="its-chosen">
                  <span className="faces" aria-hidden="true">{first.map((id) => <Face key={id} name={nameOf(id)} id={id} />)}</span>
                  <span className="cut">{listed(first.map((id) => (isYou(id) ? "You" : nameOf(id))), ids.length - first.length)}</span>
                  <button type="button" className="plain" aria-haspopup="dialog" aria-disabled={isSending} aria-label={`Change who has ${title}`} onClick={(event) => isSending || setPicks({ name, at: atOf(event) })}>Change…</button>
                </span>
              )}
            </li>
          );
        })}
      </ul>
      {picks && picked && (
        <PickSome
          label={`Who has ${picked.title}`} hint="Who is to have it?" at={picks.at} close={() => setPicks(undefined)} chosen={chosen}
          options={there.toSorted((a, b) => youFirst(a, b) || Number(chosen.includes(b)) - Number(chosen.includes(a))).map((id) => ({ key: id, name: nameOf(id), mark: <Face name={nameOf(id)} id={id} />, ...(isYou(id) && { hint: "you" }) }))}
          pick={(keys) => void sets(picks.name, keys.length ? { is: "some", people: keys } : { is: "off" })}
        />
      )}
    </section>
  );
}
