// The features in trial (work item 751): what is on for whoever looks, by team. It comes with `me`, before a team's page is drawn, so nothing of them
// appears or goes after that. One that is off is in no answer. A switch says what the app shows, and protects nothing.

import type { MeAnswer, TrialAsk, TrialName, Trials, TrialsAnswer } from "../shapes.ts";
import { ask } from "./ask.ts";

const its = new Map<string, Trials>();
const listeners = new Set<() => void>();
const tells = (): void => {
  for (const listener of listeners) listener();
};
/** How often one was set here: an answer that was asked for before that says what was so before. */
let moves = 0;
export const trialMoves = (): number => moves;

export const onTrials = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

/** Whether a feature is on for whoever looks: for everybody in the team, or for some of whom they are one. */
export const trialOf = (team_ref: string, name: TrialName): Trials[TrialName] => its.get(team_ref)?.[name];

/** Takes from an answer what is on in each team. */
export function readTrials(teams: Pick<MeAnswer["teams"][number], "team_ref" | "trials">[]): void {
  its.clear();
  for (const { team_ref, trials } of teams) if (trials) its.set(team_ref, trials);
  tells();
}

/** The server refused what is of a feature: it was turned off for whoever looks since `me` was asked. */
export function trialEnded(team_ref: string, name: TrialName): void {
  const { [name]: was, ...others } = its.get(team_ref) ?? {};
  if (!was) return;
  moves++;
  its.set(team_ref, others);
  tells();
}

/** The owner, who is `you`, turns one on or off: what is on for them is so in this page at once. */
export async function setTrial(asks: TrialAsk, you: string | undefined): Promise<TrialsAnswer> {
  const answer = await ask("trial", asks);
  moves++;
  const on = answer.trials.flatMap(({ name, is, people = [] }) => (is === "everybody" || (you !== undefined && people.includes(you)) ? [[name, is]] : []));
  its.set(asks.team_ref, Object.fromEntries(on) as Trials);
  tells();
  return answer;
}
