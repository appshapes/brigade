// What the board has of another tool, such as Trello: whose word something is that was written there, and what a card says.

import type { AddedLine, Elsewhere, Event, Item, Person, PersonElsewhere, PersonId, ReleaseElsewhere, Theirs } from "../shapes.ts";
import { dayOf } from "./project.ts";

const NAMES: Record<string, string> = { trello: "Trello", jira: "Jira" };
export const toolName = (tool: string): string => NAMES[tool] ?? tool;

/** Where something is, as people say it of that tool. */
export const inTool = (tool: string): string => `${tool === "jira" ? "in" : "on"} ${toolName(tool)}`;
/** The same at the start of a line: "On Trello", "In Jira". */
export const startInTool = (tool: string): string => inTool(tool).replace(/^[io]/, (first) => first.toUpperCase());

/** What something is called by: its key from another tool, or its number, or that there is none yet. */
export const numbered = ({ number, key }: Pick<Item, "number" | "key">): string => key ?? (number > 0 ? String(number) : "new");

/** What a release is there, as the line under its name says it. `of`: the project it is a release of. */
export const releaseThere = ({ is, key }: ReleaseElsewhere, name: string, of: string): string => `The ${is ?? "release"} ${key ?? name} of ${of}`;

/** What a release's text says beside where it comes from: the server writes that as the first line, for a reader that shows nothing else of it. `name`: that of the release here. */
export function textOf({ tool, name: whole, link }: ReleaseElsewhere, name: string, text: string): string {
  const [first, ...others] = text.split("\n");
  return first === `Written ${inTool(tool)}: ${whole ?? name}${link ? `, ${link}` : ""}` ? others.join("\n").trimStart() : text;
}

/** The tool's own word for how something ended, which stands with how it stands there. */
const ENDED_AS = "Resolution";
const endedAs = ({ added }: Elsewhere): string | undefined => added?.lines?.find(({ name }) => name === ENDED_AS)?.text;

/** The lines under the text, those of one name together, with the day it is due before them. Nothing where there is no table: then the day stands by itself. */
export function rowsOf({ added }: Elsewhere): { name: string; all: AddedLine[] }[] {
  const lines = added?.lines?.filter(({ name }) => name !== ENDED_AS) ?? [];
  if (lines.length === 0) return [];
  const rows = new Map<string, AddedLine[]>();
  if (added?.due) rows.set("Due", [{ name: "Due", text: dayOf(added.due) }]);
  for (const one of lines) rows.set(one.name, [...(rows.get(one.name) ?? []), one]);
  return [...rows].map(([name, all]) => ({ name, all }));
}

/** Whoever wrote something there, by the name they have there. The file says beside it where that was, and here a word of its own does. Of several of `people` who are shown by one name there, each has the number that we gave them behind it. */
export function nameThere(name: string | undefined, { tool, by }: Theirs, people: readonly Person[] = []): string | undefined {
  const end = `, on ${toolName(tool)}`;
  const itself = name?.endsWith(end) ? name.slice(0, -end.length) : name;
  const its = by && people.flatMap(({ elsewhere = [] }) => elsewhere).find((one) => one.tool === tool && one.id === by)?.name;
  return itself && its && !signsInAs({ tool, name: its }) ? `${itself} (${its})` : itself;
}

/** Which of the team's people that is, for the colour of their face and nothing more: what the file says of it proves nothing. */
export const personThere = (people: readonly Person[], { tool, by }: Theirs): PersonId | undefined =>
  by === undefined ? undefined : people.find(({ elsewhere }) => elsewhere?.some((one) => one.tool === tool && one.id === by))?.id;

/** What somebody signs in with there; nothing where it is the number, as "Jira 1", that we give to each of several who are shown by one name. */
export const signsInAs = ({ tool, name }: Pick<PersonElsewhere, "tool" | "name">): string | undefined =>
  name?.startsWith(`${toolName(tool)} `) && /^\d+$/.test(name.slice(toolName(tool).length + 1)) ? undefined : name || undefined;

/** Where somebody is known from who cannot read the board yet: a tool's name. */
export const cameWith = ({ not_here, elsewhere }: Pick<Person, "not_here" | "elsewhere">): string | undefined =>
  not_here ? (elsewhere?.[0] ? toolName(elsewhere[0].tool) : "another tool") : undefined;

/** What stands behind the name of the board that a card is on: how the card stands there, where that is not as it does here. `list` is the name of its list here, and `still` that of its card's where it was moved here and not there. `isDropped`: that it is not going to be done here, and nobody should read that it is done. */
export function cardWords(of: Elsewhere, list: string | undefined, history: readonly Event[], still?: string, isDropped = false): string {
  const { tool, list: there, stands, gone, files = 0, added } = of;
  const on = inTool(tool);
  const as = endedAs(of);
  const since = (said: string) => history.findLast(({ what }) => what.split("; ").includes(said))?.at;
  const counted = files > 0 ? `with ${files === 1 ? "1 file" : `${files} files`}` : "";
  switch (stands) {
    case "deleted": {
      const at = since(gone === "for some" ? `is shown only to some people ${on}` : gone ? `cannot be read ${on} any more` : `deleted ${on}`);
      if (gone === "for some") return `shown only to some people there${at ? ` since ${dayOf(at, "short")}` : ""}, no longer followed`;
      if (gone) return at ? `not readable there since ${dayOf(at, "short")}` : "cannot be read there any more";
      return `deleted there${at ? ` on ${dayOf(at, "short")}` : ""}`;
    }
    case "archived": return ["archived there", counted].filter(Boolean).join(", ");
    case "moved": return `moved there to a ${tool === "jira" ? "space" : "board"} that is not followed`;
    case "let go": return "no longer followed";
    case "done": return [as ? `as “${as}” there` : isDropped ? "finished there" : "done there", counted].filter(Boolean).join(", ");
    default: return [as ? `as “${as}” there` : "", added?.complete ? "marked complete there" : "", still ? `still in ${still}` : there && !as && there !== list ? `in ${there} there` : "", counted].filter(Boolean).join(", ");
  }
}

/** Whether the way to its card leads anywhere: one that was deleted, or that nobody can read any more, has none. One that some people alone are shown opens for them. */
export const hasWayThere = ({ stands, gone }: Pick<Elsewhere, "stands" | "gone">): boolean => stands !== "deleted" || gone === "for some";

/** Who marked a card as complete that stands open, and when. Of one that came with the mark nobody knows either. */
export function markedThere({ tool, stands, added }: Elsewhere, history: readonly Event[], people?: readonly Person[]): { who?: string; at?: string } | undefined {
  if (stands !== "open" || !added?.complete) return undefined;
  const one = history.findLast(({ what }) => what.split("; ").includes(`marked complete ${inTool(tool)}`));
  if (!one) return {};
  const who = one.theirs && nameThere(one.by, one.theirs, people);
  return { ...(who && { who }), at: one.at };
}

/** What a card says of its day, and whether it was ticked as complete, which ends nothing here before the card is archived. */
export function dueWords({ tool, added }: Elsewhere): string | undefined {
  return added?.due && `Due ${inTool(tool)}: ${dayOf(added.due)}${added.complete ? ". Marked complete there." : ""}`;
}

/** Whether a line of the history says itself who did it: the owner put right who somebody there is. No name stands before it, because nothing in the file proves whose word it was. */
export const isNobodys = ({ what, theirs }: Pick<Event, "what" | "theirs">): boolean =>
  !!theirs?.old && what.startsWith(SAID) && what.split("; ").every((one) => one.startsWith(SAID) || one.startsWith("assigned to "));
const SAID = "an owner of the team said that ";

/** Whether a line says only that the other tool has now what was changed here: the server did it there, and whoever changed it here is in the line before. */
export const isEcho = ({ what, by, theirs }: Pick<Event, "what" | "by" | "theirs">): boolean => !!theirs?.old && !by && !theirs.by && !what.startsWith("renumbered from ");

/** What becomes of a card in the other tool and is nobody's act here: some people alone see it, nobody can read it any more, or it is followed again; and why work that nobody touched there has ended here or is back. Each with its words behind the tool's name. */
export const ofTheTool = (tool: string): Record<string, string> => ({
  [`is shown only to some people ${inTool(tool)}`]: "shown only to some people",
  [`cannot be read ${inTool(tool)} any more`]: "cannot be read any more",
  [`comes from ${toolName(tool)} again`]: "followed again",
  ...Object.fromEntries(WHY.map((why) => [`${why} ${inTool(tool)}`, why])),
});
const WHY = ["its version is out", "its version is not out now", "its epic is done", "its epic is not done now", "finished for 14 days"];
/** What a version that comes out there, or is taken back, does to work that is not finished: nobody's act where no name is known. It gives no reason, because somebody may have taken the version off the work itself. */
export const FOR_A_RELEASE: Record<string, string> = { "said that it is for no release now": "it is for no release now", "said which release it is for": "it is for a release now" };
/** Whether the tool stands before a line of the history and no name: of `ofTheTool` also where one is known. */
export function isTheTools({ what, by, theirs }: Pick<Event, "what" | "by" | "theirs">): boolean {
  if (!theirs) return false;
  const all = what.split("; ");
  const isNews = !by && !theirs.old && !all.some((one) => one.startsWith("created in "));
  return all.some((one) => Object.hasOwn(ofTheTool(theirs.tool), one) || (isNews && Object.hasOwn(FOR_A_RELEASE, one)) || LET_ONLY_SOME.test(one));
}
/** A file or a comment is gone there or is for some now: which of the two, and who did it, the tool does not say. */
const LET_ONLY_SOME = /^deleted (a file|a comment|\d+ files), or let only some read (it|them)$/;

/** What happened last to a work item, but for a match that was put right and for what the server did in the other tool, which are no news. */
export const lastOf = (history: readonly Event[] = []): Event | undefined =>
  history.findLast((one) => !isNobodys(one) && !isEcho(one)) ?? history.findLast((one) => !isNobodys(one));

/** The names of several, as a sentence has them. */
export const andOf = (names: string[]): string => (names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names[0] ?? "");
