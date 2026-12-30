// A made-up board of another tool as it would look here: the server's own answers of `examples/look.json`, for the team that asks. What
// somebody says of it is followed as far as the page shows it; where the lists go by themselves is the server's to say.

import { readFile } from "node:fs/promises";
import { join } from "node:path";
import type { LookAnswer, LookAnswers } from "../src/shapes.ts";
import type { Board } from "./board.ts";

/** Which of the examples: an empty team's, that of a team with work, and a public board with thirty lists. */
export type LookName = "empty" | "work" | "public";
const AT: Record<LookName, number> = { empty: 0, work: 1, public: 3 };
const examples = JSON.parse(await readFile(join(import.meta.dirname, "../examples/look.json"), "utf8")) as { answers: { result: LookAnswer } }[];

export function lookOf(name: LookName, of: Board, you: string, app: string, version: string, answers: LookAnswers = {}): LookAnswer {
  // Kim, Dana and Sam of the example are whoever looks and the two of those names in this team.
  const named = (name: string) => of.people.find((one) => one.name.toLowerCase().startsWith(name))?.id;
  const theirs = { "00000000000000c1": you, "00000000000000c3": named("dana"), "00000000000000c5": named("sam") };
  const written = Object.entries(theirs).reduce((all, [id, is]) => (is ? all.replaceAll(id, is) : all), JSON.stringify(examples[AT[name]]!.answers.result));
  const look = JSON.parse(written) as LookAnswer;
  const { board, beside } = look;
  Object.assign(board, { team_ref: of.ref, team_name: of.name, you, app, version });
  board.people = board.people.map((one) => of.people.find(({ id }) => id === one.id) ?? one);

  for (const person of beside.people) {
    // The server takes for one who has the same name in both places, and nobody else.
    if (person.guessed && !of.people.some(({ id, name }) => id === person.person_id && name === person.name)) delete person.guessed;
    const is = answers.people?.[person.id];
    if (is === undefined) continue;
    const was = person.person_id;
    person.person_id = is || `c0me${person.id.slice(-12)}`;
    person.here = is !== "";
    delete person.guessed;
    const { name } = of.people.find(({ id }) => id === is) ?? person;
    if (!is) board.people.push({ id: person.person_id, name });
    for (const item of board.items) if (item.assignee_id === was) Object.assign(item, { assignee_id: person.person_id, assignee: name });
  }
  const cardsOf = new Map<string, string[]>();
  for (const { id, to, cards } of beside.lists) {
    // The cards of the example stand list by list, and no two of its lists go to one but the three that are over.
    if (to) cardsOf.set(id, board.items.filter(({ list }) => list === to).slice(0, cards).map(({ id }) => id));
  }
  for (const list of beside.lists) {
    const goes = answers.lists?.[list.id];
    // As the server has it: a list that the team has a list of the same name for gets none of its own.
    if (goes === undefined || (goes === "new" && list.named)) continue;
    const key = goes === "new" ? list.id : "to" in goes ? goes.to : beside.lists.find(({ id }) => id === goes.with)?.to;
    if (!key) continue;
    if (goes === "new") board.lists.push({ key, name: list.name });
    Object.assign(list, { to: key });
    delete list.by;
    if (goes !== "new" && "to" in goes) delete list.new;
    else list.new = true;
    for (const item of board.items) if (cardsOf.get(list.id)?.includes(item.id)) item.list = key;
  }
  return look;
}
