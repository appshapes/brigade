// What the team's owner is asked, and how many there are of it.

import { useEffect, useState } from "react";
import { ask } from "../core/ask.ts";
import { useShown, useTeam } from "./team.tsx";
import { useWhere } from "./ui.tsx";

/** How many questions wait for this person: none for anybody but the owner. */
export function useAsks(): number {
  const { me } = useTeam();
  const { people } = useShown();
  const { team, page } = useWhere();
  const [asks, setAsks] = useState(0);
  const own = me.teams.find(({ team_ref }) => team_ref === team)?.owner ?? false;
  const there = page === "people";
  useEffect(() => {
    if (!own || there) return;
    let left = false;
    const look = () => {
      if (document.visibilityState !== "visible") return;
      ask("people", { team_ref: team }).then(
        ({ waiting = [], move_done }) => left || setAsks(waiting.length + (move_done === false ? 1 : 0)),
        // The page of the people says what is wrong, when there is something.
        () => undefined,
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
  }, [own, team, there, people]);
  return own ? asks : 0;
}

export const asked = (asks: number): string =>
  `${asks === 1 ? "One question about who is who waits" : `${asks} questions about who is who wait`} for you, the team's owner.`;
