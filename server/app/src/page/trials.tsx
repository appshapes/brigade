// The owner's switches of the features in trial (work item 751). It is one piece, so that it can stand elsewhere.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ask, Failed, sentence } from "../core/ask.ts";
import { trialGoes } from "../core/files-go.ts";
import { heardTrials, IN_TRIAL } from "../core/trials.ts";
import type { PeopleAnswer, SendsTo, Switch, TrialsAnswer } from "../shapes.ts";
import { atOf, PickSome, type At } from "./dialog.tsx";
import { Face } from "./looks.tsx";
import { EndsIt, SendsThere } from "./sends.tsx";
import { useShown, wasAnOwners } from "./team.tsx";
import { useWhere } from "./ui.tsx";

const NAMES: [Switch["is"], string][] = [["off", "Off"], ["some", "Chosen people"], ["everybody", "Everybody"]];
/** So many names stand beside a switch; of more, three and how many more there are. */
const FEW = 4;

const listed = (names: string[], more: number): string =>
  more > 0 ? `${names.join(", ")} and ${more} more` : names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names.join("");

const same = (a: string[], b: string[]): boolean => a.length === b.length && a.every((one) => b.includes(one));

/** `people` is who is in the team, as the page has them, `nameOf` what it calls each, and `again` reads them again. */
export function TrialSwitches({ people, nameOf, again }: { people: PeopleAnswer["people"]; nameOf: (id: string) => string; again: () => void }) {
  const team = useWhere().team!;
  const { you } = useShown();
  const [trials, setTrials] = useState<Switch[]>();
  const [error, setError] = useState("");
  const [isSending, setSending] = useState(false);
  const [picks, setPicks] = useState<{ name: Switch["name"]; at: At }>();
  /** Where changes go of which the owner is asked whether that is to end, as it stood then. */
  const [stops, setStops] = useState<{ name: Switch["name"]; boards: readonly SendsTo[] }>();
  // What is asked has a number, and an answer says nothing any more once a later one was heard. One that fails takes nothing from those before it.
  const asked = useRef(0);
  const heard = useRef<{ nth: number; answer?: TrialsAnswer }>({ nth: 0 });
  /** The latest that was heard, with this one. */
  const hear = useCallback((nth: number, answer: TrialsAnswer): TrialsAnswer => {
    if (nth < heard.current.nth) return heard.current.answer!;
    heard.current = { nth, answer };
    heardTrials(team, answer, you);
    setTrials(answer.trials);
    return answer;
  }, [team, you]);
  const read = useCallback(async () => {
    const nth = ++asked.current;
    return hear(nth, await ask("trials", { team_ref: team }));
  }, [team, hear]);
  // Whoever left the team is off every list, so the lists are read again when the people are.
  useEffect(() => {
    read().catch((error) => setError(sentence(error)));
  }, [read, people]);
  /** After a switch that failed, which may be set all the same, until the server says how it stands. */
  const isHere = useRef(true);
  useEffect(() => ((isHere.current = true), () => void (isHere.current = false)), []);
  const readsAgain = async () => {
    for (let wait = 1000; isHere.current; wait = Math.min(wait * 2, 15_000)) {
      try {
        return await read();
      } catch (error) {
        if (!(error instanceof Failed) || !error.retryable) return;
        await new Promise((over) => setTimeout(over, error.wait ?? wait));
      }
    }
  };

  /** Nothing goes to these boards any more: the page says so at once, and then what the server says. */
  const ended = (ids: readonly string[]) => {
    const answer = heard.current.answer;
    if (answer) hear(++asked.current, { ...answer, trials: answer.trials.map(({ sends_to, ...one }) => {
      const left = sends_to?.filter(({ id }) => !ids.includes(id)) ?? [];
      return { ...one, ...(left.length > 0 && { sends_to: left }) };
    }) });
    void readsAgain();
  };

  const sets = async (name: Switch["name"], to: ({ is: "off" | "everybody" } | { is: "some"; people: string[] }) & { goes_to?: string[] }) => {
    if (isSending) return;
    setSending(true);
    setError("");
    const before = asked.current;
    try {
      const answer = await ask("trial", { team_ref: team, name, ...to });
      const isAlone = before === asked.current;
      hear(++asked.current, answer);
      // Somebody left while it was on its way, and may still be on the list that it answered.
      if (!isAlone) void readsAgain();
    } catch (error) {
      if (wasAnOwners(team, error)) return;
      setError(sentence(error));
      // Whoever was chosen may have left the team, so that they are read again too.
      again();
      const now = (await readsAgain())?.trials.find((one) => one.name === name);
      // The server did it, and only its answer was lost.
      if (now?.is === to.is && (to.is !== "some" || same(now.people ?? [], to.people))) setError("");
    } finally {
      setSending(false);
    }
  };
  // Whoever turns one off, or on for everybody, and then chooses people again, finds the ones they had chosen.
  const [had, setHad] = useState<Partial<Record<Switch["name"], string[]>>>({});
  useEffect(() => {
    const some = (trials ?? []).flatMap(({ name, people }) => (people?.length ? [[name, people]] : []));
    if (some.length > 0) setHad((had) => ({ ...had, ...Object.fromEntries(some) }));
  }, [trials]);
  // "Change…" goes with the last who was chosen, and the focus goes on to the switch.
  const list = useRef<HTMLUListElement>(null);
  const changed = useRef<Switch["name"]>(undefined);
  useLayoutEffect(() => {
    const name = changed.current;
    if (!name || trials?.find((one) => one.name === name)?.is === "some") return;
    changed.current = undefined;
    if (document.activeElement === document.body) list.current?.querySelector<HTMLElement>(`[data-trial="${name}"] [aria-pressed="true"]`)?.focus();
  }, [trials]);
  // Whoever comes from a page that is no longer on is taken to where it is said, once that is there.
  const title = useRef<HTMLHeadingElement>(null);
  const isThere = !!trials?.length;
  useEffect(() => {
    // Whoever is somewhere on the page already stays there. A click in Safari gives the focus to the page itself, and not to the button.
    const isNowhere = document.activeElement === document.body || document.activeElement?.id === "main";
    if (!isThere || location.hash !== `#${IN_TRIAL}` || !isNowhere) return;
    title.current?.scrollIntoView({ block: "start" });
    title.current?.focus({ preventScroll: true });
  }, [isThere]);
  /** The switch that the focus goes back to once the window is gone and the page has drawn what came of it. */
  const back = useRef<Switch["name"]>(undefined);
  const closes = () => {
    back.current = stops?.name;
    setStops(undefined);
  };
  // To the button, or where it went with the last board, to the part of the switch that is pressed.
  useLayoutEffect(() => {
    if (stops || !back.current) return;
    const row = `[data-trial="${back.current}"]`;
    back.current = undefined;
    const to = (part: string) => list.current?.querySelector<HTMLElement>(`${row} ${part}`);
    (to("[data-stops]") ?? to('[aria-pressed="true"]'))?.focus();
  }, [stops]);
  const isYou = (id: string) => id === you;
  const youFirst = (a: string, b: string) => Number(isYou(b)) - Number(isYou(a));
  // Whom the server takes: somebody who is there by an account or a computer.
  const there = useMemo(() => people.filter(({ removed, accounts, installations }) => !removed && (accounts?.length || installations?.some(({ active }) => active))).map(({ person_id }) => person_id), [people]);
  if (!trials?.length) return error ? <section className="trials"><h2>In trial</h2><p role="alert" className="warn">{error}</p></section> : null;
  const picked = trials.find(({ name }) => name === picks?.name);
  const before = picked && had[picked.name]?.filter((id) => there.includes(id));
  const chosen = picked?.people ?? (before?.length ? before : you ? [you] : []);
  return (
    <section className="trials">
      <h2 id={IN_TRIAL} ref={title} tabIndex={-1}>In trial</h2>
      <p className="quiet">New parts of the app that you can try before everybody gets them. Only owners see these switches.</p>
      {error && <p role="alert" className="warn">{error}</p>}
      <ul ref={list} className="switches">
        {trials.map(({ name, title, says, is, people = [], whole, goes_to = [], sends_to = [] }) => {
          const ids = people.toSorted(youFirst);
          const first = ids.slice(0, ids.length > FEW ? 3 : FEW);
          return (
            <li key={name} data-trial={name}>
              <span className="its-words"><b>{title}</b><span className="small quiet">{says}</span>{goes_to.length > 0 && <span className="small">{trialGoes(goes_to.map(({ name }) => name))}</span>}<SendsThere tool={name} boards={sends_to} isOn={is !== "off"} stops={() => setStops({ name, boards: sends_to })} /></span>
              <span className="either" role="group" aria-label={`${title} is on for`}>
                {NAMES.filter(([key]) => !whole || key !== "some").map(([key, says]) => (
                  <button
                    key={key} type="button" aria-pressed={is === key} aria-disabled={isSending} aria-haspopup={key === "some" ? "dialog" : undefined}
                    onClick={(event) => (key === "some" ? isSending || setPicks({ name, at: atOf(event) }) : is === key || void sets(name, { is: key, ...(key === "everybody" && goes_to.length > 0 && { goes_to: goes_to.map(({ id }) => id) }) }))}
                  >
                    {says}
                  </button>
                ))}
              </span>
              {is === "some" && (
                <span className="its-chosen">
                  <span className="faces" aria-hidden="true">{first.map((id) => <Face key={id} name={nameOf(id)} id={id} />)}</span>
                  <span className="cut">{listed(first.map((id) => (isYou(id) ? "You" : nameOf(id))), ids.length - first.length)}</span>
                  <button type="button" className="plain" aria-haspopup="dialog" aria-disabled={isSending} aria-label={`Change who has ${title}`} onClick={(event) => isSending || ((changed.current = name), setPicks({ name, at: atOf(event) }))}>Change…</button>
                </span>
              )}
            </li>
          );
        })}
      </ul>
      {stops && <EndsIt tool={stops.name} boards={stops.boards} ended={ended} again={() => void readsAgain()} close={closes} />}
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
