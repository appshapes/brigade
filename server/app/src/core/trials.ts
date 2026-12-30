// The features in trial (work item 751): what is on for whoever looks, by team. It comes with `me`, before a team's page is drawn, so nothing of them
// appears or goes after that. One that is off is in no answer. A switch says what the app shows, and protects nothing.

import type { MeAnswer, TrialName, Trials, TrialsAnswer } from "../shapes.ts";

/** Where the owner's switches are on the page People: the end of its address. */
export const IN_TRIAL = "in-trial";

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

/** What the owner, who is `you`, was told of the switches: what is on for them is so in this page at once. */
export function heardTrials(team_ref: string, { trials }: TrialsAnswer, you: string | undefined): void {
  const on = Object.fromEntries(trials.flatMap(({ name, is, people = [] }) => (is === "everybody" || (you !== undefined && people.includes(you)) ? [[name, is]] : []))) as Trials;
  const was = its.get(team_ref) ?? {};
  if (trials.every(({ name }) => was[name] === on[name])) return;
  moves++;
  its.set(team_ref, on);
  tells();
}
