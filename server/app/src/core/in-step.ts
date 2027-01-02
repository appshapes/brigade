// How a board of another tool stands that is here, in trial (work item 760): in step, behind, paused or cut off, what of it is another here
// than there, and what stayed there. The server says what is so and since when; the sentences are made here.

import type { ApartFrom, BoardFollowed, CameIn, Event, FilesCome, FollowedAnswer, ItemWhole, LeftThere, Person, StaysHere, Theirs } from "../shapes.ts";
import { FOR_A_RELEASE, inTool, isTheTools, ofTheTool, signsInAs, startInTool } from "./elsewhere.ts";
import { filesStay, staying } from "./files-come.ts";
import { ago } from "./from-trello.ts";
import { byNobody, count, differences, quoted, tellsOf, TRELLO, type Tells } from "./look.ts";
import { forSome } from "./differs.ts";
import { dayOf, listed } from "./project.ts";
import { nearDay } from "./sayings.ts";

/** So long after it was in step last a board is behind: one minute that Trello did not answer is no news to anybody. */
export const BEHIND = 3 * 60_000;
/** So long the page says that it was. */
export const TOLD_FOR = 60 * 60_000;

export const timeOf = (at: string): string => new Date(at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
/** When something was, as it ends a sentence: "today, 6:12 PM", "yesterday, 6:12 PM", and the day alone when it was before that. */
export const whenIt = (at: string, now: number): string => (nearDay(at, now) ? `${nearDay(at, now)}, ${timeOf(at)}` : `on ${dayOf(at)}`);
/** Since when something is: today the time alone says it. */
export const sinceIt = (at: string, now: number): string => (nearDay(at, now) === "today" ? timeOf(at) : nearDay(at, now) ? `${nearDay(at, now)}, ${timeOf(at)}` : dayOf(at));

/** Whether a board that is here was not read for some minutes, by the clock of the server that says when it was. */
export const isBehind = (board: BoardFollowed, { now }: Pick<FollowedAnswer, "now">): boolean => {
  const { is, paused, cut } = board;
  const since = readAt(board);
  return is === "here" && !paused && !cut && since !== undefined && Date.parse(now) - Date.parse(since) >= BEHIND;
};
/** Since when it is behind if it is: the last time that it was read or went on after a pause, whichever is later. Of one that could not be read once since it came, when it came. */
export const readAt = ({ read, held, since, went_on: on }: BoardFollowed): string | undefined => {
  const at = read ?? (held === undefined ? undefined : since);
  return at !== undefined && on !== undefined && Date.parse(on) > Date.parse(at) ? on : at;
};

/** Whether nothing more comes of it until somebody did something. A space of Jira is asked for in a pause too, so what is told then is so now. */
export const isCut = (board: BoardFollowed): boolean => board.is === "here" && board.cut !== undefined && (!board.paused || tellsOf(board) !== TRELLO);

/** Why nothing that changes here can go to a board that is read, though it is to go there. */
export const barOf = ({ is, writes, paused, cut }: BoardFollowed): NonNullable<BoardFollowed["writes"]>["bar"] => (is === "here" && !paused && !cut ? writes?.bar : undefined);
/** Who can let Brigade write there again. */
const MAY_LET = {
  key_only_reads: "Whoever runs this server can give it a key that writes.",
  board_only_reads: "An admin of that board on Trello can let Brigade change it.",
};
const MAY_LET_IN_JIRA = {
  key_only_reads: "This server may only read there, and whoever runs it can change that.",
  board_only_reads: "An admin of the space can let Brigade change work items there.",
};

export interface Stands {
  title: string;
  says: string;
  /** What is to be done, by whoever can. `back`: it waits for the owner's press. */
  is: "in step" | "asking" | "behind" | "paused" | "cut" | "barred";
  back?: true;
}

/** Why it is behind, and what comes of it. */
export function whyBehind(held: BoardFollowed["held"], t: Tells): string {
  const { tool, that, board, at } = t;
  const goesOn = "Brigade asks again every minute, and what changed meanwhile comes with the first answer.";
  switch (held) {
    case "gone": return `Brigade cannot open that ${board} ${at} any more. We see only that, and not why.${t === TRELLO ? " What changed meanwhile comes once Brigade can open it again." : ""}`;
    case "refused": return `${tool} does not let Brigade in. Whoever runs this server can see why. What changed meanwhile comes once that is put right.`;
    case "busy": return `${tool} asks Brigade to wait. ${goesOn}`;
    case "late": case "down": return `${tool} does not answer. ${goesOn}`;
    case "too_large": return `There is more ${that} than Brigade can read. What is here stays as it is.`;
    case "no_room": return "There is no room for more on the board here. What is here stays as it is.";
    case "hour": return "A great deal has come in the last hour. The rest comes by itself within the next one.";
    case undefined: return "Brigade is reading it now.";
    default: return "Something went wrong on the server. It is tried again by itself.";
  }
}

const AS_IT_WAS = "Everything is here as it was then, and can be worked on.";
/** What happened to a board that is not read any more, and what can be done about it. Jira does not say why a space cannot be opened. */
function cutSaid(name: string, { is, since }: NonNullable<BoardFollowed["cut"]>, now: number, isYours: boolean, t: Tells): Omit<Stands, "is"> {
  const then = (yours: string): string => (isYours ? yours : "An owner of your team can see to it.");
  if (t !== TRELLO && is === "taken_off")
    return { title: `Brigade cannot open ${name} any more since ${sinceIt(since, now)}`, says: `We see only that, and not why. ${AS_IT_WAS} ${then(`If the ${t.board} is still there, let Brigade into it ${t.at} again and bring it back here. Or let go of it.`)}`, back: true };
  if (t !== TRELLO && is === "added_again")
    return { title: `Brigade can open ${name} again`, says: `For a while it could not. Somebody may have meant that, so nothing more comes before ${isYours ? "you bring it back, with a new code" : "an owner of your team brings it back"}. ${AS_IT_WAS}`, back: true };
  switch (is) {
    case "taken_off": return { title: `Brigade was taken off ${name} ${whenIt(since, now)}`, says: `${AS_IT_WAS} ${then("Add Brigade to the board on Trello again and bring it back, or let go of it here.")}`, back: true };
    case "added_again": return { title: `Brigade was taken off ${name} and added again`, says: `Whoever took it off may have meant it, so nothing more is read before ${isYours ? "you bring" : "an owner of your team brings"} it back. ${AS_IT_WAS}`, back: true };
    case "moved_away": return { title: `${name} was moved to another workspace ${whenIt(since, now)}`, says: `${AS_IT_WAS} ${then("Move the board back on Trello and bring it back here. Or let go of it, and bring it anew from where it is now: its cards are recognised.")}`, back: true };
    case "moved_back": return { title: `${name} is in its workspace again`, says: `It was moved to another one on Trello, and waits to be brought back here${isYours ? "" : " by an owner of your team"}. ${AS_IT_WAS}`, back: true };
    case "closed": return { title: `${name} was closed on Trello ${whenIt(since, now)}`, says: `${AS_IT_WAS} It goes on by itself once somebody opens it there again.` };
    case "way_lost": return { title: `${name} is not read any more`, says: `This server went back to an older version for a while, and lost how to read this space. ${AS_IT_WAS} ${then("Let go of the space, then bring it again from this page. Its work is recognised, and nothing comes twice. In the look you say once more where each list goes, and what is done and what is dropped in Jira.")}` };
    default: return { title: `${name} is not read any more`, says: AS_IT_WAS };
  }
}

/** How a board stands that is here. `at`: the time now, by the server's clock. `who`: who paused it. `isYours`: whoever reads it is an owner of the team. */
export function standsOf(board: BoardFollowed, answer: Pick<FollowedAnswer, "now">, at: number, who?: string, isYours = true): Stands {
  const { name, read, changed, paused, cut, back, went_on } = board;
  const t = tellsOf(board);
  if (paused && !isCut(board)) return { is: "paused", title: `${name} is paused`, says: `${who ?? "Somebody"} paused it ${whenIt(paused.since, at)}. What changes ${t.at} comes here once it goes on.` };
  if (cut) return { is: "cut", ...cutSaid(name, cut, at, isYours, t) };
  if (isBehind(board, answer)) return { is: "behind", title: `${name} has been behind since ${sinceIt(readAt(board)!, at)}`, says: whyBehind(board.held, t) };
  const bar = barOf(board);
  if (bar) return { is: "barred", title: t === TRELLO ? `Brigade may only read ${name} now` : `Brigade may not change ${name} now`, says: `What changes ${t.at} comes here. What is changed here waits. ${(t === TRELLO ? MAY_LET : MAY_LET_IN_JIRA)[bar]}` };
  if (read === undefined) return { is: "asking", title: `${name} is here`, says: `Brigade is asking ${t.tool} what changed since it came.` };
  if (went_on && Date.parse(went_on) > Date.parse(read)) return { is: "asking", title: `${name} goes on`, says: `Brigade is asking ${t.tool} what changed meanwhile.` };
  const last = changed ? ` The last change came ${ago(at - Date.parse(changed))}.` : " Nothing has changed there since it came.";
  const after = back && back.cards > 0 && at - Date.parse(back.at) < TOLD_FOR ? ` It was behind, and what changed on ${back.cards === 1 ? `one ${t.card}` : `${count(back.cards)} ${t.card}s`} came in at ${timeOf(back.at)}.` : "";
  return { is: "in step", title: `${name} is in step`, says: `Read from ${t.tool} ${ago(at - Date.parse(read))}.${after || last}` };
}

/** The one line for an owner of the team over whatever page they are on. Of a board of a workspace nobody knows whether Brigade was taken off it or it was made private. */
export function barSaid(board: BoardFollowed, at: number, isWhole = false): [what: string, then: string] {
  const { name, cut } = board;
  const t = tellsOf(board);
  const orLetGo = `Bring it back, or let go of the ${t.board} here.`;
  if (t !== TRELLO && cut?.is === "taken_off") return [`Brigade cannot open ${name} ${t.at} any more since ${sinceIt(cut.since, at)}.`, orLetGo];
  if (t !== TRELLO && cut?.is === "added_again") return [`Brigade can open ${name} ${t.at} again.`, orLetGo];
  switch (cut?.is) {
    case "taken_off": return [isWhole ? `Brigade cannot see ${name} on Trello any more since ${sinceIt(cut.since, at)}.` : `Brigade was taken off ${name} on Trello ${whenIt(cut.since, at)}.`, orLetGo];
    case "added_again": return [isWhole ? `Brigade can see ${name} on Trello again.` : `Brigade was taken off ${name} on Trello and added again.`, orLetGo];
    case "moved_away": return [`${name} was moved to another workspace on Trello ${whenIt(cut.since, at)}.`, orLetGo];
    case "moved_back": return [`${name} is in its workspace on Trello again.`, orLetGo];
    case "closed": return [`${name} was closed on Trello ${whenIt(cut.since, at)}.`, "Nothing more comes from it until it is opened there again."];
    case "way_lost": return [`${name} is not read from ${t.tool} any more.`, `Let go of the ${t.board} here, and bring it again.`];
    default: return [`${name} is not read from ${t.tool} any more.`, orLetGo];
  }
}

/** Somebody of the other tool, and who they are here. */
export interface OneThere {
  /** Their id there. */
  id: string;
  /** The name they are shown by there, or where nobody has told it yet the one they sign in with. */
  name: string;
  also: string | undefined;
  /** The name that means them alone, in a sentence: of several who are shown by one name there, with what each signs in with. */
  who: string;
  person: Person;
}
/** Everybody of a tool whom the team knows, those of the team first. */
export function allThere(people: readonly Person[], tool: string): OneThere[] {
  const all = people.flatMap((person) => (person.elsewhere ?? []).filter((one) => one.tool === tool).map((one) => {
    const name = one.shown || (person.not_here ? person.name : one.name || person.name);
    return { id: one.id, name, username: one.name, also: alsoThere({ name, elsewhere: [one] }, tool), who: name, person };
  }));
  // Of two of one name each has what they sign in with, also where that says no more than the name. A number of ours is a part of the name.
  for (const one of all.filter(({ name, username }) => username && isShared(name, all))) {
    one.who = `${one.name} (${one.username})`;
    if (signsInAs({ tool, name: one.username! })) one.also = `@${one.username}`;
    else one.name = one.who;
  }
  return all.sort((a, b) => Number(!!a.person.not_here) - Number(!!b.person.not_here) || a.name.localeCompare(b.name));
}

/** Whether several of them have that name. Letter case makes no difference, as in the names of the team's people. */
export const isShared = (name: string, all: readonly { name: string }[]): boolean => all.filter((one) => one.name.toLowerCase() === name.toLowerCase()).length > 1;

/** What a changed match does, as the owner is asked: how many work items go from whom to whom, and that what people gave here stays. `undefined` is nobody of the team, and `there` their name in the other tool. */
export function goesSaid(goes: number, there: string, from: string | undefined, to: string | undefined, isFromYou: boolean, isToYou: boolean, t = TRELLO): string {
  const [was, then] = [isFromYou ? "you" : from ?? "somebody", isToYou ? "you" : to ?? `${there} ${t.at}, who is not in the team`];
  const first = goes === 0 ? "No work item changes now." : `${count(goes)} work ${goes === 1 ? "item goes" : "items go"} from ${was} to ${then}.`;
  const later = to === undefined ? "" : ` What ${t.tool} gives to this person later is ${isToYou ? "yours" : `${to}’s`} too.`;
  return `${first}${later} What somebody here gave to ${was} stays ${isFromYou ? "yours" : `${was}’s`}. You can change this again.`;
}

const lettersOf = (name: string): string => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
/** What somebody goes by there, where that says more than their name here does. A tool can have put a number behind it. */
export const alsoThere = ({ name, elsewhere = [] }: Pick<Person, "name" | "elsewhere">, tool: string): string | undefined => {
  const one = elsewhere.find((one) => one.tool === tool);
  const there = one && signsInAs(one);
  return there && ![lettersOf(there), lettersOf(there).replace(/\d+$/, "")].includes(lettersOf(name)) ? `@${there}` : undefined;
};

/** Those that are another here than there, by what somebody did here. */
export const apartName = (all: readonly ApartFrom[], t = TRELLO): string =>
  `${all.every(({ what }) => what.every((one) => one === "list" || one === "ended")) ? "Moved" : "Changed"} here and not ${t.at}`;

/** How one differs from its card. */
export function apartSaid({ here, there, state, what }: ApartFrom, t = TRELLO): string {
  const on = `${there || "open"} ${t.at}`;
  const said = what.flatMap((one) => {
    switch (one) {
      case "list": return [`${here} here, ${on}`];
      case "ended": return [`${state === "done" ? "Done" : "Ended"} here, ${there ? `still in ${on}` : on}`];
      case "title": return ["another title here"];
      case "text": return ["another description here"];
      case "person": return ["assigned to somebody else here"];
      case "release": return ["in another release here"];
      case "no_release": return ["in no release here"];
      default: return [];
    }
  });
  const all = said.join(", ") || "different here";
  return all.charAt(0).toUpperCase() + all.slice(1);
}

/** What a work item that does not go to its card has here: its board there, its list, and who has it, where that is anybody. */
export interface Has {
  board: string;
  list: string | undefined;
  who: string | undefined;
  isYou: boolean;
  /** Of a space of Jira: within how many hours what was not taken there is tried again. */
  jira?: { again_hours: number };
}
type Stay = Pick<StaysHere, "why" | "field" | "on" | "from" | "to" | "asks" | "kind" | "says">;
/** All the reasons why changes of one work item did not go to its card, each once. */
export const allStays = (all: readonly Stay[], has: Has): string =>
  // Whoever had it can have been taken off here since.
  [...new Set(all.filter(({ why }) => why !== "nobody_there" || has.who !== undefined).map((one) => staysSaid(one, has)))].join(" ");

/** Whether somebody has to say what is to be done: nobody knows if it has a card, or why it has none. */
export const isAsked = ({ why }: Pick<StaysHere, "why">): boolean => why === "unclear" || why === "not_made";

/** The same, and nobody here has said it since. */
export const isUnclear = ({ why, goes_to_at: then }: Pick<StaysHere, "why" | "goes_to_at">, { goes_to, goes_to_at }: Pick<ItemWhole, "goes_to" | "goes_to_at">): boolean =>
  // What was said in this tab a moment ago has no time yet.
  isAsked({ why }) && !(goes_to && goes_to_at === undefined) && (goes_to_at === undefined || (then !== undefined && Date.parse(goes_to_at) <= Date.parse(then)));

/** What the page says once for all that wait for the tool's answer. */
export const waitSaid = (n: number, t = TRELLO): string =>
  `${count(n)} work items ${t === TRELLO ? "wait for their cards. Trello has not answered yet. They come" : "are on their way to Jira, which has not answered yet. They are there"} after that, mostly within a few minutes.`;
const unread = (t: Tells): string => `Brigade’s server cannot read its own list of the ${t.card}s it asked for. Please tell whoever runs the server. The reason is in its log.`;
/** What it says once for all that get no card because of a fault of the server's own. */
export const unreadSaid = (n: number, t = TRELLO): string => {
  const waits = t === TRELLO ? (n === 1 ? "1 work item waits for its card" : `${count(n)} work items wait for their cards`) : n === 1 ? "1 work item cannot go to Jira now" : `${count(n)} work items cannot go to Jira now`;
  return `${waits}: ${unread(t)} Once that is put right, this goes on by itself.`;
};
const NOT_MADE = "It has no card yet, and Brigade does not know why.";
/** What it says of one of which somebody has to say what is to be done. */
export const askedSaid = ({ why }: Pick<StaysHere, "why">, t = TRELLO): string =>
  t === TRELLO ? `${why === "not_made" ? NOT_MADE : "Trello’s answer was lost, so it is not known whether this has a card."} Open it to look, and to make one.`
  : `${why === "not_made" ? "It is not in Jira yet, and Brigade does not know why." : "Jira’s answer was lost, so it is not known whether this is there."} Open it to look, and to put it there.`;


/** Why a change of a work item did not go to its card, though what changes here goes there. */
export function staysSaid(stay: Stay, has: Has): string {
  if (has.jira) return staysInJira(stay, has, has.jira.again_hours);
  const { why, field, on } = stay;
  const { board, list, who, isYou } = has;
  const what = field === "title" ? "title" : "description";
  switch (why) {
    case "no_list": return list ? `No list on ${board} goes with “${list}”.` : `No list on ${board} goes with the one it is in here.`;
    case "nobody_there": return `${isYou ? "You are" : `${who ?? "Whoever has it"} is`} not on ${board}.`;
    case "not_whole": return `Its ${what} is not whole here, so the one on Trello is left as it is.`;
    case "too_long": return `${field ? `Its ${what}` : "A comment on it"} is too long for Trello.`;
    case "password": return `${field ? `Its ${what}` : "A comment on it"} has what looks like a password, which stays here.`;
    case "waits": return "Trello has not answered yet. Its card comes after that, mostly within a few minutes.";
    case "unread": return `It cannot get a card now: ${unread(TRELLO)} Once that is put right, this goes on by itself.`;
    case "unclear": return `Trello’s answer was lost, so it is not known whether this has a card on ${on || board}. Look there first: a card that is there comes here as a work item of its own. If there is none, make one.`;
    case "not_made": return `${NOT_MADE} Look on ${on || board} first: a card that is there comes here as a work item of its own. If there is none, make one.`;
    case "no_card": return "Its title is only a line or a link, and Trello makes something else of that than a card. With another title it gets one.";
    case "full": return "It can take no more changes, so it gets no card.";
    case "refused": return "Trello did not take the change. It is tried again within the hour.";
    default: return "It is another on Trello.";
  }
}

/** That it is so because of what an owner chose, or of its type: it stands on the work item alone, because nobody has anything to do about it. */
export const isMeant = ({ why }: Pick<StaysHere, "why">): boolean => why === "not_named" || why === "kind_lacks_it";

/** With the article before it, by its first letter: a company gives its types of work item names of its own. */
export const aKind = (name: string): string => `${/^[aeio]/i.test(name) ? "an" : "a"} ${name}`;

/** The same of a work item in Jira, which goes from one status to another by the steps that its company made. */
function staysInJira({ why, field, from, to, asks = [], kind, says, on }: Stay, { board, list, who, isYou }: Has, hours: number): string {
  const isIn = `It is still in ${quoted(from)} there`;
  const within = `It is tried again within ${hours > 1 ? `${count(hours)} hours` : "the hour"}`;
  const again = `${within}, and sooner when somebody changes it there.`;
  const what = field && `Its ${field === "title" ? "title" : "description"}`;
  const look = "Look there first: if it is there, it comes here as a work item of its own. If it is not, put this one there.";
  const said = says ? `, and says: ${quoted(says)}` : "";
  switch (why) {
    case "no_way": return `${isIn}, and Jira has no step from there to ${quoted(to)}. Somebody can move it on step by step in Jira, or back here.`;
    case "asks_first": return `It stays in ${quoted(from)} there until ${listed(asks.map(quoted))} ${asks.length === 1 ? "is" : "are"} filled in. After that it goes by itself.`;
    case "asks_during": return `${isIn}. The step to ${quoted(to)} asks for ${listed(asks.map(quoted))}, which a person has to choose. Somebody can take that step in Jira.`;
    case "not_named": return `${isIn}, because no status is chosen for dropped work.`;
    case "done_again": case "dropped_again": return `${isIn}, because the status for ${why === "done_again" ? "done" : "dropped"} work has to be chosen again. An owner of the team can do that on the page Jira. After that it goes by itself.`;
    case "kind_lacks_it": return `${isIn}, because ${aKind(kind ?? "")} has no ${quoted(to)} in Jira.`;
    // Of new work, which is in no status there yet.
    case "refused": if (kind) return `Jira did not make a new ${kind} of it${said}. ${within}.`;
      if (field === "person" && who !== undefined) return `Jira does not let ${isYou ? "you" : who} have work in ${board}.`;
      return from && to ? `${isIn}. Jira did not take the step to ${quoted(to)}${said}. ${again}` : `Jira did not take ${field ? "the change" : "a comment on it"}${said}. ${again}`;
    case "no_list": return `No status in ${board} goes with ${list ? quoted(list) : "the list it is in here"}.`;
    case "nobody_there": return `We do not know who ${isYou ? "you are" : `${who} is`} in Jira. An owner of the team can say so on the page Jira, under “Who is who”.`;
    case "not_whole": return `${what} is not whole here, so the one in Jira is left as it is.`;
    case "too_long": return `${what ?? "A comment on it"} is too long for Jira.`;
    case "password": return `${what ?? "A comment on it"} has what looks like a password, which stays here.`;
    case "wants": return `A new ${kind ?? "work item"} in ${board} needs ${listed(asks.map(quoted))} filled in, and Brigade does not know what to put there. Somebody can make it in Jira. It comes here then as a work item of its own.`;
    case "waits": return "Jira has not answered yet. It is there after that, mostly within a few minutes.";
    case "unread": return `It cannot go to Jira now: ${unread(tellsOf({ tool: "jira" }))} Once that is put right, this goes on by itself.`;
    case "unclear": return `Jira’s answer was lost, so it is not known whether this is in ${on || board}. ${look}`;
    case "not_made": return `It is not in ${on || board} yet, and Brigade does not know why. ${look}`;
    case "no_card": return `The type that was chosen for new work is not in ${board} any more. An owner of the team can choose another one on the page Jira.`;
    case "full": return "It can take no more changes.";
    default: return "It is another in Jira.";
  }
}

/**
 * What the history says, behind the word Brigade, of a number that the server gave by itself, which is nobody's act: what was made here had a card's, on a machine
 * that did not know of the board yet, or a card has its own again. `numberSaid` of the command has the same words.
 */
export function numberSaid({ what, by, theirs }: Pick<Event, "what" | "by" | "theirs">): string | undefined {
  const [, was, is] = /^renumbered from (\d+) to (\d+)$/.exec(what) ?? [];
  if (by || !is || (theirs && !theirs.old)) return undefined;
  return theirs ? `renumbered from ${was} to its card’s number ${inTool(theirs.tool)}, ${is}` : `renumbered from ${was}, a number for cards on Trello, to ${is}`;
}

/** Why the numbers of work that is made here jump, for whoever wonders. `isWhole`: every card here has its own. */
export function numbersSaid(from: readonly number[], isWhole: boolean, t = TRELLO): string | undefined {
  const [now, before] = [from.at(-1), from.at(-2)];
  if (now === undefined) return undefined;
  if (before !== undefined) return `The ${t.card}s ${t.at} have come near ${before}, so work made here is numbered from ${now} on. What has a number keeps it.`;
  return `Work made here is numbered from ${now} on, and ${t === TRELLO ? `a card keeps its number from Trello${isWhole ? "" : " where nothing here had it"}` : `what came from ${t.tool} keeps its key`}.`;
}

/** The words of a change that somebody made there, beside a name that says where that was. What the tool alone did comes first, and how the work item ended or was opened for it was here. `by`: the name, where one is known. */
export function wordsThere(what: string, theirs: Theirs, by: string | undefined): string {
  const { tool } = theirs;
  const all = what.split("; ").map((words) => (words.endsWith(` ${inTool(tool)}`) ? words.slice(0, -` ${inTool(tool)}`.length) : words));
  if (!isTheTools({ what, theirs, ...(by && { by }) })) return all.join("; ");
  // That it got a place by that is nothing more that happened.
  const told = what.split("; ").map((words, nth) => ofTheTool(tool)[words] ?? (by ? undefined : FOR_A_RELEASE[words]) ?? (ENDS.test(words) ? `${words.replace("ended: ", "")} here` : all[nth]!));
  return [...told.filter((_, nth) => !ENDS.test(all[nth]!) && !isPlace(all[nth]!)), ...told.filter((_, nth) => ENDS.test(all[nth]!))].join("; ");
}
const ENDS = /^(closed|reopened|ended: .*)$/;
const isPlace = (words: string): boolean => words.startsWith("placed in ");

/** The whole line of a change that the tool stands before, and no name; of any other nothing. */
export const toolSaid = ({ what, by, theirs }: Pick<Event, "what" | "by" | "theirs">): string | undefined =>
  theirs && isTheTools({ what, theirs, ...(by && { by }) }) ? `${startInTool(theirs.tool)}: ${wordsThere(what, theirs, by)}` : undefined;

const ACTS: Record<string, string> = {
  created: "added it", retitled: "changed the title", "description changed": "changed the description", unassigned: "took the assignment off", "tags removed": "took the tags off",
  "is open again": "opened it again", reopened: "opened it again", "comment changed": "changed a comment", "comment deleted": "deleted a comment", closed: "ended it",
};
/** A new key, as the history has it once the tool's name is off it or still in it. */
const KEYED = /^is ([A-Z][A-Z0-9_]*-\d+)(?: in Jira)? now$/;
const isAway = (words: string): boolean => words.startsWith("moved to the space ");
/** What somebody did there, after their name: "commented", "moved it to Review and archived it". */
export function cameSaid({ what, theirs }: Pick<CameIn, "what" | "theirs">): string {
  const all = wordsThere(what, theirs, "somebody").split("; ");
  // A move to another space gives a new key and the project of that space, and is one thing that somebody did.
  const space = all.find(isAway), key = all.map((one) => KEYED.exec(one)?.[1]).find(Boolean);
  const moved = space && key ? [`${space} (now ${key})`, ...all.filter((one) => one !== space && !KEYED.test(one) && one !== "put in a project")] : all;
  // The card's end there and the work item's here are one thing that happened.
  const some = moved.filter((one) => !(all.length > 1 && (one === "closed" || one.startsWith("ended: ")) && all.some((other) => other === "archived" || other === "deleted")));
  const words = some.map((one) => (one === "changed" ? `changed the ${tellsOf(theirs).card}` : ACTS[one]) ?? one.replace(/^created in /, "added it to ").replace(/^ended: .*/, "ended it").replace(/^moved to /, "moved it to ").replace(/^assigned to /, "assigned it to ").replace(/^tagged /, "tagged it ").replace(/^put in a project$/, "put it in a project").replace(/^taken out of its project$/, "took it out of its project").replace(/^placed in .*/, "gave it another place").replace(/^(archived|deleted)$/, "$1 it").replace(/^followed no more$/, "let go of it"));
  // Two words of the board can be one thing that somebody did, and that a text is settled is the board's own affair.
  return listed([...new Set(words)].filter((one, _, all) => all.length === 1 || !/^(title|description) settled$/.test(one)));
}

/** What is said of work that nobody is named for, where the change does not say why either. */
const ALONE: Record<string, string> = { reopened: "It is on the lists again", "ended: done": "It ended here, as done", "ended: dropped": "It ended here, as dropped" };
/** The line of work that has another key because its space has one: nobody touched it, so the tool stands before it. */
function rekeyed({ what, theirs }: Pick<CameIn, "what" | "theirs">): string | undefined {
  const all = wordsThere(what, theirs, "somebody").split("; "), key = all.map((one) => KEYED.exec(one)?.[1]).find(Boolean);
  return key && !all.some(isAway) ? [`${startInTool(theirs.tool)}: its key is ${key} now`, ...all.filter((one) => !KEYED.test(one))].join("; ") : undefined;
}
/** The whole line of it, by whoever `name` is. What the tool alone did stands before no name, and work that ends or comes back with what it is part of there was ended and opened by nobody, and placed by nobody. */
export const cameLine = (one: Pick<CameIn, "what" | "theirs">, name: string | undefined): string =>
  toolSaid({ what: one.what, theirs: one.theirs, ...(name && { by: name }) }) ?? rekeyed(one) ?? ((!name && ALONE[one.what.split("; ").filter((words) => !isPlace(words)).join("; ")]) || `${name || "Somebody"} ${cameSaid(one)}`);

const more = (n: number, one: string, many = `${one}s`): string => `${count(n)} more ${n === 1 ? one : many}`;
/** What is said of one card, where its reason is one of a card's own. */
function ofCard({ why, count: n }: LeftThere, { tool, at }: Tells): string | undefined {
  switch (why) {
    case "password": return "A password in it was left out. Nobody here can read it.";
    case "long_title": return `Its title has ${count(n)} characters. It is cut here, and stands whole under the text.`;
    case "long_text": return `There is no room here for all of its text. The rest is ${at}.`;
    case "long_ticks": return `It has more to tick than there is room for here. The rest is ${at}.`;
    case "unread": return "It could not be read. It is here with its number alone.";
    case "too_many_on_card": return `${more(n, "person is", "people are")} on it than can be named here.`;
    case "too_many_labels": return `${more(n, "label is", "labels are")} on it than a work item can have.`;
    case "missing_labels": return `${tool} did not say what ${n === 1 ? "one of its labels is" : `${count(n)} of its labels are`}.`;
    case "link_password": return `${n === 1 ? `A link stays ${at}: it has a password in its address` : `${count(n)} links stay ${at}: they have a password in their address`}.`;
    case "odd_links": return `${n === 1 ? `A link stays ${at}: it does` : `${count(n)} links stay ${at}: they do`} not lead to a web page.`;
    case "too_many_links": return `${more(n, "link is", "links are")} on it than a work item can have.`;
    case "old_comments": return `It has very many comments. The newest are here, and ${count(n)} older ${n === 1 ? "one is" : "ones are"} ${at}.`;
    case "missing_comments": return `${tool} counts ${more(n, "comment")} on it than it hands out.`;
    default: return undefined;
  }
}

export interface Stayed {
  key: string;
  card?: number;
  title: string;
  says: string;
  isPassword?: boolean;
}
/** Where the look has one sentence in two parts, the second as a sentence of its own. */
const whole = ({ at, card }: Tells): Partial<Record<LeftThere["why"], string>> => ({
  strangers: `Only ${at}, because whoever wrote there is not on that board.`,
  unassigned: `Assigned to nobody here, because whoever has them ${at} did not come along.`,
  files: `They stay ${at}. A ${card} that has some says so, with a link.`,
  comments_no_person: `They stay ${at}. A comment comes here when it is by a person with an active account.`,
});
const sentenceOf = (words: string): string => words.charAt(0).toUpperCase() + words.slice(1);
/** What did not come, or not whole: card by card where it is a card's, and the rest in one line for each reason. What only looks different here is not among it, nor the list that showed whose the board is. */
export function stayed(left: readonly LeftThere[], files?: FilesCome, board: Pick<BoardFollowed, "tool" | "space"> = {}): Stayed[] {
  const t = tellsOf(board);
  const words = whole(t);
  const cards = new Map<number, Stayed & { card: number }>();
  const others: LeftThere[] = [];
  const adds = (card: number, title: string, says: string, isPassword: boolean) => {
    const had = cards.get(card);
    cards.set(card, { key: `${card}`, card, title: had?.title || title, says: had ? `${had.says}\n${says}` : says, isPassword: had?.isPassword || isPassword });
  };
  for (const one of left) {
    const { card, why, title = "" } = one;
    // Where they can come, each that does not says why at its card.
    if (why === "files" && files) continue;
    const says = card === undefined ? undefined : ofCard(one, t);
    if (card === undefined || says === undefined) {
      if (!["due_dates", "checklists", "empty_lists", "joined_lists", "our_lists"].includes(why)) others.push(one);
      continue;
    }
    adds(card, title, says, why === "password");
  }
  for (const { number, ...at } of (files?.is === "no" ? undefined : files?.items) ?? []) {
    const says = filesStay(at, files!.most, t);
    if (says) adds(number, "", says, false);
  }
  // What only some may read there stands in one line with the work items of which that is so.
  // The files of which that is so are counted with them, and so are those of closed accounts.
  const hung = files && files.is !== "no" ? staying((files.items ?? []).flatMap(({ stay = [] }) => stay)) : undefined;
  const closed = board.space && forSome(left, board.space, hung);
  const notes = others.reduce((n, { why, count }) => (why === "comments_no_person" ? n + count : n), 0);
  const nobodys = hung && hung.noPerson > 0 ? byNobody(notes, hung.noPerson) : undefined;
  const reasons = [...new Set(others.map(({ why }) => why))].filter((why) => !(closed && why === "comments_for_some") && !(nobodys && why === "comments_no_person"));
  const rest = reasons.flatMap((why) => differences({ tool: t.tool, boards: [], left: others.filter((one) => one.why === why) }).map(({ what, then }) => ({ key: what, title: what.replace(/[.,:]$/, ""), says: words[why] ?? sentenceOf(then) })));
  if (nobodys) rest.push({ key: nobodys.what, title: nobodys.what, says: `They ${nobodys.then}`.replace(/^They stays/, "It stays") });
  return [...[...cards.values()].sort((a, b) => a.card - b.card), ...rest, ...(closed ? [{ key: closed.what, title: closed.what, says: `${t.tool} shows ${closed.is === 1 ? "it only to some people, so it does not come" : "them only to some people, so none of them comes"} here.${closed.moved}` }] : [])];
}
