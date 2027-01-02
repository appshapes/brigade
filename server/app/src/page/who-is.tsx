// Who somebody of another tool is here, on the page of the board that came from there: everybody reads it, and an owner of the team changes it
// (work item 769).

import { useEffect, useRef, useState } from "react";
import { ask, LOADS, sentence } from "../core/ask.ts";
import { allThere, goesSaid, type OneThere } from "../core/in-step.ts";
import { count, tellsOf, type Tells } from "../core/look.ts";
import type { BoardFollowed, PersonId, SpaceLooked } from "../shapes.ts";
import { Choose, Dialog, Pick } from "./dialog.tsx";
import { Invites } from "./elsewhere.tsx";
import { Its, useAct } from "./in-step.tsx";
import { called, Face } from "./looks.tsx";
import { useShown, useTeam } from "./team.tsx";
import { peopleOf } from "./waiting.tsx";

const NOBODY = "";
/** The place of somebody there on the page, which an address can lead to. */
export const placeOfThere = (member: string): string => `there-${member}`;

/** What each of them has in all of these spaces together. */
export function hasOf(spaces: readonly Pick<BoardFollowed, "space">[]): SpaceLooked["has"] {
  const all: SpaceLooked["has"] = {};
  for (const { space } of spaces) for (const [id, { key, cards }] of Object.entries(space?.has ?? {})) all[id] = { key: all[id]?.key || key, cards: (all[id]?.cards ?? 0) + cards };
  return all;
}
/** What somebody has who shares their name with another there: it tells the two apart. */
export const HasWork = ({ of }: { of: SpaceLooked["has"][string] | undefined }) => (
  <span className="its-work quiet small">has {of?.cards ? `${of.key}${of.cards > 1 ? ` and ${count(of.cards - 1)} more` : ""}` : "no work item here"}</span>
);

/** `canChange`: whoever looks is an owner of the team, and no board is on its way or being let go of. */
export function WhoIsWho({ tool, has = {}, isYours, canChange }: { tool: "trello" | "jira"; has?: SpaceLooked["has"] | undefined; isYours: boolean; canChange: boolean }) {
  const t = tellsOf({ tool });
  const shown = useShown();
  const [asks, setAsks] = useState<{ of: OneThere; to: PersonId }>();
  /** What they said and the board does not show yet, by whom there. */
  const [said, setSaid] = useState<Record<string, PersonId>>({});
  const [done, setDone] = useState<string>();
  const { store: { team_ref } } = useTeam();
  const { failed, isSent, run } = useAct(() => undefined);
  const all = allThere(shown.people, tool);
  // A row stays where it was when its person becomes another: whoever pressed it goes on there.
  const order = useRef<string[]>([]);
  for (const { id } of all) if (!order.current.includes(id)) order.current.push(id);
  const theirs = order.current.flatMap((id) => all.find((one) => one.id === id) ?? []);
  const isAny = theirs.length > 0;
  useEffect(() => {
    const place = isAny && location.hash.startsWith("#there-") ? document.getElementById(location.hash.slice(1)) : null;
    place?.scrollIntoView({ block: "center" });
    (place?.querySelector("button") ?? place)?.focus({ preventScroll: true });
  }, [isAny]);
  // Whoever may not change it any more is asked nothing of it, and goes on at the row where the focus was: its button has gone.
  const at = useRef<string>(undefined);
  const could = useRef(canChange);
  useEffect(() => {
    if (!canChange && asks) return setAsks(undefined);
    if (could.current && !canChange && document.activeElement === document.body && at.current) document.getElementById(placeOfThere(at.current))?.focus({ preventScroll: true });
    could.current = canChange;
  }, [canChange, asks]);
  if (!isAny) return null;
  const team = peopleOf(shown).filter(({ key }) => !shown.people.some(({ id, not_here }) => id === key && not_here));
  // Also of somebody who is in the team no more.
  const nameOf = (id: PersonId) => called(shown, shown.people.find((one) => one.id === id)?.name) ?? "somebody";
  const change = (of: OneThere, to: PersonId) => {
    setDone(undefined);
    setSaid((was) => ({ ...was, [of.id]: to }));
    void run(async () => {
      try {
        await ask("who-is", { team_ref, ...(tool === "jira" && { tool }), member: of.id, person_id: to }, AbortSignal.timeout(LOADS));
        setDone(`${of.who} ${t.at} ${to === NOBODY ? "is not in the team" : `is ${to === shown.you ? "you" : nameOf(to)}`} now.`);
      } finally {
        // The board's own people say it from here on, or that nothing was changed.
        setSaid(({ [of.id]: _, ...others }) => others);
      }
    });
  };
  return (
    <Its name="Who is who">
      <ul className="who-is-who">
        {theirs.map((one) => {
          const { id, name, also, who, person } = one;
          const is = said[id] ?? (person.not_here ? NOBODY : person.id);
          const words = is === NOBODY ? <span className="quiet">not in the team</span> : <span className="cut">is {is === shown.you ? "you" : nameOf(is)}</span>;
          return (
            <li key={id} id={placeOfThere(id)} tabIndex={-1} onFocus={() => (at.current = id)}>
              <Face name={name} id={person.id} />
              <span className="who-there">{name}{also && <span className="quiet">, {also}</span>}{has[id] && <HasWork of={has[id]} />}</span>
              {!canChange ? <span className="cut">{words}</span> : (
                <Choose name={`Who ${who} is`} is={words}>
                  {(at, close) => (
                    <Pick
                      label={`Who ${who} is`} hint="Find somebody…" at={at} close={close} chosen={is}
                      options={[
                        { key: NOBODY, name: "Not in the team" },
                        ...team,
                      ]}
                      pick={(to) => to !== is && !isSent && setAsks({ of: one, to })}
                    />
                  )}
                </Choose>
              )}
            </li>
          );
        })}
      </ul>
      {failed ? <p role="alert">{failed}</p> : <p role="status" className="small">{done}</p>}
      {isYours && theirs.some(({ person }) => person.not_here) && <p className="quiet small"><Invites>On the page People</Invites> you invite whoever is not in the team.</p>}
      {asks && <Sure {...asks} tool={tool} t={t} nameOf={nameOf} close={() => setAsks(undefined)} yes={() => (setAsks(undefined), change(asks.of, asks.to))} />}
    </Its>
  );
}

/** Asks before anything changes, with what it changes. Whoever was nobody of the team is one with the other for good, as on the page People. */
function Sure({ of: { id, who: name, person }, to, tool, t, nameOf, close, yes }: { tool: "trello" | "jira"; t: Tells; of: OneThere; to: PersonId; nameOf: (id: PersonId) => string; close: () => void; yes: () => void }) {
  const { store: { team_ref } } = useTeam();
  const shown = useShown();
  const [goes, setGoes] = useState<number>();
  const [failed, setFailed] = useState<string>();
  // Somebody who is two people there is not one with the other: only the one of them goes.
  const joins = !!person.not_here && person.elsewhere?.length === 1;
  useEffect(() => {
    if (joins) return;
    const over = new AbortController();
    ask("who-is", { team_ref, ...(tool === "jira" && { tool }), member: id }, AbortSignal.any([over.signal, AbortSignal.timeout(LOADS)])).then(
      (answer) => "goes" in answer && setGoes(answer.goes),
      (error: unknown) => over.signal.aborted || setFailed(sentence(error)),
    );
    return () => over.abort();
  }, [team_ref, tool, id, joins]);
  const isYou = to === shown.you;
  const then = to === NOBODY ? undefined : nameOf(to);
  const label = joins ? `Is ${name} the same person as ${then}?` : `Change who ${name} ${t.at} is?`;
  const isReady = joins || goes !== undefined;
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      {joins ? <p>Everything {name} did and is assigned to goes to {isYou ? "you" : then}. This cannot be undone.</p>
        : failed ? <p role="alert">{failed}</p>
        : <p aria-live="polite">{goes === undefined ? "Counting the work items…" : goesSaid(goes, name, nameOf(person.id), then, person.id === shown.you, isYou, t)}</p>}
      <div className="acts">
        <button type="button" autoFocus onClick={close}>No</button>
        <button type="button" className="first" aria-disabled={!isReady} onClick={() => isReady && yes()}>{joins ? "Yes, one person" : then === undefined ? "Yes, not in the team" : `Yes, it is ${isYou ? "me" : then}`}</button>
      </div>
    </Dialog>
  );
}
