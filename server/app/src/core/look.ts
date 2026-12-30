// How the work of another tool would look here, in trial (work item 758): the words about what does not come or not whole, about who is who,
// and where a list goes. The page is `src/page/look.tsx`. What the server says is a reason and a number; the sentence is made here.

import type { BoardAnswer, Item, LeftThere, List, ListThere, LookAnswer, LookAnswers, PersonThere } from "../shapes.ts";
import { listed } from "./project.ts";
import type { Shown } from "./store.ts";
import { columns, type Column } from "./view.ts";

type Beside = LookAnswer["beside"];
/** What is said of one thing: what it is, and after it what becomes of it. */
export interface Said {
  what: string;
  then: string;
}

export const count = (n: number): string => n.toLocaleString("en-US");
/** "One password", "3 passwords". */
const many = (n: number, one: string, more = `${one}s`): string => (n === 1 ? `One ${one}` : `${count(n)} ${more}`);
/** Up to three by name, and how many others. */
const some = (names: readonly string[], others: string): string =>
  names.length <= 3 ? listed(names) : `${names.slice(0, 2).join(", ")} and ${count(names.length - 2)} other ${others}`;
const quoted = (name = ""): string => `“${name}”`;

/** What a tool's work looks like on the board, as far as the board's own code needs it to draw it. */
export function shownOf(board: BoardAnswer): Shown {
  return { ...board, byId: new Map(board.items.map((item): [string, Item] => [item.id, item])), pages: new Map(), sayings: [], unsent: 0 };
}

/** The lists that something there goes to, each with what comes. One of the team's own that nothing goes to is not among them. */
export function arriving(shown: Shown, { lists }: Beside): Column[] {
  const to = new Set(lists.map(({ to }) => to));
  return columns(shown, { hidden: true }).filter(({ list }) => to.has(list.key));
}

/** The words for each reason, where some of it was left: `all` is what the server said of that one reason, in its order. */
const WORDS: Record<LeftThere["why"], (all: LeftThere[], sum: number, tool: string) => Said | undefined> = {
  closed_board: (all, _, tool) => ({ what: `${some(all.map(({ board }) => board), "boards")} ${all.length === 1 ? "is" : "are"} closed on ${tool}.`, then: all.length === 1 ? "It does not come." : "They do not come." }),
  other_workspace: (all) => ({ what: `${some(all.map(({ board }) => board), "boards")} ${all.length === 1 ? "is" : "are"} in another workspace.`, then: all.length === 1 ? "It does not come." : "They do not come." }),
  too_many_cards: (all) => ({ what: `${some(all.map(({ board }) => board), "boards")} ${all.length === 1 ? "has" : "have"} more cards than there is room for here.`, then: all.length === 1 ? "It does not come." : "They do not come." }),
  // These two have a part of their own.
  empty_lists: () => undefined,
  joined_lists: () => undefined,
  cut_list: (all) => ({ what: `${many(all.length, "list")} ${all.length === 1 ? "has" : "have"} another name here.`, then: `${all.length === 1 ? "It is" : "They are"} ${some(all.map(({ name }) => quoted(name)), "lists")}.` }),
  too_many_people: (_, sum) => ({ what: `${many(sum, "person", "people")} on no card.`, then: "They do not come along, because there is no room for so many here." }),
  long_title: (all) => {
    const longest = all.toSorted((a, b) => b.count - a.count)[0]!;
    return all.length === 1
      ? { what: "One long title.", then: `Card ${longest.card} has one of ${count(longest.count)} characters. It is cut here, and stands whole under the text.` }
      : { what: `${count(all.length)} long titles.`, then: `The longest is that of card ${longest.card}, with ${count(longest.count)} characters. They are cut here, and stand whole under the text.` };
  },
  password: (all, sum) => {
    const [first] = all;
    if (all.length === 1) {
      return sum === 1
        ? { what: "One password.", then: `${quoted(first!.title)} has one in its text. The card comes, and the password does not.` }
        : { what: `${count(sum)} passwords.`, then: `${quoted(first!.title)} has them in its text. The card comes, and the passwords do not.` };
    }
    return { what: `${count(sum)} passwords.`, then: `${some(all.map(({ title }) => quoted(title)), "cards")} have them in their text. The cards come, and the passwords do not.` };
  },
  long_text: (all, _, tool) => ({ what: `${many(all.length, "long text")}.`, then: `${some(all.map(({ card }) => `Card ${card}`), "cards")} ${all.length === 1 ? "has" : "have"} more in ${all.length === 1 ? "its" : "their"} text than there is room for here. The rest stays on ${tool}.` }),
  long_ticks: (all, _, tool) => ({ what: `${many(all.length, "long checklist")}.`, then: `${some(all.map(({ card }) => `Card ${card}`), "cards")} ${all.length === 1 ? "has" : "have"} more to tick than there is room for here. The rest stays on ${tool}.` }),
  too_many_labels: (all, sum, tool) => ({ what: `${many(sum, "label")} too many.`, then: `${some(all.map(({ card }) => `Card ${card}`), "cards")} ${all.length === 1 ? "has" : "have"} more than a work item can. ${sum === 1 ? "It stays" : "They stay"} on ${tool}.` }),
  changed_label: (all) => ({ what: `${many(all.length, "label")} ${all.length === 1 ? "has" : "have"} another name here.`, then: `${all.length === 1 ? "It is" : "They are"} ${some(all.map(({ name }) => quoted(name)), "labels")}.` }),
  files: (_, __, tool) => ({ what: "Files", then: `stay on ${tool}. A card that has some says so, with a link.` }),
  due_dates: () => ({ what: "Due dates", then: "become a line under the text." }),
  strangers: (all, sum, tool) => {
    const names = [...new Set(all.map(({ name }) => name!))];
    return names.length === 1
      ? { what: `${many(sum, "comment")} by ${names[0]},`, then: `who is not on the ${tool} board. ${sum === 1 ? "It stays" : "They stay"} on ${tool}.` }
      : { what: `${count(sum)} comments by ${some(names, "people")},`, then: `who are not on the ${tool} board. They stay on ${tool}.` };
  },
  old_comments: (all, sum, tool) => ({ what: `${many(sum, "old comment")}.`, then: `${some(all.map(({ card }) => `Card ${card}`), "cards")} ${all.length === 1 ? "has" : "have"} very many. The newest come, and the others stay on ${tool}.` }),
  missing_comments: (all, sum, tool) => ({ what: `${many(sum, "comment")} that ${tool} counts and does not give.`, then: `${sum === 1 ? "It is" : "They are"} on ${some(all.map(({ card }) => `card ${card}`), "cards")}.` }),
  own_comments: (_, sum, tool) => ({ what: `${many(sum, "comment")} that Brigade wrote there.`, then: `${sum === 1 ? "It stays" : "They stay"} on ${tool}.` }),
  archived_cards: (_, sum, tool) => ({ what: `${many(sum, "archived card")}.`, then: `${sum === 1 ? "It stays" : "They stay"} on ${tool}, and you can bring ${sum === 1 ? "it" : "them"} later.` }),
  lines: (_, sum, tool) => ({ what: `${many(sum, "line")} between cards.`, then: `${sum === 1 ? "It is" : "They are"} no work, and ${sum === 1 ? "stays" : "stay"} on ${tool}.` }),
  mirrors: (_, sum, tool) => ({ what: `${many(sum, "mirror")} of a card on another board.`, then: `${sum === 1 ? "It stays" : "They stay"} on ${tool}.` }),
  links: (_, sum, tool) => ({ what: `${many(sum, "card that is only a link", "cards that are only a link")}.`, then: `${sum === 1 ? "It stays" : "They stay"} on ${tool}.` }),
  templates: (_, sum, tool) => ({ what: `${many(sum, "template")} for new cards.`, then: `${sum === 1 ? "It stays" : "They stay"} on ${tool}.` }),
};
const ORDER = Object.keys(WORDS) as LeftThere["why"][];

/** Everything that does not come, or not whole. */
export function differences({ tool, boards, left }: Beside): Said[] {
  const said = ORDER.flatMap((why) => {
    const all = left.filter((one) => one.why === why);
    return all.length === 0 ? [] : (WORDS[why](all, all.reduce((sum, { count }) => sum + count, 0), tool) ?? []);
  });
  const uses = [...new Set(boards.flatMap(({ comes, uses }) => (comes ? (uses ?? []) : [])))];
  if (uses.length > 0) said.push({ what: "With no place here:", then: `${listed(uses)}. They stay on ${tool}.` });
  return said;
}

/** What is said of lists that hold nothing or are one here. None when each of them has its own. */
export function listsOf({ lists, left }: Beside, most: number): { title: string; isOver: boolean; said: Said[]; isJoined: boolean } | undefined {
  const empty = left.flatMap(({ why, of }) => (why === "empty_lists" ? (of ?? []) : []));
  const joined = left.filter(({ why }) => why === "joined_lists");
  if (empty.length === 0 && joined.length === 0) return undefined;
  const here = new Set(lists.flatMap(({ to }) => to ?? [])).size;
  return {
    title: `${lists.length} lists there, ${here} here`,
    isOver: lists.length > most,
    said: [
      ...(empty.length > 0 ? [{ what: many(empty.length, "empty list"), then: empty.length === 1 ? "does not come." : "do not come." }] : []),
      ...joined.map(({ of = [], name }) => ({ what: listed(of), then: `become one list, ${name}.` })),
    ],
    isJoined: joined.length > 0,
  };
}

/** Whether where the lists go is worth a word: something goes to a list that the team has, or somebody chose. */
export const isMatched = ({ lists }: Beside, { lists: chosen = {} }: LookAnswers): boolean => lists.some((list) => (list.to !== undefined && !list.new) || chosen[list.id] !== undefined);

/** A list here that one there can go to, and how that is said to the server. */
export interface Goal {
  list: List;
  goes: { to: string } | { with: string };
}
/**
 * Where one list can go: to one of the team's, or with another one that comes. What `to` means for the server is a list that the board
 * has now, so one that is made for a list there is named by that one.
 */
export function goals(board: BoardAnswer, { lists }: Beside, of: ListThere, { lists: chosen = {} }: LookAnswers): Goal[] {
  return board.lists.flatMap((list): Goal[] => {
    const made = lists.filter((one) => one.new && one.to === list.key);
    if (made.length === 0) return list.hidden ? [] : [{ list, goes: { to: list.key } }];
    const other = made.find(({ id }) => id !== of.id && (typeof chosen[id] !== "object" || !("with" in chosen[id])));
    return other ? [{ list, goes: { with: other.id } }] : [];
  });
}
/** Whether a list there has one here that nothing else goes to. */
export const isAlone = ({ lists }: Beside, of: ListThere): boolean => !!of.new && lists.every(({ id, to }) => id === of.id || to !== of.to);

/** The names that people are called by in a sentence: the first of each, and the whole of two that would be alike. */
function names(people: readonly PersonThere[], all: readonly PersonThere[]): string[] {
  const first = ({ name }: PersonThere) => name.split(/\s/)[0]!;
  return people.map((one) => (all.some((other) => other.id !== one.id && first(other) === first(one)) ? one.name : first(one)));
}

/** What is said of whom the server took for somebody of the team by their name, and of those who are nobody of it. `isYours`: whoever looks owns the team. */
export function whoIsWho({ people }: Beside, you: string, isYours: boolean): { same?: string; others?: string } {
  const same = people.filter(({ guessed, person_id }) => guessed && person_id !== you);
  const others = people.filter(({ here }) => !here);
  const until = isYours ? "until you invite them" : "until they are invited";
  const one = same.length === 1;
  return {
    ...(same.length > 0 && {
      same: `${same.length > 3 ? `${count(same.length)} people` : listed(names(same, people))} ${one ? "has" : "have"} the same name${one ? "" : "s"} here and there. Change it if it is somebody else.`,
    }),
    ...(others.length > 0 && {
      others: others.length === 1 ? `${names(others, people)[0]} comes along as a person of the board. They cannot open it ${until}.`
        : `${others.length > 3 ? `${count(others.length)} people` : listed(names(others, people))} come along as people of the board. They cannot open it ${until}.`,
    }),
  };
}

/** The hue of a colour's name as Trello has them, with and without its "_dark" and "_light". One that is no colour here is grey. */
const HUES: Record<string, number> = { green: 150, lime: 125, yellow: 95, orange: 60, red: 25, pink: 350, purple: 300, blue: 255, sky: 220 };
export const hueOf = (colour: string): number | undefined => HUES[colour.split("_")[0]!];
