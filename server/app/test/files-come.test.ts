// What is said of the files on the cards of a board of Trello (work item 786).

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { beforeEach, test } from "node:test";
import { FILES_ON_ONE, filesAt, filesDecided, filesFirst, filesSaid, filesStay, filesWait, hangsSaid, isOver, linksSaid, othersBring, staying } from "../src/core/files-come.ts";
import { LINKS_ON_ONE } from "../src/core/look.ts";
import { byNobody, TRELLO, tellsOf } from "../src/core/look.ts";
import { forSome } from "../src/core/differs.ts";
import type { BoardFollowed, FilesCome } from "../src/shapes.ts";
import { inEachZone } from "./when.ts";

let NOW: number;
beforeEach(() => {
  NOW = new Date(2026, 11, 30, 14, 30, 0).getTime();
});
const in_ = (minutes: number): string => new Date(NOW + minutes * 60_000).toISOString();
const files = (more: Partial<FilesCome> = {}): FilesCome => ({ is: "yes", files: 7, cards: 5, bytes: 465_000, here: 0, here_bytes: 0, room: 4_800_000_000, most: 25_000_000, ...more });
const said = (more: Partial<FilesCome>, board: Partial<BoardFollowed> = {}) => filesSaid(files(more), board, NOW).says;
const board = (its: FilesCome | undefined, more: Partial<BoardFollowed> = {}) => ({ id: "b", name: "Ferry app", is: "here", ...(its && { files: its }), ...more }) as BoardFollowed;

inEachZone(test, "the page says when they come, and how far they are", () => {
  assert.equal(said({ is: "unsaid" }), "7 files on 5 open cards, 465 KB together. They come a day after an owner has seen this.");
  assert.equal(said({ is: "seen", begins: in_(24 * 60) }), "7 files on 5 open cards, 465 KB together. They begin to come tomorrow.");
  assert.match(said({ is: "seen", begins: in_(120) }), /They begin to come later today\.$/);
  assert.match(said({ is: "seen", begins: in_(20) }), /They begin to come within the hour\.$/);
  assert.match(said({ is: "seen", begins: in_(-1) }), /They come one after the other\.$/);
  assert.equal(said({ here: 3, here_bytes: 180_000 }), "3 of 7 files are here, 180 of 465 KB. The others come one after the other.");
  assert.equal(said({ here: 7, here_bytes: 465_000 }), "7 files are here, 465 KB together. What is attached there later comes too.");
  // A board that was brought again: they are here, whether an owner spoke of them or not.
  for (const is of ["unsaid", "seen"] as const) assert.equal(said({ is, begins: in_(60), here: 7, here_bytes: 465_000 }), "7 files are here, 465 KB together. What is attached there later comes too.");
  assert.equal(said({ files: 0, cards: 0, bytes: 0 }), "No open card has a file now. What is attached there later comes too.");
  assert.equal(said({ here: 3 }, { paused: { by: "c1", since: in_(-1) } }), "3 of 7 files are here. The others come once it goes on.");
  assert.equal(said({ files: 1, cards: 1, here: 1 }), "1 file is here, 465 KB. What is attached there later comes too.");
});

test("off, what is here stays and the rest is on Trello", () => {
  assert.equal(said({ is: "no", here: 3 }), "3 files are here and stay. 4 more stay on Trello, and so does what is attached there later.");
  assert.equal(said({ is: "no" }), "7 files on 5 open cards stay on Trello, and so does what is attached there later.");
  assert.equal(said({ is: "no", here: 7 }), "7 files are here and stay. What is attached there later stays on Trello.");
});

test("without room it says who can make some", () => {
  assert.deepEqual(filesSaid(files({ here: 3, full: "team" }), {}, NOW), { says: "3 of 7 files are here.", then: "The others wait: there is no more room for them. Whoever runs the server can give your team more. A file that is removed here still takes its room for 30 days." });
  assert.match(filesSaid(files({ here: 6, full: "disk" }), {}, NOW).then!, /^The other one waits: the server has no room left\. Whoever runs it can give it more\.$/);
  const over = files({ is: "seen", begins: in_(-60), files: 1230, bytes: 6_100_000_000 });
  assert.ok(isOver(over) && !isOver({ ...over, is: "yes" }));
  assert.match(filesSaid(over, {}, NOW).says, /There is room here for 4\.8 GB of them\. Turn this on, and the cards that changed last come first/);
});

inEachZone(test, "an owner is told on Home before they come, of several boards in one line", () => {
  const seen = files({ is: "seen", begins: in_(24 * 60 - 5) });
  assert.deepEqual(filesWait([board(seen)], NOW), [{ isOver: false, boards: ["b"], title: "7 files come from Ferry app tomorrow", says: "On 5 open cards at Trello, 465 KB together." }]);
  // A no is for both ways, where files go there from here.
  const act = { by: "c1", since: "2026-12-01T00:00:00Z" };
  assert.equal(filesWait([{ ...board({ ...seen, goes: act }), writes: act }], NOW)[0]!.says, "On 5 open cards at Trello, 465 KB together. If you leave them there, what is added here stays here too.");
  assert.equal(filesWait([board(files({ is: "unsaid" }))], NOW)[0]!.title, "7 files come from Ferry app tomorrow");
  const two = filesWait([board(seen), board(files({ is: "seen", begins: in_(90), files: 45 }), { id: "c" })], NOW);
  assert.deepEqual([two.length, two[0]!.title, two[0]!.boards], [1, "52 files come from 2 boards on Trello today", ["b", "c"]]);
  const over = filesWait([board(files({ is: "unsaid", files: 1230, bytes: 6_100_000_000 }))], NOW);
  assert.deepEqual([over[0]!.title, over[0]!.isOver], ["1,230 files on Ferry app are more than there is room for", true]);
  assert.match(over[0]!.says, /There is room here for 4\.8 GB\. None comes until an owner says so\.$/);
  const more = files({ is: "unsaid", files: 2050, bytes: 5_000_000_000 });
  assert.equal(filesWait([board(more), board(more, { id: "c" })], NOW)[0]!.title, "4,100 files on 2 boards at Trello are more than there is room for");
  assert.equal(filesDecided([board(seen)], ["b"]), undefined);
  assert.deepEqual(filesDecided([board(files({ by: "c2" }))], ["b"]), { title: "7 files come from Ferry app now", by: "c2" });
  assert.deepEqual(filesDecided([board(files({ is: "no", by: "c2" }))], ["b"]), { title: "7 files stay on Trello", by: "c2" });
  // Nothing is said once somebody spoke, once they come, while it is paused, and where nothing hangs.
  for (const one of [board(files()), board(files({ is: "no" })), board(files({ is: "seen", begins: in_(-1) })), board(seen, { paused: { by: "c1", since: in_(-1) } }), board(files({ is: "unsaid", files: 0, bytes: 0 })), board(undefined)]) assert.deepEqual(filesWait([one], NOW), []);
});

test("a work item says what is on its way and why the rest is not", () => {
  const says = (at: Parameters<typeof filesAt>[0], here = 0) => filesAt(at, here, 25_000_000).map(({ name, says }) => (name ? `${name}: ${says}` : says));
  assert.deepEqual(says({ coming: 2 }), ["2 files are on their way from Trello."]);
  assert.deepEqual(says({ coming: 2 }, 1), ["2 more are on their way from Trello."]);
  assert.deepEqual(says({ stay: [{ why: "too_large", count: 1, files: [{ name: "film.mov", size: 31_000_000 }] }], strangers: 1 }), ["film.mov: It stays on Trello: it has 31 MB, and this server takes files up to 25 MB.", "1 file by somebody who is not on that board stayed on Trello."]);
  assert.deepEqual(says({ stay: [{ why: "team_full", count: 40 }], strangers: 2 }), ["40 files wait on Trello: the team has no room for them.", "2 files by people who are not on that board stayed on Trello."]);
  // What is on its way stands last, and one that only waits is no matter of the page's, where one sentence says it for all.
  assert.deepEqual(says({ coming: 1, stay: [{ why: "too_many", count: 4 }] }), ["4 files stay on Trello: a work item takes up to 100 files.", "1 file is on its way from Trello."]);
  assert.equal(filesStay({ coming: 3, stay: [{ why: "team_full", count: 40 }] }, 25_000_000), "");
  const film = { why: "too_large", count: 1, files: [{ name: "film.mov", size: 31_000_000 }] };
  assert.equal(filesStay({ coming: 3, stay: [film, { why: "not_given", count: 1, files: [{ name: "a.txt", size: 3 }] }], strangers: 1 }, 25_000_000), "film.mov stays on Trello: it has 31 MB, and this server takes files up to 25 MB.\n1 file by somebody who is not on that board stayed on Trello.");
  assert.deepEqual(says({ stay: [{ why: "no_size", count: 2 }, { why: "no_changes", count: 1 }] }), ["2 files stay on Trello, which does not say how large they are.", "1 file stays on Trello: this work item was changed as often as one can be."]);
  for (const why of ["harmful", "too_many", "disk_full", "not_given", "never_given", "tomorrow"]) assert.ok(says({ stay: [{ why, count: 1, files: [{ name: "a", size: 1 }] }] })[0]!.length > 10);
});

test("the first look says what comes with the cards, and what of it stays", () => {
  const first = { files: 7, bytes: 465_000, cards: 5, room: 4_800_000_000, most: 25_000_000, comes: true };
  assert.equal(filesFirst(first, TRELLO), "7 files from its open cards, 465 KB together. They come after the cards.");
  assert.equal(filesFirst({ ...first, comes: false }, TRELLO), "7 files stay on Trello. You can let them come later, on the page Trello.");
  assert.equal(filesFirst({ ...first, files: 1230, bytes: 6_100_000_000 }, TRELLO), "1,230 files from its open cards, 6.1 GB together. There is room here for 4.8 GB of them: the cards that changed last come first, and the rest waits on Trello.");
  assert.equal(filesFirst({ ...first, files: 0, bytes: 0, cards: 0 }, TRELLO), undefined);
  const said = (...of: Parameters<typeof hangsSaid>) => hangsSaid(...of).map(({ what, then }) => `${what} ${then}`);
  const stay = [{ why: "too_large", count: 1, size: 31_000_000 }, { why: "stranger", count: 2, size: 10 }];
  assert.deepEqual(said({ files: { ...first, stay } }, TRELLO), ["1 file is too large. It has 31 MB, and this server takes files up to 25 MB. It stays on Trello.", "2 files by people who are not on the Trello board. They stay on Trello."]);
  assert.deepEqual(said({ files: { ...first, stay: [{ why: "too_many", count: 3, size: 10 }] } }, TRELLO), ["3 files on a card that has more than 100. A work item takes up to 100, so they stay on Trello."]);
  assert.deepEqual(said({ links: 1, files: { ...first, comes: false, stay } }, TRELLO), []);
  assert.deepEqual(said({}, TRELLO), []);
  assert.deepEqual(linksSaid({ links: 6, links_here: 4 }), { what: "6 links", then: "come as links. 4 of them lead to cards of this board, and open the work items here." });
  assert.deepEqual(linksSaid({ links: 1 }), { what: "1 link", then: "comes as a link." });
  assert.equal(linksSaid({}), undefined);
});

test("the most that a work item has of each is what the board's rules say", async () => {
  const rules = (file: string) => readFile(new URL(`../../crates/brigade-board/src/${file}`, import.meta.url), "utf8");
  assert.match(await rules("act/filing.rs"), new RegExp(`MAX_FILES: usize = ${FILES_ON_ONE};`));
  assert.match(await rules("elsewhere.rs"), new RegExp(`MAX_LINKS_ON_CARD: usize = ${LINKS_ON_ONE};`));
});

test("boards that have room alone and not together wait for an owner, and each says so", () => {
  const board = (id: string, more: Partial<FilesCome>): BoardFollowed => ({ id, name: id, is: "here", files: files({ is: "seen", bytes: 6e6, room: 9e6, begins: in_(24 * 60), ...more }) }) as BoardFollowed;
  const two = [board("Ferry app", { wanted: 6e6 }), board("Harbour site", { wanted: 6e6 })];
  const [line, ...more] = filesWait(two, NOW);
  assert.deepEqual([line!.isOver, line!.boards, more.length], [true, ["Ferry app", "Harbour site"], 0]);
  assert.equal(line!.says, "On 10 open cards at Trello, 12 MB together. There is room here for 9 MB. None comes until an owner says so.");
  const says = (of: number, others: string[]) => filesSaid({ ...two[0]!.files!, wanted: of }, {}, NOW, others).says.split(". ")[1];
  assert.equal(says(6e6, ["Harbour site", "Crew rota"]), "There is room here for 9 MB, and the files of your other boards on Trello need 6 MB of it");
  assert.equal(says(12e6, ["Harbour site"]), "There is room here for 9 MB, and the files of Harbour site need 12 MB");
  assert.deepEqual(othersBring([...two, board("Crew rota", { is: "no" }), { ...board("Old", {}), paused: { by: "p", since: in_(-1) } }], "Ferry app"), ["Harbour site"]);
  // One whose files are all here needs no room, whatever the others want.
  const here = { ...two[0]!.files!, here: 7, here_bytes: 6e6, wanted: 12e6 };
  assert.ok(!isOver(here) && filesSaid(here, {}, NOW).says.startsWith("7 files are here, 6 MB together."));
  // Of a third that an owner had come, the room is not free for these.
  assert.match(filesWait([board("Ferry app", { wanted: 7e6 })], NOW)[0]!.says, /There is room here for 2 MB\./);
  assert.ok(!filesWait([board("Ferry app", { wanted: 3e6 })], NOW)[0]!.isOver);
});

const JIRA = tellsOf({ tool: "jira" });
const space = { tool: "jira" } as const;

test("of a space of Jira the same is said in Jira’s words", () => {
  const jira = (more: Partial<FilesCome>, now: Partial<BoardFollowed> = {}) => filesSaid(files(more), { ...space, ...now }, NOW).says;
  assert.equal(jira({ is: "unsaid", here: 0, here_bytes: 0 }), "7 files on 5 open work items, 465 KB together. They come a day after an owner has seen this.");
  assert.equal(jira({ is: "no", files: 0, cards: 0, bytes: 0, here: 0, here_bytes: 0 }), "What is attached in Jira stays there.");
  assert.equal(jira({ is: "no", here: 0, here_bytes: 0 }), "7 files on 5 open work items stay in Jira, and so does what is attached there later.");
  assert.match(jira({ is: "yes", files: 0, cards: 0, bytes: 0, here: 0, here_bytes: 0 }), /^No open work item has a file now\. /);
  const line = (more: Partial<FilesCome>, others: Partial<BoardFollowed>[] = [{}]) => filesWait(others.map((one) => board(files({ here: 0, here_bytes: 0, ...more }), { ...space, ...one })), NOW)[0]!;
  assert.match(line({ is: "unsaid" }).says, /^On 5 open work items in Jira, 465 KB together\./);
  assert.match(line({ is: "unsaid", files: 12, room: 10 }).title, /^12 files on Ferry app are more than there is room for$/);
  assert.match(line({ is: "unsaid" }, [{}, { id: "c" }]).title, /^14 files come from 2 spaces in Jira tomorrow$/);
  const says = (at: Parameters<typeof filesAt>[0]) => filesAt(at, 0, 25_000_000, JIRA).map(({ says }) => says);
  assert.deepEqual(says({ coming: 2, stay: [{ why: "no_person", count: 2 }, { why: "for_some", count: 2 }, { why: "never_given", count: 1, files: [{ name: "a.txt", size: 3 }] }] }), [
    "2 files by programs and closed accounts stay in Jira.", "2 files that only some may read stay in Jira.", "Jira does not give it.", "2 files are on their way from Jira.",
  ]);
  assert.deepEqual(says({ stay: [{ why: "no_person", count: 1 }, { why: "for_some", count: 1 }, { why: "not_given", count: 1, files: [{ name: "a.txt", size: 3 }] }] }), [
    "1 file by a program or a closed account stays in Jira.", "1 file that only some may read stays in Jira.", "Jira did not give it. It is tried again within the hour.",
  ]);
  // The page says once how many they are, and not at each work item.
  assert.equal(filesStay({ stay: [{ why: "no_person", count: 1 }, { why: "for_some", count: 1 }] }, 25_000_000, JIRA), "");
  const many = (count: number) => hangsSaid({ files: { files: 1, bytes: 1, cards: 1, room: 9, most: 25_000_000, comes: true, stay: [{ why: "too_many", count, size: 1 }, { why: "for_some", count: 1, size: 0 }] } }, JIRA).map(({ what, then }) => `${what} ${then}`);
  assert.deepEqual(many(3), ["3 files on work items that have more than 100. There is room for 100 on each here, so they stay in Jira."]);
  assert.deepEqual(many(1), ["1 file on a work item that has more than 100. There is room for 100 on it here, so it stays in Jira."]);
});

test("the comments and the files that stay for one reason stand in one line", () => {
  const said = (...of: Parameters<typeof byNobody>) => Object.values(byNobody(...of)).join(" ");
  assert.equal(said(3, 2), "3 comments and 2 files by programs and closed accounts stay in Jira. A comment or a file comes here when it is by a person with an active account.");
  assert.equal(said(1, 1), "One comment and one file by programs and closed accounts stay in Jira. A comment or a file comes here when it is by a person with an active account.");
  assert.equal(said(0, 2), "2 files by programs and closed accounts stay in Jira. A file comes here when it is by a person with an active account.");
  assert.equal(said(0, 1), "One file by a program or a closed account stays in Jira. A file comes here when it is by a person with an active account.");
  const left = [{ why: "comments_for_some", board: "", count: 3 }] as const;
  const some = (files?: { noPerson: number; forSome: number }) => {
    const { what, then } = forSome([...left], { for_some: 1, hidden: 3 }, files)!;
    return `${what} ${then}`;
  };
  assert.equal(some({ noPerson: 0, forSome: 2 }), "3 comments, 2 files and up to 4 work items that only some may read stay in Jira. It can be fewer work items: for a while, Jira also counts those that were moved to another space. There can also be comments and files that Jira does not show to Brigade, and we cannot count those.");
  assert.equal(some(), "3 comments and up to 4 work items that only some may read stay in Jira. It can be fewer work items: for a while, Jira also counts those that were moved to another space. There can also be comments that Jira does not show to Brigade, and we cannot count those.");
  assert.deepEqual(staying([{ why: "no_person", count: 2 }, { why: "for_some", count: 1 }, { why: "no_person", count: 3 }, { why: "harmful", count: 9 }]), { noPerson: 5, forSome: 1 });
});
