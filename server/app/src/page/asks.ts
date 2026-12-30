// What an owner of the team is asked, and how many there are of it.

import { useEffect, useState } from "react";
import { ask, inTurn } from "../core/ask.ts";
import { keepAsks } from "../core/own.ts";
import { useWhose } from "./bar.tsx";
import { heardOwner } from "../core/owners.ts";
import { useOwns } from "./owners.tsx";
import { looksAgain, useShown } from "./team.tsx";
import { useWhere } from "./ui.tsx";

/** How many questions wait for this person: none for anybody but an owner, and `undefined` until that is known. */
export function useAsks(): number | undefined {
  const { people } = useShown();
  const { team, page } = useWhere();
  const [asks, setAsks] = useState<number>();
  const whose = useWhose();
  const own = useOwns();
  const there = page === "people";
  useEffect(() => {
    if (!own || there) return;
    let left = false;
    const next = inTurn();
    let owners: string | undefined;
    const look = () => {
      if (document.visibilityState !== "visible") return;
      const isNews = next();
      ask("people", { team_ref: team }).then(
        ({ waiting = [], move_done, people, owner_waits }) => {
          if (left || !isNews()) return;
          // Somebody became an owner, or is none any more, and what this person is told of it comes with who they are.
          const now = [...people.flatMap(({ owner, person_id }) => (owner ? [person_id] : [])), owner_waits?.principal_ref].join(" ");
          if (move_done === undefined || (owners !== undefined && owners !== now)) looksAgain();
          owners = now;
          // Only an owner is told how the move stands.
          if (move_done === undefined) return heardOwner(team, false);
          const all = waiting.length + (move_done === false ? 1 : 0);
          keepAsks(whose, all > 0);
          setAsks(all);
        },
        // The page of the people says what is wrong, when there is something.
        () => left || setAsks((had) => had ?? 0),
      );
    };
    look();
    // A computer that joins can wait for the owner and change nothing that the board shows.
    const often = setInterval(look, 60_000);
    document.addEventListener("visibilitychange", look);
    return () => {
      left = true;
      clearInterval(often);
      document.removeEventListener("visibilitychange", look);
    };
  }, [own, team, there, people, whose]);
  return own ? asks : 0;
}

/** So many questions, as Home's line has it: the part it stands in says that they wait for the person. */
export const questions = (asks: number): string => `${asks === 1 ? "One question" : `${asks} questions`} about who is who`;
/** The same on every other page, where nothing else says it. */
export const asked = (asks: number): string => `${questions(asks)} ${asks === 1 ? "waits" : "wait"} for you, an owner of the team.`;

/** Does it now, and whenever the page comes back in sight. */
export function inSight(does: () => void): () => void {
  const now = () => document.visibilityState === "visible" && does();
  now();
  document.addEventListener("visibilitychange", now);
  return () => document.removeEventListener("visibilitychange", now);
}
