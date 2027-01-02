// What is different here of a Jira space that comes (work item 833), line by line as the look before it has them. The server says numbers.

import type { BoardFollowed, LeftThere, LookAnswer, SpaceLooked, SpaceThere } from "../shapes.ts";
import { byNobody, count, differences, many, quoted, type Said } from "./look.ts";
import { listed } from "./project.ts";

const ROWS: Record<SpaceThere["rows"][number], string> = { due: "due dates", priority: "priorities", linked: "links to other work items", reported_by: "reporters" };
const capital = (words: string): string => words.charAt(0).toUpperCase() + words.slice(1);
const items = (n: number): string => `${count(n)} work item${n === 1 ? "" : "s"}`;

/** How many files stay there for the two reasons that Jira has, where files come. */
export interface FilesStaying {
  noPerson: number;
  forSome: number;
}
/** Jira's count of a space less what it shows us has both in it, those that only some may read and those that were moved away since, and nothing tells them apart. */
const mayBeMoved = (hidden: number): string => (hidden === 0 ? "" : " It can be fewer work items: for a while, Jira also counts those that were moved to another space.");
/** What stays there because only some may read it, the comments, the files and the work items in one line; nothing where there is none of them. `files`: none where no file comes. */
export function forSome(left: readonly LeftThere[], { for_some, hidden }: Pick<SpaceThere, "for_some" | "hidden">, files?: FilesStaying): Said & { is: number; moved: string } | undefined {
  const notes = left.reduce((n, one) => (one.why === "comments_for_some" ? n + one.count : n), 0);
  const those = for_some + hidden;
  const hung = files?.forSome ?? 0;
  const is = notes + hung + those;
  if (is === 0) return undefined;
  const what = [...(notes > 0 ? [`${count(notes)} comment${notes === 1 ? "" : "s"}`] : []), ...(hung > 0 ? [`${count(hung)} file${hung === 1 ? "" : "s"}`] : []), ...(those > 0 ? [`${hidden > 0 ? "up to " : ""}${items(those)}`] : [])];
  const moved = mayBeMoved(hidden);
  return { is, moved, what: `${capital(listed(what))} that only some may read`, then: `${is === 1 ? "stays" : "stay"} in Jira.${moved} There can also be comments${files ? " and files" : ""} that Jira does not show to Brigade, and we cannot count those.` };
}

/** How a space comes that is not the first one here. `others`: those that are. */
export function besideSaid(site: string, name: string, others: readonly Pick<BoardFollowed, "name" | "writes">[]): string {
  const goes = others.filter(({ writes }) => writes);
  const yes = goes.length === 0 ? "" : `, and your yes for ${goes.length === 1 ? goes[0]!.name : "the others"} does not count for it`;
  return `This space of ${site} comes onto the same board as ${others.length === 1 ? others[0]!.name : `your ${count(others.length)} other spaces`}. It follows Jira after that: what changes there changes here. Nothing goes back to ${name} unless you allow it later${yes}.`;
}

/** `done`: the name of the list here for what is finished. `files`: those that stay, where files come. `other`: a key of another space that is here. */
export function differs(there: SpaceThere & Partial<Pick<SpaceLooked, "only_reads" | "project" | "ends">>, { boards, left, numbers_from: from }: Pick<LookAnswer["beside"], "boards" | "left" | "numbers_from">, done: string, files?: FilesStaying, other?: string): Said[] {
  const said: Said[] = [];
  const says = (what: string, then: string) => said.push({ what, then });
  const isVersions = there.releases_are === "versions";

  // Nobody sees the numbers that its work gets here.
  if (there.key && other) says("The keys stay.", `${there.key} is called that here too. Each space counts from 1, so there can be ${other.replace(/\d+$/, "")}${/\d*$/.exec(there.key)![0]} as well, and the key says which is which.`);
  else if (there.key) says("The keys stay.", `${there.key} is called that here too.${from === undefined ? "" : ` Work that is made here is numbered from ${from} on.`}`);

  const its = `has a project of its own here${there.project ? `, called ${quoted(there.project)}` : ""}.`;
  const project = `This space ${its}`;
  const noWork = (n: number) => `${n === 1 ? "has" : "have"} no open work and ${n === 1 ? "stays" : "stay"} in Jira.`;
  if (there.releases > 0) {
    const others = there.epics > 0 ? ` ${there.epics === 1 ? "One" : count(there.epics)} more ${noWork(there.epics)}` : "";
    const then = there.releases === 1 ? "comes as a release, with its work." : "come as releases, each with its work.";
    says(many(there.releases, isVersions ? "version" : "epic"), `${then}${isVersions ? " The name of an epic stays on its work as a tag." : others} ${project}`);
  } else if (there.epics > 0) says(many(there.epics, "epic"), `${noWork(there.epics)} ${project}`);
  else says("This space", its);

  if (there.above > 0) says(`${many(there.above, "work item")} above the epics,`, `of the type${there.above_types.length === 1 ? "" : "s"} ${listed(there.above_types.map(quoted))}, ${there.above === 1 ? "stays" : "stay"} in Jira.`);
  if (there.subtasks > 0) says(many(there.subtasks, "subtask"), there.subtasks === 1 ? "comes as a work item, and says what it is part of." : "come as work items, and each says what it is part of.");
  if (there.types.length > 0) says("The type,", `such as ${listed(there.types.slice(0, 2), true)}, is a tag here.`);

  const ends = isVersions ? "until its version is out, and for 14 days where there is no version to wait for. Then it ends here." : "for 14 days, or until its epic is out, and then ends here.";
  const [stays, them] = there.finished === 1 ? ["stays", "it"] : ["stay", "them"];
  const dropped = there.ends?.filter(({ is_dropped }) => is_dropped).length ?? 0;
  const goes = dropped === 0 ? `stands in ${done} ${ends}`
    : dropped === there.ends!.length ? "ends here at once, as dropped."
    : `stands in ${done} ${ends} What is dropped here ends at once.`;
  says("What is finished", `${goes}${there.finished > 0 ? ` ${capital(many(there.finished, "work item"))} would have ended here by now, and ${stays} in Jira. Once the space is here, you can bring ${them} too.` : ""}`);

  // What the general part left, a password first.
  const general = (isOne: (one: LeftThere) => boolean) => said.push(...differences({ tool: "Jira", boards: [], left: left.filter(isOne), key: there.key }));
  general(({ why }) => why === "password");
  if (there.lost > 0) {
    says(`${many(there.lost, "text")} with colours, panels or layouts`, there.lost === 1 ? "comes as plain text. In Jira it stays as it is, and a change made here does not go there." : "come as plain text. In Jira they stay as they are, and a change made here does not go there.");
  }
  if (there.has_pictures) says("Pictures in a text", `stand there by their names, and ${files ? "are among the files of the work item" : "stay in Jira"}.`);
  const isLater = (why: LeftThere["why"]) => why === "comments_for_some" || why === "comments_no_person";
  general(({ why }) => why !== "password" && !isLater(why));

  const closed = forSome(left, there, files);
  if (closed) says(closed.what, closed.then);
  const notes = left.reduce((n, { why, count }) => (why === "comments_no_person" ? n + count : n), 0);
  if (notes + (files?.noPerson ?? 0) > 0) said.push(byNobody(notes, files?.noPerson ?? 0));

  if (there.rows.length > 0) says(capital(listed(there.rows.map((row) => ROWS[row]))), "stand small under the text.");
  const uses = boards.flatMap(({ comes, uses }) => (comes ? (uses ?? []) : []));
  if (there.more_fields > 0) uses.push(`${count(there.more_fields)} more field${there.more_fields === 1 ? "" : "s"}`);
  if (uses.length > 0) says("With no place here:", `${listed(uses)}. All of that stays in Jira.`);
  if (there.only_reads) says("Brigade may only read there.", "That is enough for all of this.");
  return said;
}

/** How much of a space would come, over the board: `cards` work items, of which `known` are here since it was brought before. */
export function howMuch({ releases, releases_are }: Pick<SpaceThere, "releases" | "releases_are">, cards: number, known: number): string {
  const one = releases_are === "versions" ? "version" : "epic";
  const all = `${cards === 1 ? "One work item" : items(cards)}${releases > 0 ? ` and ${releases === 1 ? `one ${one}` : `${count(releases)} ${one}s`}` : ""}.`;
  if (known > 0) return `${all} ${known >= cards ? (cards === 1 ? "The work item is" : "All the work items are") : known === 1 ? "One work item is" : `${count(known)} of the work items are`} here already.`;
  return `${all} ${cards === 1 && releases === 0 ? "It is not" : "None of them is"} here yet.`;
}
