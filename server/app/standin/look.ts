// A made-up board of another tool as it would look here: the server's own answers of `examples/look.json`, for the team that asks. What
// somebody says of it is followed as far as the page shows it; where the lists go by themselves is the server's to say.

import { readFile } from "node:fs/promises";
import { join } from "node:path";
import type { Item, LookAnswer, LookAnswers, Person } from "../src/shapes.ts";
import type { Board, Whole } from "./board.ts";

/** What a team follows: a board of Trello or a space of Jira. */
export interface Followed {
  id: string;
  name: string;
  tool: "trello" | "jira";
}

/** Which of the examples: an empty team's, that of a team with work, a public board with thirty lists, and two spaces of Jira. */
export type LookName = "empty" | "work" | "public" | SpaceName;
/** A space whose versions come as releases, and one whose epics do. */
export type SpaceName = "versions" | "epics";
const AT: Record<LookName, number> = { empty: 0, work: 1, public: 3, versions: 7, epics: 8 };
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

  if (beside.hangs?.files && answers.files === false) beside.hangs.files.comes = false;
  const known = board.items.filter(({ id }) => of.held.has(id)).length;
  for (const one of beside.boards) if (one.comes) one.known = known;

  for (const person of beside.people) {
    // The server takes for one who has the same name in both places, and nobody else.
    if (person.guessed && !of.people.some(({ id, name }) => id === person.person_id && name === person.name)) delete person.guessed;
    const is = answers.people?.[person.id];
    if (is === undefined) continue;
    const was = person.person_id;
    person.person_id = is || `c0me${person.id.slice(-12)}`;
    person.here = is !== "";
    const came = of.people.find((one) => one.not_here && one.elsewhere?.some(({ id }) => id === person.id));
    if (is && came) person.joins = came.name;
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

/** Who comes with a board: those who are here say who they are there too, and the others are people of the board and not in the team. */
export const peopleOf = ({ beside }: LookAnswer): Person[] =>
  beside.people.map(({ id, name, shown, username, person_id, here }) => ({ id: person_id, elsewhere: [{ tool: beside.there ? "jira" : "trello", id, name: username, shown }], ...(!here && { name, not_here: true as const }) }) as Person);

/** A work item of the example as the board has it once it came. Its comments are old, and no news to anybody. */
export function wholeOf({ comments, commented: _, old_comments: __, as_it_came: ______, given: ___, notes: ____, answered_by: _____, files: _______, ...item }: Item, { id: board_id, name, tool }: Pick<Followed, "id" | "name" | "tool">, people: LookAnswer["beside"]["people"]): Whole {
  const by = tool === "jira" ? "Mira Lund, on Jira" : "Mira Lund, on Trello";
  const one = people.find(({ username }) => username === "Jira 1");
  const theirs = { tool, old: true as const, ...(one && { by: one.id }) };
  return {
    ...item, created_by: by, created_theirs: theirs,
    elsewhere: { tool, id: item.id, number: item.number, board_id, board: name, stands: "open", link: tool === "jira" ? "https://strait-ferries.example/browse/FERRY-41" : "https://trello.com/c/MadeUp" },
    comments: Array.from({ length: comments }, (_, nth) => ({ at: item.created_at!, by, text: `The comment number ${nth + 1}.`, theirs: { ...theirs, id: `${item.id} ${nth}` } })),
    history: [{ at: item.created_at!, by, what: "created", theirs }],
  };
}
