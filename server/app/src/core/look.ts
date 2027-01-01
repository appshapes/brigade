// How the work of another tool would look here, in trial (work item 758): the words about what does not come or not whole, about who is who,
// and where a list goes. The page is `src/page/look.tsx`. What the server says is a reason and a number; the sentence is made here.

import type { BoardAnswer, BoardFollowed, BoardThere, Item, LeftThere, List, ListThere, LookAnswer, LookAnswers, PersonThere, UnreadThere } from "../shapes.ts";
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
export const many = (n: number, one: string, more = `${one}s`): string => (n === 1 ? `One ${one}` : `${count(n)} ${more}`);
/** Up to three by name, and how many others. */
const some = (names: readonly string[], others: string): string =>
  names.length <= 3 ? listed(names) : `${names.slice(0, 2).join(", ")} and ${count(names.length - 2)} other ${others}`;
export const quoted = (name = ""): string => `“${name}”`;

/** What a tool's work looks like on the board, as far as the board's own code needs it to draw it. */
export function shownOf(board: BoardAnswer): Shown {
  return { ...board, byId: new Map(board.items.map((item): [string, Item] => [item.id, item])), pages: new Map(), sayings: [], unsent: 0 };
}

/** The lists that something there goes to, each with what comes. One of the team's own that nothing goes to is not among them. */
export function arriving(shown: Shown, { lists }: Beside): Column[] {
  const to = new Set(lists.map(({ to }) => to));
  return columns(shown, { hidden: true }).filter(({ list }) => to.has(list.key));
}

/** How a tool is spoken of: what its work is called there, and how one of it is named, at the beginning of a sentence too. */
export interface Tells {
  tool: string;
  at: string;
  /** What is followed there, in a sentence that says "that one": "on that board". */
  board: string;
  that: string;
  card: string;
  /** One whose work had ended there before it came. */
  old: string;
  nth(number: number): string;
  first(number: number): string;
}
/** `key`: that of one of them, where they have one. */
function tells(tool: string, key = ""): Tells {
  const named = (number: number) => `${key.replace(/\d+$/, "")}${number}`;
  return tool === "Jira"
    ? { tool, at: "in Jira", board: "space", that: "in that space", card: "work item", old: "finished work item", nth: named, first: named }
    : { tool, at: `on ${tool}`, board: "board", that: "on that board", card: "card", old: "archived card", nth: (number) => `card ${number}`, first: (number) => `Card ${number}` };
}
export const TRELLO = tells("Trello");
/** How the tool of a board is spoken of that is followed. */
export const tellsOf = ({ tool, space }: { tool?: string | undefined; space?: BoardFollowed["space"] }): Tells => (tool === "jira" ? tells("Jira", space?.key) : TRELLO);

/** What one of them is called there: by its key, because a copy that is tied keeps another number here. In a sentence, and at its beginning. */
const nth = ({ card, key }: LeftThere, t: Tells): string => key || t.nth(card!);
const first = ({ card, key }: LeftThere, t: Tells): string => key || t.first(card!);

/** The words for each reason, where some of it was left: `all` is what the server said of that one reason, in its order. */
const WORDS: Record<LeftThere["why"], (all: LeftThere[], sum: number, t: Tells) => Said | undefined> = {
  closed_board: (all, _, t) => ({ what: `${some(all.map(({ board }) => board), "boards")} ${all.length === 1 ? "is" : "are"} closed ${t.at}.`, then: all.length === 1 ? "It does not come." : "They do not come." }),
  other_workspace: (all) => ({ what: `${some(all.map(({ board }) => board), "boards")} ${all.length === 1 ? "is" : "are"} in another workspace.`, then: all.length === 1 ? "It does not come." : "They do not come." }),
  too_many_cards: (all, _, t) => ({ what: `${some(all.map(({ board }) => board), "boards")} ${all.length === 1 ? "has" : "have"} more ${t.card}s than there is room for here.`, then: all.length === 1 ? "It does not come." : "They do not come." }),
  // These two have a part of their own.
  empty_lists: () => undefined,
  joined_lists: () => undefined,
  cut_list: (all) => ({ what: `${many(all.length, "list")} ${all.length === 1 ? "has" : "have"} another name here.`, then: `${all.length === 1 ? "It is" : "They are"} ${some(all.map(({ name }) => quoted(name)), "lists")}.` }),
  our_lists: (all, sum, t) => ({
    what: `${many(sum, "list")} with a name from Brigade.`,
    then: `${some(all.flatMap(({ of = [] }) => of.map(quoted)), "lists")} ${sum === 1 ? "only shows whose the board is. It stays" : "only show whose the board is. They stay"} ${t.at}, and can be archived there.`,
  }),
  too_many_people: (_, sum) => ({ what: `${many(sum, "person", "people")} ${sum === 1 ? "does" : "do"} not come along.`, then: "There is no room for so many here." }),
  unassigned: (all, sum, t) => ({ what: `${many(sum, t.card)} of ${some(all.map(({ name }) => name!), "people")}`, then: `${sum === 1 ? "is" : "are"} nobody’s here, because ${all.length === 1 ? "that person does" : "those people do"} not come along.` }),
  too_many_on_card: (all, sum, t) => ({ what: `${many(sum, "person", "people")} of ${some(all.map((one) => nth(one, t)), `${t.card}s`)}`, then: `${sum === 1 ? "is" : "are"} not named here, because there is no room for so many on one. ${sum === 1 ? "That name stays" : "Those names stay"} ${t.at}.` }),
  unread: (all, _, t) => {
    const [is, them, their] = all.length === 1 ? ["comes", "its number alone", "Its text stays"] : ["come", "their numbers alone", "Their texts stay"];
    return { what: `${many(all.length, t.card)} could not be read.`, then: `${some(all.map((one) => first(one, t)), `${t.card}s`)} ${is} with ${them}. ${their} ${t.at}.` };
  },
  long_title: (all, _, t) => {
    const longest = all.toSorted((a, b) => b.count - a.count)[0]!;
    return all.length === 1
      ? { what: "One long title.", then: `${first(longest, t)} has one of ${count(longest.count)} characters. It is cut here, and stands whole under the text.` }
      : { what: `${count(all.length)} long titles.`, then: `The longest is that of ${nth(longest, t)}, with ${count(longest.count)} characters. They are cut here, and stand whole under the text.` };
  },
  // The server knows on which card, and not how many there are.
  password: (all, _, t) => ({
    what: `${many(all.length, t.card)} with a password.`,
    then: `${some(all.map(({ title }) => quoted(title)), `${t.card}s`)} ${all.length === 1 ? "comes" : "come"}, and what looks like a password in ${all.length === 1 ? "it" : "them"} stays ${t.at}.`,
  }),
  long_text: (all, _, t) => ({ what: `${many(all.length, "long text")}.`, then: `${some(all.map((one) => first(one, t)), `${t.card}s`)} ${all.length === 1 ? "has" : "have"} more in ${all.length === 1 ? "its" : "their"} text than there is room for here. The rest stays ${t.at}.` }),
  long_ticks: (all, _, t) => ({ what: `${many(all.length, "long checklist")}.`, then: `${some(all.map((one) => first(one, t)), `${t.card}s`)} ${all.length === 1 ? "has" : "have"} more to tick than there is room for here. The rest stays ${t.at}.` }),
  too_many_labels: (all, sum, t) => ({ what: `${many(sum, "label")} too many.`, then: `${some(all.map((one) => first(one, t)), `${t.card}s`)} ${all.length === 1 ? "has" : "have"} more than a work item can. ${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }),
  changed_label: (all) => ({ what: `${many(all.length, "label")} ${all.length === 1 ? "has" : "have"} another name here.`, then: `${all.length === 1 ? "It is" : "They are"} ${some(all.map(({ name }) => quoted(name)), "labels")}.` }),
  missing_labels: (all, sum, t) => ({ what: `${many(sum, "label")} did not come.`, then: `${t.tool} did not say what ${sum === 1 ? "it is" : "they are"}. ${sum === 1 ? "It is" : "They are"} on ${some(all.map((one) => nth(one, t)), `${t.card}s`)}.` }),
  files: (_, __, t) => ({ what: "Files", then: `stay ${t.at}. A ${t.card} that has some says so, with a link.` }),
  link_password: (all, sum, t) => ({ what: many(sum, "link"), then: `${onCards(all, sum, t)}${sum === 1 ? "has a password in its" : "have a password in their"} address. ${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }),
  odd_links: (all, sum, t) => ({ what: many(sum, "link"), then: `${onCards(all, sum, t)}${sum === 1 ? "does" : "do"} not lead to a web page. ${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }),
  too_many_links: (_, sum, t) => ({ what: many(sum, "link"), then: `on a ${t.card} that has more than ${LINKS_ON_ONE}. A work item takes up to ${LINKS_ON_ONE}, so ${sum === 1 ? "it stays" : "they stay"} ${t.at}.` }),
  due_dates: () => ({ what: "Due dates", then: "become a line under the text." }),
  checklists: () => ({ what: "Checklists", then: "stand under the text, with what is ticked." }),
  empty_checklists: (_, sum, t) => ({ what: `${many(sum, "checklist")} with nothing in ${sum === 1 ? "it" : "them"}.`, then: `${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }),
  strangers: (all, sum, t) => {
    const names = [...new Set(all.map(({ name }) => name!))];
    return names.length === 1
      ? { what: `${many(sum, "comment")} by ${names[0]},`, then: `who is not on the ${t.tool} board. ${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }
      : { what: `${count(sum)} comments by ${some(names, "people")},`, then: `who are not on the ${t.tool} board. They stay ${t.at}.` };
  },
  old_comments: (all, sum, t) => ({ what: `${many(sum, "old comment")}.`, then: `${some(all.map((one) => first(one, t)), `${t.card}s`)} ${all.length === 1 ? "has" : "have"} very many. The newest come, and the others stay ${t.at}.` }),
  missing_comments: (all, sum, t) => ({ what: `${many(sum, "comment")} did not come.`, then: `${t.tool} counts ${sum === 1 ? "it" : "them"} on ${some(all.map((one) => nth(one, t)), `${t.card}s`)} and does not hand ${sum === 1 ? "it" : "them"} out.` }),
  comments_no_person: (_, sum) => byNobody(sum, 0),
  comments_for_some: (_, sum) => ({ what: `${many(sum, "comment")} that only some may read`, then: `${sum === 1 ? "stays" : "stay"} in Jira.` }),
  own_comments: (_, sum, t) => ({ what: `${many(sum, "comment")} that Brigade wrote there.`, then: `${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }),
  archived_cards: (all, sum, t) => ({ what: `${many(sum, "archived card")}.`, then: `${sum === 1 ? "It stays" : "They stay"} ${t.at}. Once ${new Set(all.map(({ board }) => board)).size === 1 ? "the board is" : "the boards are"} here, you can bring ${sum === 1 ? "it" : "them"} too.` }),
  lines: (_, sum, t) => ({ what: `${many(sum, "separator")} between cards.`, then: `${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }),
  mirrors: (_, sum, t) => ({ what: `${many(sum, "mirror")} of a card on another board.`, then: `${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }),
  links: (_, sum, t) => ({ what: `${many(sum, "card that is only a link", "cards that are only a link")}.`, then: `${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }),
  templates: (_, sum, t) => ({ what: `${many(sum, "template")} for new cards.`, then: `${sum === 1 ? "It stays" : "They stay"} ${t.at}.` }),
};
/** What stays in Jira because no person with an active account wrote or attached it: the comments and the files in one line. */
export function byNobody(notes: number, files: number): Said {
  const all = [[notes, "comment"], [files, "file"]] as const;
  const some = all.filter(([n]) => n > 0);
  const isOne = notes + files === 1;
  const what = some.map(([n, one], nth) => (n === 1 ? `${nth === 0 ? "One" : "one"} ${one}` : `${count(n)} ${one}s`)).join(" and ");
  return { what: `${what} by ${isOne ? "a program or a closed account" : "programs and closed accounts"}`, then: `${isOne ? "stays" : "stay"} in Jira. A ${some.map(([, one]) => one).join(" or a ")} comes here when it is by a person with an active account.` };
}
/** Which card it is, where that is one. */
function onCards(all: readonly LeftThere[], sum: number, t: Tells): string {
  return sum === 1 && all[0]?.card !== undefined ? `on ${nth(all[0], t)} ` : "";
}
/** The most links that a work item has (`MAX_LINKS_ON_CARD` in `brigade-board`). */
export const LINKS_ON_ONE = 50;
const ORDER = Object.keys(WORDS) as LeftThere["why"][];

/** Everything that does not come, or not whole. */
export function differences({ tool, boards, left, key }: Pick<Beside, "tool" | "boards" | "left"> & { key?: string }, links?: Said): Said[] {
  const t = tells(tool, key);
  const of = (why: LeftThere["why"]): Said[] => {
    const all = left.filter((one) => one.why === why);
    const said = all.length === 0 ? undefined : WORDS[why](all, all.reduce((sum, { count }) => sum + count, 0), t);
    return said ? [said].flat() : [];
  };
  // What becomes of the links stands behind the checklists, also where there are none of those.
  const said = ORDER.flatMap((why) => (why === "checklists" && links ? [...of(why), links] : of(why)));
  const uses = [...new Set(boards.flatMap(({ comes, uses }) => (comes ? (uses ?? []) : [])))];
  if (uses.length > 0) said.push({ what: "With no place here:", then: `${listed(uses)}. All of that stays on ${tool}.` });
  return said;
}

/** What is said of the numbers, where a card keeps its own. `items` is what would come. */
export function numbersOf({ tool, boards, numbers_from: from, numbers_anew: isAnew }: Pick<Beside, "tool" | "boards" | "numbers_from" | "numbers_anew">, { items }: Pick<BoardAnswer, "items">): Said[] {
  if (isAnew && boards.filter(({ comes }) => comes).length > 1) return [{ what: "New numbers.", then: `Each board on ${tool} counts its own cards from 1. Here a card gets a number of its own, and searching for the old one finds it too.` }];
  if (isAnew) return [{ what: "Its cards get new numbers,", then: `because another board from ${tool} is here, and no number is given twice. Searching for a card’s number on ${tool} finds it too.` }];
  if (from === undefined) return [];
  const others = items.filter(({ number_there }) => number_there !== undefined).length;
  const what = `New numbers from ${from} on`;
  if (others === 0) return [{ what, then: "for work that is made here. The cards keep theirs, so from then on no number is given twice." }];
  const why = others === 1 ? "1 card gets another number, because work here has its number already. Searching for the old one finds it too." : `${count(others)} cards get another number, because work here has theirs already. Searching for the old one finds them too.`;
  return [{ what, then: `for work that is made here, so from then on no number is given twice. ${why}` }];
}

/** What is said of lists that hold nothing or are one here. None when each of them has its own. */
export function listsOf({ lists, left }: Beside, { lists: ours, limits: { lists: most } }: Pick<BoardAnswer, "lists" | "limits">): { title: string; isOver: boolean; said: Said[]; isJoined: boolean } | undefined {
  const empty = left.flatMap(({ why, of }) => (why === "empty_lists" ? (of ?? []) : []));
  const joined = left.filter(({ why }) => why === "joined_lists");
  if (empty.length === 0 && joined.length === 0) return undefined;
  const here = new Set(lists.flatMap(({ to }) => to ?? [])).size;
  return {
    title: `${many(lists.length, "list")} there, ${here} here`,
    // Also where the team's own lists are what leaves no room.
    isOver: ours.length >= most,
    said: [
      ...(empty.length > 0 ? [{ what: many(empty.length, "empty list"), then: empty.length === 1 ? "does not come." : "do not come." }] : []),
      ...joined.map(({ of = [], name }) => ({ what: listed(of), then: of.length === 1 ? `goes to ${name}.` : `become one list, ${name}.` })),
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
    // One that the server put there itself can go elsewhere when there is room again.
    const other = made.find(({ id, by }) => id !== of.id && by === undefined && (typeof chosen[id] !== "object" || !("with" in chosen[id])));
    return other ? [{ list, goes: { with: other.id } }] : [];
  });
}
type Chosen = NonNullable<LookAnswers["lists"]>;
const withOf = (goes: Chosen[string] | undefined): string | undefined => (typeof goes === "object" && "with" in goes ? goes.with : undefined);
/** A name as the server compares it: in small letters, and without signs where it has more than those. */
const plain = (name: string): string => name.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean).join(" ") || name.toLowerCase().trim();
/**
 * What is said of the lists once one is sent somewhere. One press changes one row (work item 770): those that were sent to the list made for
 * this one stay together when it leaves, in that list where another one keeps it there, and else in one of their own.
 */
export function sent({ board, beside: { lists } }: { board: Pick<BoardAnswer, "lists">; beside: Pick<Beside, "lists"> }, chosen: Chosen, id: string, goes: Chosen[string]): Chosen {
  // The one that it is to go with was sent elsewhere itself, and the page does not show it yet. To a list that is gone nothing was sent.
  const other = chosen[withOf(goes) ?? ""];
  if (typeof other === "object" && ("with" in other || board.lists.some(({ key }) => key === other.to))) goes = withOf(other) === id ? "new" : other;
  const after = { ...chosen, [id]: goes };
  const stay = goes === "new" ? [] : lists.filter((one) => one.id !== id && withOf(chosen[one.id]) === id);
  if (stay.length === 0) return after;
  const of = lists.find((one) => one.id === id)!;
  const keeps = lists.find((one) => one.id !== id && one.new && one.to === of.to && typeof chosen[one.id] !== "object");
  // One whose name is taken gets no list of its own, so it makes none for the others either. The name that is free now is that of the one that leaves.
  const first = keeps ?? stay.find(({ name }) => plain(name) === plain(of.name)) ?? stay.find(({ named }) => !named);
  for (const one of stay) after[one.id] = first && one !== first ? { with: first.id } : "new";
  return after;
}
/** Whether a list there has one here that nothing else goes to. */
export const isAlone = ({ lists }: Beside, of: ListThere): boolean => !!of.new && lists.every(({ id, to }) => id === of.id || to !== of.to);
/** Whether a list there has one of its own, or can get it: none here has that name, and the team's own leave room for one. */
export const canBeNew = (board: BoardAnswer, beside: Beside, of: ListThere): boolean =>
  isAlone(beside, of) || (!of.named && board.lists.filter(({ key }) => !beside.lists.some((one) => one.new && one.to === key)).length < board.limits.lists);

/** The names that people are called by in a sentence: the first of each, the whole of two that would be alike, and what they sign in with too where that is alike as well. */
function names(people: readonly PersonThere[], all: readonly PersonThere[]): string[] {
  const first = ({ name }: PersonThere) => name.split(/\s/)[0]!;
  const isAlike = (one: PersonThere, by: (of: PersonThere) => string) => all.some((other) => other.id !== one.id && by(other).toLowerCase() === by(one).toLowerCase());
  return people.map((one) => (isAlike(one, ({ shown }) => shown) && one.username ? `${one.shown} (${one.username})` : isAlike(one, first) ? one.name : first(one)));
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
export function hueOf(colour: string): number | undefined {
  const [name] = colour.split("_");
  return Object.hasOwn(HUES, name!) ? HUES[name!] : undefined;
}

/** A board of a workspace in the list of those that can come. */
export interface Row {
  id: string;
  name: string;
  /** How many of its cards would be new here; none where it was not read. */
  cards?: number;
  /** Whether whoever looks can say of it that it comes: it was read, and is not too large by itself. */
  isFree: boolean;
  isTicked: boolean;
  /** It was not read, and can be when it is looked for again: at once, or when others are taken out. */
  canBeRead?: "now" | "with room";
  /** Why it does not come, where that is so. */
  says?: string;
}
/** What is said of the boards of a workspace, and of the room that there is for their cards. */
export interface Rows {
  title: string;
  /** What is to be done, where not all fit. */
  note?: string;
  rows: Row[];
  /** Whether there is a choice: with room for all of them each comes. */
  isToChoose: boolean;
  sum?: string;
  /** More is ticked than there is room for. */
  isTooMuch: boolean;
  isUnread: boolean;
}
const NOT_READ = { no_room: "Not read, because the others have too many cards already.", too_many: "Not read, because a team can follow no more boards.", unreadable: "It could not be read from Trello." };
const newOf = ({ cards, known = 0 }: BoardThere): number => cards - known;

/**
 * The boards of a workspace, in the order in which they were made, by which they come as long as there is room. `seen` is every board of it that
 * was read since the page was opened, and `unread` are those that were not.
 */
export function rowsOf({ boards, room }: Pick<Beside, "boards" | "room">, seen: readonly BoardThere[], unread: readonly UnreadThere[], { boards: asked }: LookAnswers): Rows {
  const here = new Map(boards.map((board) => [board.id, board]));
  const tooLarge = `More than ${count(room)} cards, so it cannot come.`;
  const rows = seen.map((one): Row => {
    const board = here.get(one.id) ?? one;
    const isLarge = newOf(board) > room;
    const isTicked = !isLarge && here.has(one.id) && (asked?.includes(one.id) ?? board.comes);
    return { id: one.id, name: board.name, cards: newOf(board), isFree: !isLarge, isTicked, ...(isLarge ? { says: tooLarge } : !isTicked && { says: "Does not come" }) };
  });
  rows.sort((a, b) => (a.id < b.id ? -1 : 1));
  for (const { id, name, why } of unread) rows.push({ id, name, isFree: false, isTicked: false, says: why === "too_large" ? tooLarge : NOT_READ[why], ...(why !== "too_large" && { canBeRead: why === "unreadable" ? "now" : "with room" }) });
  const sum = (of: readonly Row[]): number => of.reduce((all, { cards = 0 }) => all + cards, 0);
  const [all, ticked] = [sum(rows), sum(rows.filter(({ isTicked }) => isTicked))];
  const isMore = unread.some(({ why }) => why === "no_room" || why === "too_many");
  const isMany = !unread.some(({ why }) => why === "no_room") && unread.some(({ why }) => why === "too_many");
  // One that is too large by itself leaves no choice: the others come.
  const isToChoose = isMore || sum(rows.filter(({ isFree }) => isFree)) > room;
  const isTooMuch = ticked > room;
  return {
    title: isToChoose && isMany && all <= room ? `${count(rows.length)} boards there, more than a team can follow`
      : isToChoose ? `${isMore || unread.length > 0 ? `More than ${count(Math.max(all, room))}` : count(all)} cards there, ${count(room)} here at most` : rows.length === 1 ? "1 board" : `${count(rows.length)} boards`,
    ...(isToChoose && {
      note: `${isTooMuch ? "Take out boards until it fits." : "Choose which come."} A board comes whole or not at all.`,
      sum: isTooMuch ? `${count(ticked)} cards are ticked, and ${count(room)} can come.` : ticked === 1 ? "One card comes." : `${count(ticked)} cards come.`,
    }),
    rows, isToChoose, isTooMuch, isUnread: isMore,
  };
}

/** Of several boards that come together, the lists to ask about: those whose place here was guessed, and those of which somebody said it. */
export const guessed = ({ lists }: Beside, { lists: chosen = {} }: LookAnswers): ListThere[] =>
  lists.filter(({ id, by, to }) => chosen[id] !== undefined || (to !== undefined && (by === "meaning" || by === "place")));
