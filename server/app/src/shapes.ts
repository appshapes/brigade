// What the app and its server say to each other: every request under `/app/api/` that this app makes.
//
// A request is a POST to `/app/api/<name>` with a JSON body, the header `Brigade-App: 1` and the page's own origin. Once `me`
// has said whose page it is, `Brigade-Account` has that account's `id`: the server refuses it when another account is signed in.
// Its answer is an `Envelope`. The app and its server are one release, so nothing here is frozen.
//
// The board is folded on the server (`server/crates/brigade-board`), and never here: what this file calls an `Item`, a
// `List` and an `Event` is that crate's, member for member. A member with a `?` is absent when it is empty.
//
// `examples/` has each request with its answer. `test/shapes.test.ts` holds them to these types, and the folded parts
// were made by the crate from the change files in `examples/files.json`.

/** The answer of every request. */
export type Envelope<Result> =
  | { ok: true; protocol_version: "1"; result: Result }
  | { ok: false; protocol_version: "1"; error: Refusal };

export type Code =
  | "invalid_input"
  | "unauthenticated"
  | "unauthorized"
  | "not_found"
  | "conflict"
  | "rate_limited"
  | "internal"
  | "unavailable";

/**
 * Why a request was not done. `message` is a sentence for the person, shown as it is: also for a code and a reason that
 * the app does not know, which are no fault of the app's.
 */
export interface Refusal {
  code: Code | Unknown;
  message: string;
  /** Whether the same request can succeed later. */
  retryable: boolean;
  retry_after_ms?: number;
  /** `reason` says which refusal it is, and `field` which member of the act it is about. */
  details?: { reason?: Reason | Unknown; field?: string; [name: string]: string | undefined };
}

/** Any other word. The app acts on the ones it knows. */
export type Unknown = string & {};

/** The reasons of an act's refusal, as `brigade work-item` and `brigade roadmap` name them. */
export type Reason =
  /** A title or a description is not what the browser had read. Nothing was written, and the app shows both texts. */
  | "text_changed"
  /** The board's lists or their order are not those the browser had. Nothing was written. */
  | "lists_changed"
  | "list_not_empty"
  /** Of `owner`: a team keeps one, and nobody becomes one before it is known who they are. */
  | "last_owner"
  | "not_known_yet"
  /** A gateway of the server is nobody to join, to part, to invite or to make an owner. */
  | "is_a_gateway"
  /** Of `bring`: the team follows another tool or another workspace, the board is being let go of, or the team follows as many as it can. */
  | "another_tool"
  | "another_workspace"
  | "leaving"
  | "too_many_boards"
  /** A feature in trial that is not on for whoever asks, or not any more. */
  | "not_on"
  /** A board at Trello that is not there for this team, or not any more. */
  | "not_seen"
  /** Of `take-back`: Brigade is not on the board there, the board is in another workspace, or the owner has to show that it is theirs. */
  | "not_there"
  | "elsewhere"
  | "not_shown"
  /** Of `write-back`: the server's key only reads there, or its account only looks at that board, or another team on it writes there. */
  | "key_only_reads"
  | "board_only_reads"
  | "another_team_writes"
  /** Of `new-work`, and of `files-come`: the board is not followed any more, or nothing that changes here goes to it. */
  | "not_followed"
  | "not_written"
  /** Of `who-is`: a board is on its way or being let go of, the team does not know them from there any more, or it has no room for a person more. */
  | "not_here"
  | "not_known"
  | "too_many_people"
  /** Of `bring-archived`: another number can come by now, or the board is paused or cut off. */
  | "other_number"
  | "not_read"
  /** What the server read of a board is gone: it is to be read again. */
  | "read_again"
  | "lists_changed"
  /** A link that lets nobody in: it let somebody in, it ran out or was taken back, or the server knows nothing of it any more. */
  | "link_used"
  | "link_over"
  | "link_ended"
  /** What a sign-in was for is not known any more: it took too long, or was begun in another browser. */
  | "begin_again"
  /** Neither of the work items it was to go beside is in the list any more. Nothing was written. */
  | "neighbours_gone"
  /** So many work items were put between those two that nothing more goes there. Nothing was written. */
  | "no_room"
  | "no_such_work_item"
  | "no_such_list"
  | "no_such_file"
  | "no_such_person"
  | "not_a_roadmap_item"
  /** Work that is put off or dropped goes out in no release. */
  | "not_on_the_lists"
  | "is_a_roadmap_item"
  | "has_a_card"
  | "no_such_board"
  | "roadmap_item_closed"
  /** It would wait on itself, directly or through others. */
  | "waits_on_itself"
  /** It would wait on somebody who is known from another tool alone and cannot read the board yet. */
  | "not_here_yet"
  /** It would wait on somebody, and for what is not said. */
  | "words_needed"
  | "empty"
  | "too_long"
  | "secret_shaped"
  | "too_many"
  /** The file is larger than the server takes. */
  | "too_large"
  /** Another file was sent under this name, or it did not arrive as it was sent. */
  | "another_file"
  | "not_as_sent"
  /** The team's files, or the server's disk, have no room for it. */
  | "team_full"
  | "disk_full"
  /** One account has sent as much in this hour as the server takes. */
  | "files_an_hour"
  | "duplicate"
  | "name_taken"
  | "board_full"
  | "no_such_project"
  | "no_such_requirement"
  | "no_such_release"
  | "invalid_value"
  /** Another requirement of the project has the label, or had it. */
  | "label_taken"
  | "label_form"
  | "name_form"
  | "too_many_links"
  /** It holds, and nobody said whether only its wording is another. */
  | "wording_or_demand"
  | "mark_form"
  | "since_ahead"
  | "no_such_mark"
  /** It counts for nothing already, or it is itself a taking back. */
  | "mark_gone"
  | "mark_taken_back"
  | "day_form"
  | "day_ahead"
  | "no_such_decision"
  | "not_a_question"
  /** Something settles the question that the person had not read. Nothing was written. */
  | "answered_already"
  /** The place has that question already, and it is open. */
  | "asked_already"
  /** Another decision took the place of what this one was to take. */
  | "decision_gone"
  | "is_a_question"
  /** Nothing is chosen and nothing is answered. */
  | "answer_needed"
  | "too_many_options"
  /** It names an answer that is none of what stands. */
  | "version"
  /** The person has starred as much as the side bar holds. */
  | "too_many_stars"
  /** The team has no board on this server yet. */
  | "no_board";

/** RFC 3339 in UTC, to the nanosecond at most. */
export type Time = string;
/** 16 characters of `0-9a-f`: what an address of the app carries, since a number can change. */
export type ItemId = string;
export type PersonId = string;
/** The key of a list. It never changes; the list's name can. */
export type ListKey = string;

// ---------------------------------------------------------------------------------------------------------------------
// The board
// ---------------------------------------------------------------------------------------------------------------------

export interface List {
  key: ListKey;
  name: string;
  /** Left out of the board unless it is asked for. */
  hidden?: true;
}

/** Somebody a work item can be assigned to: everyone of the board who is nobody else by now. */
export interface Person {
  id: PersonId;
  name: string;
  /** For one who was given that name: the label they go by, and who gave it, and when. */
  named?: { label?: string; by_id?: PersonId; at?: Time };
  /** The ids of those who turned out to be this person, so that an address with one of them still finds them. */
  former_ids?: PersonId[];
  /** No owner of the team has said who they are: they signed in while they waited for that. */
  waits?: true;
  /** Their address is not cut at its at sign: somebody else goes or went by what is before it. */
  whole?: true;
  /** When the board had them first, and the id they had then where they have another by now. */
  came?: Time;
  came_as?: PersonId;
  /** What they are in other tools, such as Trello. */
  elsewhere?: PersonElsewhere[];
  /** They are known from there alone, and cannot read the board yet: work can be theirs and a comment for them, and nothing is asked of them. */
  not_here?: true;
  /** What they do, as they or an owner of the team wrote it: 80 characters at most. */
  says?: string;
  gateway?: Gateway;
}
/** For one that is no person: a gateway of the server's own, which carries messages between people elsewhere and the team's sessions. It is among those who are `gone`. */
export interface Gateway {
  kind: "email" | "slack" | "msteams";
  /** What it is called, and what is said of it, where nobody said otherwise. */
  name: string;
  says: string;
  /** The server has it no more. */
  ended?: true;
}
/** Somebody as another tool knows them: their id there, and the name they sign in with. */
export interface PersonElsewhere {
  tool: string;
  id: string;
  name?: string;
  /** The name they are shown by there. */
  shown?: string;
}

/**
 * That something was written in another tool: which comment there it is, where it is one, and by whom, by their id there. It
 * then has no `by_id`, and its `by` ends with where it was written, as "Dana Reed, on Trello". It is anyone's word.
 */
export interface Theirs {
  tool: string;
  id?: string;
  by?: string;
  deleted?: true;
  /** It was there before the team followed the board there: no news to anybody. */
  old?: true;
  /** Why work that nobody touched there has ended here or is back; `what` of the change says it in words. */
  why?: "version" | "epic" | "days" | Unknown;
}
/** What the tool has a field of its own for: a text, or another work item there by its key and its link, with the words before it in `text`. */
export interface AddedLine {
  name: string;
  text?: string;
  key?: string;
  link?: string;
}
/** What a release is in another tool. `name`: its whole name there, where the one here is another. */
export interface ReleaseElsewhere {
  tool: string;
  connection?: string;
  id: string;
  is?: "version" | "epic";
  key?: string;
  name?: string;
  link?: string;
}
/** Where a work item comes from: a card there, and what is told of it. The team's server alone writes it. */
export interface Elsewhere {
  tool: string;
  connection?: string;
  id: string;
  number?: number;
  key?: string;
  link?: string;
  board_id?: string;
  board?: string;
  /** The list it is in there, which is not always the one it is in here. */
  list?: string;
  stands: "open" | "archived" | "deleted" | "moved" | "let go" | "done";
  /** Of one that stands as deleted and was not: the tool shows it to some people alone now, or it cannot be read any more. */
  gone?: "for some" | "unreadable";
  /** Those on the card, whoever it was assigned to when it came among them. */
  people?: { id?: string; name: string; person_id?: PersonId }[];
  /** How many files the card has there, and how many comments stayed there. */
  files?: number;
  comments_left?: number;
  /** The links on the card. `to` is the work item of a card that is here too. */
  links?: { name?: string; link: string; to?: Pick<Item, "id" | "number" | "title"> }[];
  /** What the card says that has no place in a work item, a title among it that is longer than one here can be. */
  added?: { title?: string; ticks?: { name?: string; items: { text: string; done?: true }[] }[]; due?: Time; complete?: true; lines?: AddedLine[] };
}

/**
 * What was said of an item last. `ended` is one that was closed and nobody said how: an older Brigade writes that.
 */
export type State = "open" | "later" | "done" | "dropped" | "ended";

/**
 * How an item stands: `lists` is work now. Beside what was said of it, this counts the list it is in and the roadmap
 * item it is under, so a change of a list or of a roadmap item can change it for many. `changes` has each of them, and
 * the answer of the act that did it has its own item alone.
 */
export type Stands = "lists" | "later" | "done" | "dropped" | "ended";

/**
 * One thing an item waits on: another item, a release, or a member and what for in a few words. `decision` is the version of
 * the one that left it waiting. With `question` nobody wrote the wait: the member is asked that open question, and has
 * answered it twice, apart, where it says `apart`. It goes with the answer, and an act that sends it changes nothing of it.
 */
export type Wait =
  | { item: ItemId; decision?: string }
  | { release: ReleaseId; decision?: string }
  | { member: string; member_id?: PersonId; for?: string; decision?: string; question?: string; apart?: true };

/** Where a decision stands, as `items/<id>`, `requirements/<id>` or `projects/<id>`, and the version that names it there. */
export interface DecisionRef {
  in: string;
  version: string;
}
export interface DecisionOption {
  text: string;
  /** Why it was put, or why it was chosen or turned down. */
  why?: string;
  chosen?: true;
  recommended?: true;
}
export interface AnsweredQuestion {
  in: string;
  version: string;
  /** Who asked. */
  to: PersonId;
  at: Time;
  by: string;
  by_id?: PersonId;
  /** On one line, and cut where they are long. */
  words: string;
  /** A session of theirs decided it, and no person said it. */
  by_session?: true;
}

/** A question, what became of it, or a decision that nobody had asked for on the board. */
export interface Decision {
  version: string;
  kind: "question" | "answer" | "decision" | "withdrawn" | "ended" | "taken_back";
  question?: string;
  options?: DecisionOption[];
  /** Whom the question asks, the day an answer is needed by, and the id of the ask that went to them. */
  of?: string;
  of_id?: PersonId;
  by?: string;
  ask?: string;
  /** The version that an answer, a withdrawal, an end or a taking back is of. */
  to?: string;
  answer?: string;
  /** Who said it, or that a session decided it. */
  given_by?: string;
  given_by_id?: PersonId;
  by_session?: true;
  given?: string;
  links?: string[];
  /** What was waited on once it was decided. Absent when nobody said. */
  next?: Wait[];
  replaces?: DecisionRef[];
  how?: "default" | "not_needed" | Unknown;
  why?: string;
  /** What it reads as now, `settled` what settles a question, and `replaced_by` what took the place of a decision. */
  reads?: "open" | "answered" | "apart" | "stands" | "settled" | "replaced" | "withdrawn" | "ended" | "taken_back" | Unknown;
  settled?: DecisionRef[];
  replaced_by?: DecisionRef[];
  /** What this one was decided apart from, and is not alike. */
  apart?: DecisionRef[];
}
/** A decision, or a question, as one line of a page has it: what was asked, what came of it, whose word that is and of which day. */
export interface DecisionLine extends DecisionRef, Pick<Decision, "kind" | "question" | "of" | "of_id" | "answer" | "given_by" | "given_by_id" | "by_session" | "given" | "how" | "reads"> {
  /** The options that were chosen. */
  chosen?: string[];
  /** What a taking back took back: a question asks again, unless that was an answer or a decision. */
  took?: Decision["kind"];
  /** When it was written, which is the day it was given where `given` names none. */
  at: Time;
}
/** A question that waits for its answer. */
export interface OpenQuestion extends DecisionRef {
  question: string;
  of?: string;
  of_id?: PersonId;
  /** The day an answer is needed by. */
  needed_by?: string;
  apart?: true;
  at: Time;
  by?: string;
  by_id?: PersonId;
  session?: string;
}

/** A work item or a roadmap item without its texts: an `Item`, but for what `ItemWhole` adds, and `comments` counted. */
export interface Item {
  id: ItemId;
  number: number;
  /** The numbers it had before, oldest first. */
  former_numbers?: number[];
  /** The keys that the other tool called it by before the one it has there, where it was moved. */
  former_keys?: string[];
  /** The number of its card in another tool, where it has another here. */
  number_there?: number;
  /** What the board in another tool is called that its card is on, or was on when that board was let go of. */
  board_there?: string;
  /** What people call it by in another tool, where that is more than a number. It stands wherever its number would. */
  key?: string;
  /** The tool where its card stands open and is marked as complete, which ends nothing here. */
  complete_on?: string;
  title: string;
  /** The key of its list, which the board may no longer have. */
  list: ListKey;
  /**
   * Where it stands in its list. A list is in the order of these texts by plain comparison, `<` or a `sort()` with no
   * function, and never by `localeCompare`. No two work items have the same one, and nothing else is to be read in it.
   */
  place: string;
  /** The name of the person, or a label that is no one person's. Absent for nobody. */
  assignee?: string;
  assignee_id?: PersonId;
  /** The people a label alone may stand for: a filter by one of them finds it. */
  assignee_may_be?: PersonId[];
  tags: string[];
  /** The mark as it was put on last. It counts on work and on what is put off, and stays unseen on what is over. */
  urgent?: true;
  state: State;
  stands: Stands;
  /** As its last change wrote it: one on an item that stands as `done` is over, and what ended waits on nothing. */
  waits_on?: Wait[];
  kind?: "roadmap";
  /**
   * Where a roadmap item that has not ended is on the roadmap, which the work under it says and nobody writes: `settle` when
   * nothing of its work is left on the lists, so that somebody has to say whether it ended; `now` with work in progress;
   * `later` when it is put off. A roadmap item is in no list: `list` is then empty.
   */
  part?: "settle" | "now" | "next" | "later";
  /** The id its last change wrote. It is under a roadmap item when the board has that item as one. */
  roadmap?: ItemId;
  created_at: Time;
  updated_at: Time;
  /** It came with a board of another tool, and nothing has happened with it since: it is no news to anybody. */
  as_it_came?: true;
  /** How many files it has. */
  files?: number;
  comments: number;
  /** How many of them each person wrote, their sessions' too. Absent when nobody known wrote one. */
  commented?: Record<PersonId, number>;
  /** How many of them are no news to anybody, because they came with the board that they are from. */
  old_comments?: number;
  /** The project it is said to be of, and the one it is in: that, or its roadmap item's. */
  project?: ProjectId;
  in_project?: ProjectId;
  serves?: RequirementId[];
  breaks?: RequirementId[];
  releases?: ReleaseId[];
  /** How it is in each release that it names. The text is empty for one that was dropped. */
  in_releases?: Record<ReleaseId, InRelease | "">;
  /** The releases that carried it and that it does not name: it went out with its roadmap item, or lost their names. */
  carried_by?: ReleaseId[];
  /**
   * The releases that it is in because its roadmap item is, while it names none of its own that counts, and how: `planned`
   * for one still to come, and `unsaid` for one that came out while nobody said whether it was in it.
   */
  with_roadmap?: Record<ReleaseId, "planned" | "unsaid">;
  /** It is done, and out in every release it was to go out in: the lists leave it out, as they do what ended. */
  shipped?: true;
  /** Who wrote the last of them with their own hand. Absent when a session wrote it. */
  answered_by?: PersonId;
  /** The comments that are for somebody and that they have not answered, by whom each is for, the oldest first. */
  notes?: Record<PersonId, NoteWaiting[]>;
  /** What somebody else gave people with it, by the person, while it is on the lists: it was assigned to them, or made to wait on them. */
  given?: Record<PersonId, Given[]>;
}

/** The change that gave a person something, when it was, and whose: `waits` when it waits on them, and `for` what. */
export interface Given extends NoteWaiting {
  waits?: true;
  for?: string;
}

/** One comment that is for somebody: its version, when it was written, and who wrote it, where the board knows them. */
export interface NoteWaiting {
  version: string;
  at: Time;
  by_id?: PersonId;
}

export interface Comment {
  at: Time;
  by?: string;
  by_id?: PersonId;
  /** The name of the session it was written in; a change made in the app has none. */
  session?: string;
  /** Empty for a decision, which says itself in `decision`. */
  text: string;
  decision?: Decision;
  /** Whom it is for, and with that its version. The id is absent for a label that is no one person's. */
  for?: string;
  for_id?: PersonId;
  version?: string;
  /** Whom it is for has answered it, by their own hand or in a session that says so. */
  answered?: true;
  /** The versions of the comments for its member that it answers. */
  answers?: string[];
  /** Of one that was written in another tool. `deleted`: it was deleted there, and its text is empty. */
  theirs?: Theirs;
  /** When it was changed there last, or deleted. */
  changed_at?: Time;
}

/** 16 characters of `0-9a-f`. The file itself is at `/app/file/<id>?team_ref=<team>`, and its small version there with `&small=1`. */
export type FileId = string;
/** A file of a work item, and who added it. What it says of itself the server read from the bytes, but for its name. */
export interface BoardFile {
  id: FileId;
  name: string;
  size: number;
  /** One of the four pictures that a browser shows, or `text/plain` for a text that opens in place; absent for the rest. */
  kind?: string;
  print: string;
  /** A picture's sides, as it is shown. */
  wide?: number;
  high?: number;
  /** The server has a small version of the picture too. */
  small?: true;
  /** Its id in the tool that it came from. */
  there?: string;
  /** The id that it has on its card in another tool, of one that was put there from here. */
  went?: string;
  at: Time;
  by?: string;
  by_id?: PersonId;
  session?: string;
  theirs?: Theirs;
  /** When it was removed. Its bytes are there for 30 days more. */
  gone_at?: Time;
  /** It is gone in the tool that it came from, or only some may read it there: nobody can put it back here, and its bytes are gone. */
  for_good?: true;
  /** The page's own, of one that was added in it: the server has not said yet that it is on the work item. */
  is_coming?: true;
  /** The work item names it and the server has none of its bytes: the team came from another server, and its files are not all here yet. */
  is_away?: true;
}

/** One change, said in the fold's own words. */
export interface Event {
  at: Time;
  by?: string;
  by_id?: PersonId;
  session?: string;
  what: string;
  /** The decision that the change says it follows from. */
  decided?: DecisionRef;
  theirs?: Theirs;
  /** The files that it added, removed or put back. */
  files?: FileId[];
}

/** One version of a title or a description, and who wrote it. An empty text is one that was removed. */
export interface TextVersion {
  version: string;
  at: Time;
  by?: string;
  by_id?: PersonId;
  session?: string;
  theirs?: Theirs;
  text: string;
}
/** Who wrote a version, without its words. */
export type Writer = Pick<TextVersion, "at" | "by" | "by_id" | "session" | "theirs">;
/**
 * Of what has texts, by their fields: `written` is who wrote the shown version of each that others stand beside, and `had` how many
 * versions each has had, where that is more than one.
 */
export interface Texts {
  written?: Record<string, Writer>;
  had?: Record<string, number>;
}

/** One work item whole, as `brigade work-item show --json` has it, and since when it is in its list, for one that is in progress. */
export interface ItemWhole extends Omit<Item, "files" | "comments" | "commented" | "old_comments" | "as_it_came" | "answered_by" | "notes" | "given">, Texts {
  description?: string;
  /** The versions of the title and the description that are shown. The stand-in server names none. */
  title_version?: string;
  description_version?: string;
  /** What was written at the same time as the one shown, the latest first, and settled by nobody: at most eight. */
  title_beside?: TextVersion[];
  description_beside?: TextVersion[];
  /** The name of its list; absent for a list the board no longer has. */
  list_name?: string;
  in_progress_since?: Time;
  created_by?: string;
  created_by_id?: PersonId;
  created_theirs?: Theirs;
  elsewhere?: Elsewhere;
  /** What somebody said last of whether it goes on a board there too: the board, or that it stays here, where there is none in it. */
  goes_to?: { board?: string; board_id?: string };
  /** When that was said; absent for a word that was said in this tab a moment ago. */
  goes_to_at?: Time;
  /** Those it has, in the order they were added, and those that were removed, the last one first. */
  files?: BoardFile[];
  files_gone?: BoardFile[];
  comments: Comment[];
  history: Event[];
}

/** How an item is in a release: to go out in it, out with it, out without it, out while nobody said which, or out with it before it was opened again. */
export type InRelease = "planned" | "carried" | "without" | "unsaid" | "earlier";

// A project and its PRD

export type ProjectId = string;
export type RequirementId = string;
export type ReleaseId = string;

/** A project in the frame of the board, with how many of its requirements read as what. */
export interface ProjectRow {
  id: ProjectId;
  name: string;
  /** What each is called, those that were dropped too: an item and a wait name them by id. */
  releases?: ReleaseName[];
  requirements: number;
  holds: number;
  in_part: number;
  does_not_hold: number;
  /** Of those that do not hold, how many did before. Absent for none. */
  no_longer?: number;
  unsaid: number;
  /** Of the `unsaid`, how many were said to hold with a release that is still to come. Absent for none. */
  awaits?: number;
  in_doubt: number;
  /** The position of the last change after which its page may read differently: a page that was read before that is read again. */
  changed: number;
}

/** A text with who else's version still stands beside the one that is shown. */
export interface ProjectText {
  text: string;
  /** Absent for a text that nobody ever wrote. */
  version?: string;
  beside?: TextVersion[];
}

/** A work item or a roadmap item, as much of it as a requirement or a release says. */
export interface Work {
  id: ItemId;
  number: number;
  key?: string;
  title: string;
  stands: Stands | ListKey;
  assignee?: string;
  waits_on?: Wait[];
  /** When it was done, on work that serves a requirement of which nobody has said whether it holds. */
  done_at?: Time;
}

/** An answer that a mark is still so. The server gives its `version`, which the page does not know of one it has just sent. */
export interface Still {
  version?: string;
  at: Time;
  by: string;
  by_id?: PersonId;
  session?: string;
}

/** From when a mark is true: some releases, a day, or since before the board kept it. */
export type Since = { releases: ReleaseId[] } | { date: string } | { before: true };

export interface Mark {
  version: string;
  is: "holds" | "in_part" | "does_not_hold" | "dropped";
  does?: string;
  does_not?: string;
  /** Absent when it is true from the moment it was said. */
  since?: Since;
  /** It was so when it was said, and not said of a release or a day to come. */
  confirmed?: boolean;
  /** The version of the mark that this one says was wrong, and whether another says so of this one. */
  corrects?: string;
  corrected?: boolean;
  at: Time;
  by: string;
  by_id?: PersonId;
  session?: string;
}

/** How the board reads a requirement today, whatever was said of it for later. */
export type Reads = "holds" | "in_part" | "not_yet" | "no_longer" | "dropped" | "replaced" | "unsaid";

export interface Cause {
  cause: "demand" | "ended" | "put_off" | "dropped" | "opened_again" | "slipped" | "breaks" | "released" | "release_dropped" | "unlinked" | Unknown;
  at: Time;
  by: string;
  by_id?: PersonId;
  session?: string;
  item?: Work;
  release?: ReleaseId;
}

export interface Requirement extends Texts {
  id: RequirementId;
  project: ProjectId;
  label: string;
  former_labels?: string[];
  heading?: string;
  /** Compared as a text: what comes first has the smaller one. */
  place: string;
  title: ProjectText;
  text: ProjectText;
  reads: Reads;
  mark?: Mark;
  /** The last answer that this mark is still so. */
  same?: Still;
  /** What was said for a release that nobody has confirmed. */
  coming?: Mark[];
  doubt?: { since: Time; after: Cause[] };
  replaces?: RequirementId;
  /** Those too that will replace it once they hold: `reads` is `replaced` when one does. */
  replaced_by?: RequirementId[];
  served_by?: Work[];
  broken_by?: Work[];
  comments: number;
  /** What was decided on it, the questions there among them, and then what its demand and its mark say they follow from. */
  decisions?: DecisionLine[];
  /** The work that serves it on which something was decided that stands, and how many times. A question that waits is none. */
  decided_in?: { item: ItemId; count: number }[];
}

export interface ReleaseName {
  id: ReleaseId;
  /** What of the project it is a release of, where that has several. */
  line?: string;
  name: string;
  /** A day or a time. One without is not out. */
  published?: string;
  dropped?: boolean;
  /** That it is an epic of another tool: those have no order, and none of them is the next. */
  epic?: true;
  /** That it is not out after all, in the board's answer alone: when that was said and by whom, what it had carried, and the work `with_it` that changed by this alone, then and since. */
  taken_back?: Pick<Changed, "at" | "by_id" | "session" | "theirs"> & { by?: string; had_carried?: ItemId[]; with_it?: ItemId[] };
  /** That it came out in another tool, there too: how many work items went out with it and how many were to and did not, and those `with_it` that changed by this alone. */
  came_out?: Pick<Changed, "at" | "by_id" | "session" | "theirs"> & { by?: string; went: number; left: number; with_it?: ItemId[] };
}

export interface Release extends ReleaseName {
  carried?: Work[];
  /** What it had carried, of one that is not out after all. */
  had_carried?: ItemId[];
  without?: Work[];
  unsaid?: Work[];
  /** Those of the ones it carried that were opened again since. */
  again?: Work[];
  planned?: Work[];
  /** The roadmap items of what is to go out in it, or of what it carried once it is out, in their order. */
  roadmap?: ReleaseGoal[];
  /** What they say is asked for with `release`. */
  has_notes?: true;
  elsewhere?: ReleaseElsewhere;
}

/** A roadmap item as a release has it, with its work items there, and how much more of its work is still to go out and is not in this release. */
export interface ReleaseGoal {
  id: ItemId;
  number: number;
  title: string;
  work?: ItemId[];
  more?: number;
  /** Of how much of its work nobody has said whether it was in this release. */
  unsaid?: number;
}

export interface Project extends Texts {
  id: ProjectId;
  name: string;
  dropped?: boolean;
  text?: ProjectText;
  out_of_scope?: ProjectText;
  requirements: Requirement[];
  releases: Release[];
  comments: Comment[];
  history: Event[];
  created_at?: Time;
  created_by?: string;
  created_by_id?: PersonId;
  updated_at?: Time;
}

/** `project`: a project whole, which is its PRD. `not_found`, `no_such_project`, for one the board does not have. */
export interface ProjectAsk {
  team_ref: string;
  id: ProjectId;
}
export interface ProjectAnswer {
  position: number;
  limits: ProjectLimits;
  project: Project;
}
/** The most characters of each text, and the most requirements that one work item serves or breaks. */
export type ProjectLimits = Record<"name" | "text" | "out_of_scope" | "label" | "heading" | "title" | "requirement_text" | "comment" | "links" | "mark" | "release" | "releases", number>;

/** `project-since`: what changed for a project from a day on, which begins in UTC. */
export interface ProjectSinceAsk {
  team_ref: string;
  id: ProjectId;
  /** As 2026-12-24. */
  since: string;
}
export interface ProjectSinceAnswer {
  position: number;
  /** The latest first. */
  changed: Changed[];
  /** How many there are before these, when that is any. */
  more?: number;
  /** The work of the project that was finished, dropped or put off since and is so still, the latest first, with a limit of its own. */
  finished: Finished[];
  finished_more?: number;
}
/** `written`: what was written on work items and roadmap items from a moment on and before another, at most a day. For whom the timeline is on alone. */
export interface WrittenAsk {
  team_ref: string;
  from: Time;
  until: Time;
}
export interface WrittenAnswer {
  position: number;
  /** The oldest first. */
  written: Written[];
  /** How many there are before these, when that is any. */
  more?: number;
}
/** One entry of a history, and which one's. A change that brought a comment says that it `commented`. */
export interface Written extends Omit<Event, "decided"> {
  item: ItemId;
}
/** One work item that nobody has to do now, whose `stands` says why, and the roadmap item it is under. By whoever said so. */
export interface Finished {
  item: Work;
  under?: Work;
  at: Time;
  by: string;
  by_id?: PersonId;
  session?: string;
}
/** One thing that changed, and what it is about: a requirement, a work item or a release, or two of them. */
export interface Changed {
  what: "marked" | "demanded" | "ended" | "put_off" | "slipped" | "published" | "not_out" | "broken" | "in_doubt" | "decided" | "commented" | "project" | Unknown;
  requirement?: RequirementId;
  /** The kind of what was `decided`, whose version is in `decision`. What a mark says, that it is still so, or that an answer was `taken_back`; `new` where the requirement was made then; what put one in doubt that is so still. Of the `project` itself: `new`, `renamed`, `text`, `out_of_scope`, `dropped` or `taken_back`. */
  is?: Mark["is"] | "same" | "taken_back" | "new" | "renamed" | "text" | "out_of_scope" | Cause["cause"] | Decision["kind"];
  decision?: string;
  /** The decision that a mark, a demand or a change of the project says it follows from. */
  decided?: DecisionRef;
  /** What `decision` or `decided` names, where the board has it still. */
  line?: DecisionLine;
  item?: Work;
  release?: ReleaseId;
  at: Time;
  /** Empty for what another tool does not say who did. */
  by: string;
  by_id?: PersonId;
  session?: string;
  /** That it was done in another tool. */
  theirs?: Theirs;
}

/** `requirement`: one of them with its comments and its history. */
export interface RequirementAsk {
  team_ref: string;
  id: RequirementId;
}
export interface RequirementAnswer {
  position: number;
  requirement: RequirementWhole;
}

/** `release`: the notes of one release, which its project's page only says that it has. */
export interface ReleaseAsk {
  team_ref: string;
  id: ReleaseId;
}
export interface ReleaseAnswer {
  position: number;
  release: { id: ReleaseId; notes: ProjectText };
}

export interface RequirementWhole extends Omit<Requirement, "comments"> {
  comments: Comment[];
  history: Event[];
  created_at: Time;
  updated_at: Time;
}

/** What of a board is no work item's. */
export interface Frame {
  /** All of them in order, the hidden ones too. */
  lists: List[];
  /** The lists it once had. A work item still in one is shown under its name, and naming it in `lists` brings it back. */
  past_lists: List[];
  /** The list for finished work: what is open in it stands as `done`. A board can have none. */
  finished_list: ListKey | null;
  /** The roadmap items that have not ended, in order, those that are put off among them. */
  roadmap: ItemId[];
  people: Person[];
  /** Those that are not dropped, by name. Absent on a board on which nobody ever made one. */
  projects?: ProjectRow[];
  /** The questions that wait for an answer, the oldest first. Absent on a board that never had one. */
  asked?: OpenQuestion[];
  /** The answers to what somebody asked in the app, with whoever asked: each stands on their Home until they opened it. */
  replies?: AnsweredQuestion[];
}

/**
 * Where a board stood when it was read.
 *
 * `position` is how many changes the server has of the board, every change that can make it read differently counted. So
 * of two answers with one work item the one with the higher position is the newer, in whatever order they arrive.
 */
export interface Stand {
  position: number;
  /** What `changes` goes on from: the board's cursor, the one that a member's `/v1/board/changes` has too. It is opaque. */
  cursor: string;
}

/** What a session of a member's says of its work. A gateway's is nobody's, and is not told of. */
export interface Saying {
  /** The label of the member, and the person of the board where that is one. */
  by: string;
  by_id?: PersonId;
  /** Empty when it says nothing. */
  text: string;
  /** Since when it says so; absent when the server does not know. */
  at?: Time;
  /** The open work items that it names by number, in its order. */
  on: ItemId[];
  /** It begins with the number of the first of them. */
  first?: true;
  /** It names more than three of them. */
  many?: true;
}
/**
 * What all of them say now. They are on the team's roster and not on the board, so they change with no change of its `position`:
 * `name` is another whenever a sentence is, or who is `gone`, which is told beside them.
 */
export interface Sessions {
  name: string;
  say: Saying[];
}

/** The most characters a text may have, and the most of each: `brigade-board`'s own numbers. */
export interface Limits {
  title: number;
  description: number;
  comment: number;
  lists: number;
  list_name: number;
  tags: number;
  tag: number;
  /** Open roadmap items. */
  roadmap: number;
  /** What an item waits on, and the characters of what it waits for from a member. */
  waits: number;
  wait: number;
  /** A question and an answer; the options of one, and of each its text and why; its links. */
  decision: number;
  options: number;
  option: number;
  links: number;
  link: number;
}

/**
 * `file`: a piece of a file, of 512 KB at most. Each can be sent again, and one with no bytes asks how far the file is. A file that is
 * there is on no work item yet: an act names it. `small`: it is the small version of the picture that goes up under the same name.
 */
export interface FileAsk {
  team_ref: string;
  /** A UUID that the browser gives the file. */
  upload: string;
  size: number;
  /** `sha256:` and 64 hexadecimal digits. */
  print: string;
  /** Where the piece begins. */
  at: number;
  /** In base64. */
  bytes: string;
  small?: true;
}
export interface FileAnswer {
  /** How many bytes the server has. */
  here: number;
  /** What it is, once all of it is there. */
  file?: Omit<BoardFile, "at" | "name" | "is_coming">;
}

/** `board`: all of a team's board but the texts. */
export interface BoardAsk {
  team_ref: string;
}
export interface BoardAnswer extends Stand, Frame {
  team_ref: string;
  team_name: string;
  /** Which person of the board the reader is. */
  you: PersonId;
  /** Which build of the app this server has. The page has its own in its `<meta>`, and loads itself anew when they differ. */
  app: string;
  /** Which version of Brigade this server is. */
  version: string;
  limits: Limits;
  sessions: Sessions;
  /** Of `people`, those who could read the board and can no more. What is put to them reaches nobody. */
  gone: PersonId[];
  /** Every work item and roadmap item, the closed ones too, by number. */
  items: Item[];
}

/** `item`: one work item whole. */
export interface ItemAsk {
  team_ref: string;
  id: ItemId;
}
export interface ItemAnswer {
  position: number;
  item: ItemWhole;
}

/** `changes`: what changed after a cursor. It waits up to `wait_seconds` (0 to 30) while nothing has. */
export interface ChangesAsk {
  team_ref: string;
  after: string;
  /** The `name` of what sessions say that the app has: what they say from then on is a change too, and so is who is gone. */
  sessions?: string;
  wait_seconds: number;
}
export type ChangesAnswer = Changes | Reset;
/** A member of `Frame` is here, whole, when it changed. */
export interface Changes extends Stand, Partial<Frame> {
  /** Whole, when they were asked for and may say something else. */
  sessions?: Sessions;
  /** Whole, whenever `sessions` is here. */
  gone?: PersonId[];
  /** As in `BoardAnswer`. */
  you: PersonId;
  app: string;
  version: string;
  /**
   * Every work item with a change, folded, and every other whose `Item` reads differently for it, as when a person has
   * another name. One is here too when only its texts changed. So the app reads an open work item again when it is here,
   * and when `lists` or `people` are, because their names stand in its history.
   */
  items: Item[];
}
/**
 * The server cannot go on from this cursor: it is not one of this board, as after the server's disk was put back; or the
 * server has begun to read the board since, and who the people are has changed between. The app asks for the `board` again.
 */
export interface Reset {
  reset: true;
}

/**
 * `search`: every word, letter case aside, somewhere in the title, the description or the comments of one work item, or in the
 * label, one it had before, the title, the text or the comments of one requirement, for which the name of its project counts too. Titles come
 * first, then descriptions, then comments; within each the last changed first. Before them all stand the requirements whose
 * label is one of the words, or was: the more of the others its project's name has the sooner, and else in the order of the projects, the dropped ones last.
 */
export interface SearchAsk {
  team_ref: string;
  query: string;
}
export interface SearchAnswer {
  /** At most 50 work items and 50 requirements. */
  found: Found[];
  /** There are more work items. */
  more?: true;
  more_requirements?: true;
}
export interface Found {
  id: ItemId | RequirementId;
  in: "title" | "description" | "comment";
  /** One line of the text around the first word found: what is before it, the word as it is written, what is after. */
  excerpt: [before: string, word: string, after: string];
  /** What it is where it is a requirement, whose project the app may not have read. */
  requirement?: FoundRequirement;
}
export interface FoundRequirement {
  project: ProjectId;
  label: string;
  title: string;
  reads: Reads;
  /** It was said to hold with a release that is still to come, and nobody has said how it is today. */
  awaits?: true;
  /** The name of its project where that is dropped: the frame has the names of the others. */
  dropped_project?: string;
}

// ---------------------------------------------------------------------------------------------------------------------
// The acts
// ---------------------------------------------------------------------------------------------------------------------

/** Whom a work item is assigned to: a person, a label that is no one person's (which only an undo writes), or nobody. */
export type Assignee = { person_id: PersonId } | { label: string } | null;

/**
 * A new text and the one the browser had read. When the board has another by now, the act is refused `text_changed`. The
 * server cleans `was` as it cleans a text it stores before it holds the two against each other: the browser may have what
 * was typed, and not yet what the board made of it.
 */
export interface NewText {
  was: string;
  is: string;
  /**
   * It settles which of several stands: every version that its writer had before them, the shown one too. The act is refused
   * `text_changed` when another one stands by now, and `was` is not looked at.
   */
  settles?: string[];
}

/**
 * Where a work item goes in a list: directly after the one or, when that is not in the list any more, directly before the
 * other; an end of the list; or back to a `place` it had. A roadmap item has none: the act is refused
 * `is_a_roadmap_item`, since its order is the roadmap's.
 */
export type Spot = { after?: ItemId; before?: ItemId } | "top" | "bottom" | { back: string };

/** One change, named as the commands name it. */
/** A file that goes on a work item. The server knows what it is, and takes the name alone. */
export interface NewFile {
  id: FileId;
  name: string;
}

export type Act =
  /** Without `list`, the first that is not hidden. */
  | {
      do: "add";
      title: string;
      description?: string;
      list?: ListKey;
      assignee?: Assignee;
      tags?: string[];
      kind?: "roadmap";
      roadmap?: ItemId;
      /** The board of another tool that it goes on too, or none. Without it the team's switch for new work says so. */
      onto?: NamedThere | null;
    }
  /** The board of another tool that it goes on too, or none. One that has its card already is refused `has_a_card`. */
  /** `unclear`: when a card was asked for of which nobody knows whether it is there, by whoever read that and has one made all the same. */
  | { do: "onto"; id: ItemId; board: NamedThere | null; unclear?: Time }
  /** Both texts are written, or neither. */
  | { do: "edit"; id: ItemId; title?: NewText; description?: NewText }
  /**
   * To a list, which can be the one it is in. Without `place` it stands by its number there, or where it stood when it
   * was in that list before.
   */
  | { do: "move"; id: ItemId; list: ListKey; place?: Spot }
  | { do: "assign"; id: ItemId; to: Assignee }
  /** On the tags it has by then: one to add that is there and one to remove that is not change nothing. */
  | { do: "tag"; id: ItemId; add: string[]; remove: string[] }
  /** Marked as urgent, or no longer. A roadmap item takes no mark: `is_a_roadmap_item`. */
  | { do: "urgent"; id: ItemId; is: boolean }
  /** `for`: whose Home it stands on, until they put it away or answer. */
  /** `answers`: the comments for its writer that the page showed them, by their versions. One it had not yet still waits. */
  | { do: "comment"; id: ItemId; text: string; for?: PersonId; answers?: string[]; files?: NewFile[] }
  /** Files that are on the server already are added, removed or put back. What is so already changes nothing. */
  | { do: "files"; id: ItemId; add?: NewFile[]; remove?: FileId[]; back?: FileId[] }
  /** How it is said to stand: work, put off, or ended and how. */
  | { do: "state"; id: ItemId; is: Exclude<State, "ended"> }
  /**
   * Everything it waits on, the whole of it each time, and nothing for none. A member is somebody of the board, by the id or
   * by a label, with what it waits for from them; one that is there already needs no words.
   */
  | { do: "waits"; id: ItemId; on: Wait[] }
  /** Under a roadmap item, or under none. */
  | { do: "put"; id: ItemId; roadmap: ItemId | null }
  /** The releases it is to go out in. Whoever drops it or puts it off takes it out of those that are still to come. */
  | { do: "releases"; id: ItemId; add: ReleaseId[]; remove: ReleaseId[] }
  /** The open roadmap items in order; one that is left out follows. */
  | { do: "order"; roadmap: ItemId[] }
  /**
   * The board's lists in order, each by the key or the name of one it has or had, or a new name. `was` has the keys of
   * those the browser had, in order: when the board has others by now, the act is refused `lists_changed`. `drop` has the
   * keys of those the person said may go though open work items, or roadmap items from before, are in them; without it the act is refused `list_not_empty`.
   */
  | { do: "lists"; was: ListKey[]; lists: string[]; drop?: ListKey[] }
  | { do: "rename-list"; list: ListKey; name: string }
  | { do: "hide-list"; list: ListKey }
  | { do: "unhide-list"; list: ListKey }
  | ProjectAct
  | DecisionAct;

/** What an answer and a decision share. Something is chosen, or answered in words, or both. */
export interface Decides {
  options?: DecisionOption[];
  answer?: string;
  /** The day it was decided, when that is not the day it is written. */
  given?: string;
  links?: string[];
  /** What is waited on now: empty for nothing, and left out when nobody said. */
  next?: Wait[];
}

/** What is done to a decision. `in` is what it stands on, as a `DecisionRef` has it. Whoever is signed in is the one who decides. */
export type DecisionAct =
  /** A question, or with an answer or a chosen option a decision that nobody had asked for on the board. */
  | ({ do: "add-decision"; in: string; question: string; of?: Assignee; by?: string; replaces?: DecisionRef[] } & Decides)
  /** `over` is what the person had read that settles it: an answer takes the place of nothing else. */
  | ({ do: "answer-decision"; in: string; version: string; over?: string[] } & Decides)
  | { do: "withdraw-decision"; in: string; version: string; why: string }
  /** What was written in error counts for nothing, and what it had settled is asked again. */
  | { do: "take-back-decision"; in: string; version: string };

/** Where a requirement goes among those of its project. */
export type RequirementSpot = "top" | "bottom" | { after?: RequirementId; before?: RequirementId };

/** What is done to a project and its requirements. */
export type ProjectAct =
  | { do: "add-project"; name: string }
  /** `was` is the name the browser had read. When the project has another by now, the act is refused `text_changed`. */
  | { do: "rename-project"; id: ProjectId; name: string; was?: string }
  | { do: "edit-project"; id: ProjectId; text?: NewText; out_of_scope?: NewText }
  | { do: "drop-project"; id: ProjectId; dropped: boolean }
  | { do: "comment-project"; id: ProjectId; text: string }
  /** Without `label`, the next one of the project's own. */
  | { do: "add-requirement"; project: ProjectId; title: string; text?: string; label?: string; heading?: string }
  /**
   * Of one that holds, or holds in part, it says whether only its `wording` is another or what it asks for, its `demand`: then
   * the one that is answered is a new one, which replaces it.
   */
  | { do: "edit-requirement"; id: RequirementId; title?: NewText; text?: NewText; wording?: true; demand?: true }
  /** How true it is. `does` and `does_not` go with `in_part`. Without `since`, from now on; `corrects` names a mark that was wrong. */
  | { do: "mark-requirement"; id: RequirementId; is: Mark["is"]; does?: string; does_not?: string; since?: Since; corrects?: string }
  /** What was said last of it is still so. */
  | { do: "same-requirement"; id: RequirementId }
  /** The mark of that version, or the answer that one is still so, was given in error, and counts for nothing. */
  | { do: "take-back-mark"; id: RequirementId; version: string }
  | { do: "place-requirement"; id: RequirementId; place?: RequirementSpot; heading?: string }
  | { do: "comment-requirement"; id: RequirementId; text: string }
  /** Which project a work item is of, whatever it is under. */
  | { do: "in-project"; id: ItemId; project: ProjectId | null }
  /** The requirements that a work item serves, or that it breaks. */
  | { do: "serves"; id: ItemId; add: RequirementId[]; remove: RequirementId[] }
  | { do: "breaks"; id: ItemId; add: RequirementId[]; remove: RequirementId[] };

/** `act`. */
export interface ActAsk {
  team_ref: string;
  /** A UUID of the browser's. An act that was done is not done again when it is sent again under the same one, and is
   * answered with the board as it is by then. One that wrote nothing, or was refused, is judged anew. */
  act_id: string;
  act: Act;
}
/** What the act touched, as it is after it: the work item, or the members of `Frame` that changed. */
export interface ActAnswer extends Partial<Frame> {
  position: number;
  /** False when the board was so already, and nothing was written. */
  changed: boolean;
  item?: Item;
  project?: ProjectId;
  requirement?: RequirementWhole;
  /** What the act leaves for somebody to say, when nobody was asked it before. */
  to_say?: ToSay[];
  /** The causes of a doubt that this act answers: more than the page showed, when one came meanwhile. */
  answered?: Cause[];
  /** The version of what the act said of a requirement, by which it can be taken back. */
  said?: string;
  /** The answers that go with a mark which the act took back, because they were said over it. */
  gone_with?: Still[];
  /** The version of what the act wrote of a decision. */
  decision?: string;
}
/** Is it still so, `after` these; or, of one that nobody has marked, does it hold now that these are `done`. */
export type ToSay = { requirement: Requirement; after: Cause[] } | { requirement: Requirement; done: Work[] };

// ---------------------------------------------------------------------------------------------------------------------
// The person and the team's people. `me`, `invite`, `withdraw`, `remove` and `sign-out` are on master (work item 586).
// ---------------------------------------------------------------------------------------------------------------------

/** `me`: who is signed in. `unauthenticated` for a browser that is signed in no more. */
export interface MeAsk {
  /** The hashes of the teams' pictures that the page has: the others are sent. Without it none is. */
  pictures?: string[];
  /** The team whose picture is sent alone. */
  team_ref?: string;
}
export interface MeAnswer {
  account: Account & {
    /** The server's own name for it. A page says it with everything it asks, and is refused once another account is signed in. */
    id: string;
  };
  /** `stars` is what the person starred there, in their own order, and `put_away` what they put away of what is said once. `notes_away` is which comments that are for them they put away, each as a work item's id and the comment's version. Nobody else is told. `owner`: they are one of the team's owners, and `owners_told` is what was said of the owners and they have not opened. */
  teams: { team_ref: string; team_name: string; person_id: PersonId; name: string; owner: boolean; owners_told?: OwnerTold[]; stars: string[]; put_away: Once[]; notes_away: string[]; trials?: Trials; picture?: TeamPicture }[];
  /** The teams that let this account go. */
  left?: { team_ref: string; team_name: string }[];
  /** The most bytes of a file that this server takes. One that keeps no files names none. */
  file_bytes?: number;
}

/**
 * `from-trello`, the owner's, where it is on: which boards at Trello somebody added this server's account to, for this team to bring. It is
 * asked again while somebody waits for theirs. `another` asks for a name for one more board. `had` is the name that the page showed last:
 * where it ended before it showed a board, the answer has another.
 */
export interface FromTrelloAsk {
  team_ref: string;
  another?: boolean;
  had?: string;
}
export interface FromTrelloAnswer {
  /** What a person adds to their board there. */
  mail_address: string;
  /** Whether every board that the account was added to is this team's to bring. Otherwise it shows which is its own. */
  is_alone: boolean;
  boards: BoardAtTrello[];
  /** The workspaces whose boards are this team's to bring together: `of` of such a board is one of these. */
  workspaces?: WorkspaceAtTrello[];
  /** Of the boards that the team follows: who can read each of them there. */
  here?: ReadThere[];
  /** The name of a list that shows whose a board is, and whether one has it that no admin of its board made. */
  word?: string;
  is_strangers?: true;
  /** How long ago Trello answered, if it did since this server started, and what is wrong now. */
  seen_seconds?: number;
  trouble?: ToolTrouble;
}
/**
 * `from-jira`, the owner's, where it is on: the space that this team says is theirs, by a code of ours in its description or its name. It is asked again while
 * somebody waits for it. `key` is what they typed, and is left out while they typed nothing: the server then keeps the one it has. `another` asks for
 * a code for another space, once one was found. `space` is the id of one that is here and cannot be opened, in place of both.
 */
export interface FromJiraAsk {
  team_ref: string;
  key?: string;
  another?: boolean;
  space?: string;
}
export interface FromJiraAnswer {
  /** Where people open the one Jira that this server works with. */
  site: string;
  /** Whom they let into the space there. It is missing until Jira answered for the first time since the server started. */
  account?: { name: string; address: string };
  /** What goes into the description or the name, until a space has it. */
  code?: string;
  /** The space that is looked at, as Jira writes its key, and for how long it has been. It is missing for what can be no key. */
  key?: string;
  for_seconds?: number;
  /** How long ago Jira answered. That it has no such space for us is not said. */
  seen_seconds?: number;
  trouble?: ToolTrouble;
  /** The one that had the code. `name` is without it, and `in_name` says that it was there and not in the description. */
  space?: { id: string; key: string; name: string; in_name?: true };
  /** Whether Brigade has the rights of an admin in it. Nobody is asked to give it those, and on a Free site everybody has them. */
  administers?: true;
  /** The space of that key is the team's here already. Nothing but the site is said beside it. */
  here?: { id: string; name: string };
  /** The team follows so many spaces, and no other one can come. The same holds. */
  most?: number;
}
/** Of `bring`: boards as `look` showed them, by what was read for each and what was said of them. `shown` is what the look
 * said of where the lists go, word for word: they come so or not at all. `read_again` when the server has one of the readings no more, and
 * `lists_changed` when a list here that some of it was to go to is gone, or a new one has no room any more. `workspace` is the one that an
 * owner brings as a whole, and `seen` with it are all of its boards that they had in front of them: those of them that do not come are left
 * there, and of any other its owners are told. */
export interface BringAsk {
  team_ref: string;
  tool?: "jira";
  readings: string[];
  workspace?: string;
  seen?: string[];
  answers?: LookAnswers;
  shown?: ShownLists;
}
/** A board that is followed: of Trello, where no tool is named. */
export interface OfBoard {
  team_ref: string;
  tool?: "jira";
  board: string;
}
/** `followed`: the boards of another tool whose work is here, for everybody in the team. */
export interface FollowedAnswer {
  /** The workspace there, or the site of a Jira, empty while none is connected or it has no name. */
  workspace: string;
  /** The server's time, by which the times of a board are. */
  now: Time;
  boards: BoardFollowed[];
  /** What came from there last, the newest first. */
  came?: CameIn[];
  /** The colours that tags have there. It is missing while the server has not read them, as after a start. */
  colours?: Record<string, string>;
  /** The first number of work that is made here, the last one: the cards keep theirs, and those before it are what it was until they came near. */
  numbers_from?: number[];
  /** How many work items came from boards of Trello that were let go of, and how many from spaces of Jira. */
  let_go: number;
  let_go_jira?: number;
  /** How many spaces of Jira the team can follow, where it follows one. */
  most?: number;
  /** What happened last to each of the boards that came here or were let go of lately, also when none is followed. */
  told?: BoardTold[];
  /** The address of the workspace there. */
  link?: string;
  /** An owner brought the whole workspace, and not single boards of it. */
  is_whole?: true;
  /** The server's account is an admin of such a workspace, and need not be. */
  is_admin?: true;
  /** What the server's account was added to such a workspace by. */
  mail_address?: string;
  /** The open boards of such a workspace that are not followed, for the team's owners alone. */
  others?: BoardLeftThere[];
}
/** A board of the workspace that is not here: it waits for an owner's yes, or one of them left it there. */
export interface BoardLeftThere {
  id: string;
  name: string;
  link: string;
  /** When the server saw it first. */
  since: Time;
  left?: { by: PersonId; since: Time };
  /** How many work items are here from it, where it was here and somebody let go of it. */
  stayed?: number;
}
export interface BoardTold {
  id: string;
  tool: string;
  name: string;
  /** All of it is here, for the first time or after it was let go of; its archived cards have come too; or it was let go of. */
  is: "came" | "came_again" | "archived" | "let_go" | Unknown;
  /** Who pressed for it, and when the server was through with it. */
  by: PersonId;
  at: Time;
  /** How many work items were here from it then, and of its archived cards how many came. */
  items: number;
  /** The workspace with which it came, and when that was brought: what came together is told of as one. */
  with?: { workspace: string; since: Time };
}
export interface BoardFollowed {
  /** The tool that it is of: Trello where there is none. */
  tool?: "jira" | Unknown;
  id: string;
  name: string;
  link: string;
  /** The server's account can change nothing on it there. */
  only_reads?: true;
  /** Who brought it, and when. */
  by: PersonId;
  since: string;
  /** Its work is on its way here, is here, or is being let go of. */
  is: "arriving" | "here" | "leaving" | Unknown;
  /** The number of the work item of which Trello has not said yet whether it got a card there. */
  waits_for?: number;
  /** How many work items of it are here, and how many there will be, where the server knows it. */
  cards: number;
  of?: number;
  /** All of them have new numbers, because another board was here when it came. Else how many have one, where work here had theirs. */
  anew?: true;
  renumbered?: number;
  /** Why the server does not go on with one that is on its way, or did not read one that is here the last time. */
  held?: Held | Unknown;
  /** Of one that is here: when it was in step last, and when something changed there last that came here. */
  read?: Time;
  changed?: Time;
  /** Its owner has it wait. */
  paused?: { by: PersonId; since: Time };
  /** When it went on after it was paused. */
  went_on?: Time;
  /** Why it is not read any more, and since when. `way_lost`: the server lost how this space of Jira is to be read, and nobody knows since when. */
  cut?: { is: "taken_off" | "added_again" | "moved_away" | "moved_back" | "closed" | "way_lost" | Unknown; since: Time };
  /** When it was in step again after it was behind, and how many cards had changed. */
  back?: { at: Time; cards: number };
  /** What stayed there, but for the archived cards. */
  left?: LeftThere[];
  /** The cards that were archived there before it came, or what was finished in a space by then, where it has any: how many of them are here, how many are not, and how many of those can come. */
  archived?: ArchivedCards;
  /** Of a space of Jira: the key of one of its issues, how many of them only some may read, and up to how many more Jira does not show. */
  /** `ends`: the statuses that end work there, which an owner chooses from when they let changes go there. */
  space?: Pick<SpaceThere, "key" | "for_some" | "hidden"> & { ends?: EndsThere[]; /** What each of several people of one name there has of it here, by their id there. */ has?: SpaceLooked["has"]; /** How many of its work items were copies here before. */ copied?: number; copies?: CopiesWaiting };
  /** What is another here than there, the first hundred, and how many there are. */
  apart?: ApartFrom[];
  apart_count?: number;
  /** Who of the team's owners lets what changes here go there too, and since when. Without it nothing is written there. */
  /** `bar`: why nothing can go there all the same, though the board is read. */
  /** `to`: the names of the lists there that new work goes to, by its list here, and of the first, which takes what has none. */
    /** Of a space: `done_to` and `dropped_to` are the ids of the statuses that what ends here goes to, and dropped work stays as it is there without one. Without `done_to`, where it is empty or where it is none of `ends` any more, an owner has to choose again; `again_hours` is within how many hours what Jira did not take is tried again. */
  /** `new_as`: the type of work that new work becomes there, with its name once the space was read; `lacks`: what Brigade may not do there, though it may change work items. */
  writes?: { by: PersonId; since: Time; bar?: "key_only_reads" | "board_only_reads"; to?: { first: string; lists: Record<ListKey, string> }; done_to?: string | null; dropped_to?: string | null; again_hours?: number; new_as?: { id: string; name?: string }; lacks?: ("assign" | "make" | Unknown)[] };
  /** Who of the owners has what is made here go there too, and since when. */
  new_work?: { by: PersonId; since: Time };
  /** What of it does not go there, and why. `field` is absent for a comment. */
  stays?: StaysHere[];
  /** How many files that were put on its cards from here are there still. */
  went?: number;
  /** How the files on its cards stand. It is missing where the team has files off, and while the board was not read whole. */
  files?: FilesCome;
}
/** The files on the open cards of a board. What stays there for good is in none of the numbers. */
export interface FilesCome {
  /** Nobody said whether they come; an owner has seen that they will, which is in a day; or an owner said that they do, or do not. */
  is: "unsaid" | "seen" | "yes" | "no" | Unknown;
  /** Who said it, and when. */
  by?: PersonId;
  since?: Time;
  /** When they begin to come by themselves. */
  begins?: Time;
  files: number;
  cards: number;
  bytes: number;
  here: number;
  here_bytes: number;
  /** How many bytes there is room for, and how many one file may have. */
  room: number;
  most: number;
  /** How much of that room the files of the team's other boards there want that are still to come. */
  wanted?: number;
  /** What has no room for the others. */
  full?: "team" | "disk" | Unknown;
  items?: (FilesAt & { number: number })[];
  /**
   * How those stand that are added here, on a board that what changes here goes to: without `since` none goes, because its owner's yes is
   * from before files could. It is missing while its files stay, and `stays` is what there is to say all the same.
   */
  goes?: FilesGo;
  stays?: FilesGo;
}
/** The files that are added to work items here, and their cards. */
export interface FilesGo {
  /** The owner by whose act they go there, and when: none from before does, but for those of a work item that got its card later. */
  by?: PersonId;
  since?: Time;
  /** The largest file that the tool takes on that board, where it said that one was too large and how large one may be is known. */
  limit?: number;
  /** When the server last went through the files here: what was added since is not told of yet. */
  at?: Time;
  /** The numbers of the work items that take all their files along, because their card was made for them, until the server has read that card. */
  along?: number[];
  items?: (FileGoesAt & { number: number })[];
}
export interface FileGoesAt {
  /** How many are on their way to the card. */
  going?: number;
  /** Those that are too large there. */
  large?: { name: string; size: number }[];
  /** How many were removed here and are on the card still. */
  still?: number;
  /** Those that went to the card or came from it and are not on it any more, by their ids here. */
  off?: string[];
}
/** What there is to say of the files of one card that are not here. */
export interface FilesAt {
  coming?: number;
  /** How many are by people who are not on that board. */
  strangers?: number;
  stay?: FileStays[];
}
/** Files that are not here for one reason, which are named where they are few. */
export interface FileStays {
  why: "too_large" | "harmful" | "too_many" | "no_size" | "no_changes" | "team_full" | "disk_full" | "not_given" | "never_given" | "no_person" | "for_some" | Unknown;
  count: number;
  files?: { name: string; size: number }[];
}
/**
 * `files-come`: an owner of the team had it in front of them that files will come, or says whether they do. `both` is that they come and
 * that those which are added here go there, and `go` the second alone.
 */
export interface FilesComeAsk extends OfBoard {
  says: "seen" | "yes" | "no" | "both" | "go";
}
/** A board of another tool, by its id there and its name. */
export interface NamedThere {
  id: string;
  name: string;
}
/** A status that ends work in a space of Jira. */
export interface EndsThere {
  id: string;
  /** The ids of the others of that name, where a type has one of its own. Any of them can be the one that was chosen. */
  also?: string[];
  name: string;
  is_dropped: boolean;
  /** The types of work item that have no such status, by their names there. */
  lacks?: string[];
}
/** Whether the changes of a team can go to a space by now. */
export interface MayWriteAnswer {
  /** Why not: the server's id only reads, or its account may not do all of it there. */
  bar?: "key_only_reads" | "board_only_reads";
  account: { name: string; address: string };
  /** How long ago Jira said so. */
  seen_seconds: number;
}
/** `wants`: the names of the fields that somebody has to fill in on a new one. With any of them nothing that is made here can become that. */
export interface TypeThere {
  id: string;
  name: string;
  wants: string[];
}
/** A change of one work item that does not go to its card. */
export interface StaysHere {
  number: number;
  why: "no_list" | "nobody_there" | "not_whole" | "too_long" | "password" | "refused" | "full" | "no_card" | "waits" | "unread" | "unclear" | "not_made" | "wants" | "no_way" | "asks_first" | "asks_during" | "not_named" | "done_again" | "dropped_again" | "kind_lacks_it" | Unknown;
  /** Of a move in Jira: the names of the statuses that it is in there and that it was to go to, and where that is the reason of the fields that are to be filled in and of its type. Of new work that Jira did not make: the type that it was to become, and the fields that a new one needs. */
  from?: string;
  to?: string;
  asks?: string[];
  kind?: string;
  /** What Jira said when it did not take a change. */
  says?: string;
  field?: "title" | "text" | "list" | "place" | "person" | "tags" | "state" | Unknown;
  /** The name of the board that was asked for its card, where it is unclear whether that has one, or of the one on which it has none for minutes and nobody knows why. */
  on?: string;
  /** Of the same: when that was asked, or when it was seen to have none. Whoever has a card made all the same says that with it. */
  asked_at?: Time;
  /** Of the same: when somebody said last where the work item goes. */
  goes_to_at?: Time;
}
export interface ArchivedCards {
  here: number;
  there: number;
  can_come: number;
  /** Why not all of them can: as many of one board are here then as can be, or what room is left is kept for new work. */
  stays?: "most" | "room" | Unknown;
  /** They are on their way: so many are here of those that were asked for, and why the server does not go on, where it does not. */
  comes?: { cards: number; of: number; held?: Held | Unknown };
  /** Those that somebody asked for last have come: so many of them, and how many could not be read, which are there still. */
  came?: { by: PersonId; at: Time; of: number; items: number; unread?: number };
}
/** A work item that was changed here and whose card was not. */
export interface ApartFrom {
  id: ItemId;
  number: number;
  title: string;
  /** The names of its list here and of its card's there. */
  here: string;
  there: string;
  state: Item["state"];
  what: ("list" | "ended" | "title" | "text" | "person" | "release" | "no_release" | Unknown)[];
}
/** Something that somebody did there, on the work item where it came. */
export interface CameIn {
  id: ItemId;
  number: number;
  title: string;
  at: Time;
  by?: string;
  theirs: Theirs;
  what: string;
  /** The board there that its card is on. */
  board: string;
}
/** The first seven wait for somebody: nothing more comes until they did something. With the others the server goes on by itself. */
export type Held = "gone" | "added_again" | "lists_changed" | "closed" | "no_room" | "too_large" | "no_account" | "refused" | "busy" | "late" | "down" | "hour" | "fault";
export type ToolTrouble = "refused" | "busy" | "late" | "down" | "too_large";
export interface BoardAtTrello {
  id: string;
  name: string;
  workspace?: string;
  /** The workspace with which it can come. Without it the board comes by itself alone. */
  of?: string;
  /** Who added the account, and when, where Trello says it. */
  by?: string;
  at?: string;
}
export interface WorkspaceAtTrello {
  id: string;
  name: string;
  link: string;
  /** How many people are in it. */
  members: number;
  /** Who added the account to it, and when, where Trello says it. */
  by?: string;
  at?: string;
  /** The account is an admin of it, and need not be: somebody there can change that. */
  is_admin?: true;
}
export interface ReadThere {
  id: string;
  /** Everybody on the web; the people in its workspace, with how many they are where that is known; or the people on the board. */
  readers: "anybody" | "workspace" | { workspace: number } | { board: number };
  /** The account can change nothing on it. */
  only_reads?: true;
}

/**
 * `look`: how the work of another tool would look on this board. The owner's, where it is on, and nothing of it is written. `boards` are some of
 * `from-trello`, which are read then; `workspace` is one of its workspaces, with every board of it that is not here; `readings` are what was read, which the server keeps for a quarter of an hour after the last look at it, and
 * refuses with `read_again` when one of them is gone. `answers` is what whoever looks has said so far, by the ids there: which boards come, where a list goes, and who somebody is, `""` for nobody of
 * the team.
 */
/** `tool` is missing for a board on Trello. `dropped`, for a space of Jira: the ids of the statuses that end work which is not going to be done; without it, as their names say. */
export type LookAsk = { team_ref: string; answers?: LookAnswers; tool?: "jira" } & ({ boards: string[]; dropped?: string[] } | { workspace: string } | { readings: string[] });
/** Trello takes its time: so many cards are read, and it is to be asked for again. */
export interface StillReading {
  still_reading: { cards: number };
}
export interface LookAnswers {
  boards?: string[];
  lists?: Record<string, { to: string } | { with: string } | "new">;
  people?: Record<string, PersonId>;
  /** Whether the files on its open cards come too, where they can. They do while nobody says otherwise. */
  files?: boolean;
  /** The work items in Jira whose copy here has another title and is theirs all the same: by their ids, what the copy was called when that was said. It holds for no other title. */
  same?: Record<string, string>;
}
/** Where each list there goes, for `bring`: the key here by the id there, the names of those that are new here by their keys, whether they come in place of those that the board began with, and the ids of those there that hold nothing and stay there. */
export interface ShownLists {
  goes: Record<string, string>;
  made?: Record<string, string>;
  instead?: true;
  empty?: string[];
}
export interface LookAnswer {
  /** The board as it is then, with only the work that would come. */
  board: BoardAnswer;
  /** What the board itself does not say. */
  beside: {
    tool: string;
    boards: BoardThere[];
    lists: ListThere[];
    people: PersonThere[];
    /** The colour that a tag has there. */
    colours: Record<string, string>;
    left: LeftThere[];
    /** How many cards there is room for, beside those that are here. */
    room: number;
    /** The first number of work that is made here from then on, far above the cards, which keep theirs. */
    numbers_from?: number;
    /** The cards get new numbers as well, because the team follows another board already. */
    numbers_anew?: true;
    shown?: ShownLists;
    hangs?: HangsThere;
    there?: SpaceLooked;
    copies?: CopiesHere;
  };
  /** One for each of `beside.boards`, in their order, which is that in which they were made there. */
  readings: string[];
  /** Those that were not read, because the others have too many cards already, or Trello did not hand them out. */
  unread?: UnreadThere[];
  /** Those of the boards on which the server's account can change nothing. */
  only_reads?: string[];
  /** Said where it was asked for by its workspace. */
  workspace?: Omit<WorkspaceAtTrello, "by" | "at">;
}
/** `no_room`: those that were read before it have too many cards already. `too_large`: it has by itself. `too_many`: as many were read before it as the team can follow. */
export interface UnreadThere {
  id: string;
  name: string;
  why: "no_room" | "too_many" | "too_large" | "unreadable";
}
/** What hangs on the cards that would come. */
export interface HangsThere {
  /** How many links, and how many of them lead to a card that comes too. */
  links?: number;
  links_here?: number;
  /** The server keeps files, and they are off for the team. */
  is_off?: true;
  /** Where files can come: those that would, whether they do, how much room there is, and what stays there all the same. */
  files?: { files: number; bytes: number; cards: number; room: number; most: number; comes: boolean; stay?: StayThere[] };
}
/** How many files stay there for one reason, and how large the largest of them is. */
export interface StayThere {
  why: "too_large" | "harmful" | "stranger" | "too_many" | "no_size" | "no_changes" | "no_person" | "for_some" | Unknown;
  count: number;
  size: number;
}
export interface BoardThere {
  id: string;
  name: string;
  link: string;
  workspace?: string;
  comes: boolean;
  /** How many of its cards are open work there. */
  cards: number;
  /** How many of those are here already. */
  known?: number;
  public?: true;
  /** Who may comment there beside its members. */
  commenters?: string;
  /** What it uses that has no place here. */
  uses?: string[];
}
export interface ListThere {
  board: string;
  id: string;
  name: string;
  /** How many of its cards come. */
  cards: number;
  /** The key of the list here; none for an empty one that does not come. */
  to?: string;
  /** The list here is made for it. */
  new?: true;
  /** By what it was guessed, where nobody said it. */
  by?: "name" | "meaning" | "place";
  /** A list here has that name now, but for one that this one has for itself: none of its own can be made for it. */
  named?: true;
}
export interface PersonThere {
  id: string;
  /** The name they have here, which tells them from everybody else: with what stands behind it, where somebody else has it too. */
  name: string;
  username: string;
  /** The name they are shown by there, and nothing behind it. */
  shown: string;
  /** Whose work theirs is: somebody of the team when `here`, and otherwise a person of the board who comes along. */
  person_id: PersonId;
  here: boolean;
  /** By the name alone. */
  guessed?: true;
  /** The name of the person whom they came along as before: that one and somebody of the team are one then, for good. */
  joins?: string;
}
/** One thing that does not come, or not whole. What was held back is never in it. */
export interface LeftThere {
  why:
    | "closed_board" | "other_workspace" | "too_many_cards" | "empty_lists" | "joined_lists" | "cut_list" | "our_lists" | "too_many_people" | "unassigned" | "too_many_on_card" | "unread" | "long_title" | "password"
    | "long_text" | "long_ticks" | "too_many_labels" | "changed_label" | "missing_labels" | "files" | "link_password" | "odd_links" | "too_many_links" | "due_dates" | "checklists" | "empty_checklists" | "strangers" | "old_comments" | "missing_comments"
    | "comments_no_person" | "comments_for_some" | "own_comments" | "archived_cards" | "lines" | "mirrors" | "links" | "templates";
  board: string;
  /** The number of the work item here, its key there where it has one, and its title. */
  card?: number;
  key?: string;
  title?: string;
  /** Whose it is, or what it is called here. */
  name?: string;
  /** What it was called there. */
  of?: string[];
  /** How many it is, or how long. */
  count: number;
}

/** What is different here of a Jira space, in numbers (`differs.rs`). The sentences are made in `core/differs.ts`. */
export interface SpaceThere {
  /** The key of one of its issues, or nothing where none comes. */
  key: string;
  releases_are: "epics" | "versions";
  /** Those that are still to come out. */
  releases: number;
  /** Epics that are no release here, and no tag. */
  epics: number;
  /** What stands above the epics, and Jira's own words for what it is. */
  above: number;
  above_types: string[];
  subtasks: number;
  /** Jira's words for what its work is, the most frequent first. */
  types: string[];
  /** Finished so long ago that it does not come. */
  finished: number;
  /** Texts with something that did not come. */
  lost: number;
  /** A picture stands in a text of what comes: there it is its name. */
  has_pictures?: true;
  /** Issues that only some may read, and so many more at most that our account cannot open. */
  for_some: number;
  hidden: number;
  /** What stands small under the texts. */
  rows: ("due" | "priority" | "linked" | "reported_by")[];
  /** Fields that a company made for itself. */
  more_fields: number;
}
/** A work item in Jira that stays there, because its copy here is not clear: another title, or more than one copy. */
export interface UnclearCopy {
  /** Its id, its key and its title there. */
  id: string;
  key: string;
  title: string;
  /** The owner says that the copy is it. */
  same: boolean;
  here: { id: ItemId; number: number; title: string }[];
}
/** What becomes of the work items here that somebody copied from a space by a script before the space came. */
export interface CopiesHere {
  /** How many follow Jira then, how many of them go on there, and the title of the first as it is here. */
  tied: number;
  open: number;
  first: string;
  /** One of them has the tag of the script, which goes. */
  tagged: boolean;
  /** How many comments from there are on them already. */
  notes: number;
  /** How many of them go on here and were finished there long ago, as done and as dropped; and how many had ended here and go on there. */
  done: number;
  dropped: number;
  opened: number;
  /** Roadmap items with the key of an epic, and copies whose key no work item has that can come. */
  roadmap: number;
  others: number;
  differ: UnclearCopy[];
  several: UnclearCopy[];
}
/** Those that did not come because their copies were not clear: how they stand now, and how many are clear since. */
export type CopiesWaiting = Partial<Pick<CopiesHere, "differ" | "several">> & { clear?: number };
/** What the look says of a Jira space alone. */
export interface SpaceLooked extends SpaceThere {
  /** Where people open that Jira. */
  site: string;
  /** What ends work there. */
  ends: EndThere[];
  /** What each person who has work there has of what comes, by their id there: the first of it, and how much it is. */
  has: Record<string, { key: string; cards: number }>;
  /** Whether Brigade has the rights of an admin in it. */
  administers: boolean;
  /** Whether Brigade may change nothing in that space. */
  only_reads: boolean;
  /** What its project is called here, where that is not as the space: a project here has that name already. */
  project?: string;
}
export interface EndThere {
  id: string;
  name: string;
  /** Whether the work is not going to be done then. */
  is_dropped: boolean;
}

/** The features in trial, by the names that the server has them under: one that leaves its trial leaves this line too. */
export type TrialName = "timeline" | "trello" | "jira" | "files";
/** What is on for whoever asks: for everybody in the team, or for some of whom they are one. What is off for them is not here, nor who has it. */
export type Trials = Partial<Record<TrialName, "everybody" | "some">>;
/** `trials`: every feature in trial, and for whom each is on. An owner of the team alone is told. */
export interface TrialsAsk {
  team_ref: string;
}
/** `trial`: the owner turns one on, for everybody or for those people, or off. Nobody chosen is off. */
export type TrialAsk = { team_ref: string; name: TrialName; /** Of files: the boards that the owner had in front of them, by their ids, to which those go that are added here. */ goes_to?: string[] } & ({ is: "off" | "everybody" } | { is: "some"; people: PersonId[] });
/** The answer to both. */
export interface TrialsAnswer {
  team_ref: string;
  trials: Switch[];
}
export interface Switch {
  name: TrialName;
  /** What the app calls it, and what it shows and to whom. */
  title: string;
  says: string;
  is: "off" | "some" | "everybody";
  /** Whom the owner chose, for one that is on for some. */
  people?: PersonId[];
  /** It is on for a whole team or for nobody. */
  whole?: true;
  /** Of files: the boards at another tool to which those go that are added here, or will once it is on. */
  goes_to?: { id: string; name: string }[];
  /** Of a tool: the boards there that what is changed here goes to, and waits to go to while it is off. */
  sends_to?: SendsTo[];
}
/** `went`: how many files hang on its cards that were put there from here. */
export interface SendsTo {
  id: string;
  name: string;
  went?: number;
}

/** The picture that an owner of the team chose for it: `url`, a `data:` address, where the page asked for it and did not have it. */
export interface TeamPicture {
  hash: string;
  url?: string;
}
/** `picture`: an owner of the team sets its picture, a PNG or a JPEG of 128 by 128 pixels in base64, or with `gone` takes it away. */
export type PictureAsk = { team_ref: string } & ({ picture: string } | { gone: true });
export interface PictureAnswer {
  team_ref: string;
  picture?: TeamPicture;
}

/** What the app says once: the welcome to a team, and the command menu, the keys and the stars. */
export type Once = "welcome" | "menu" | "keys" | "stars";
/** `put-away`: one of them is not said to the person again. There is nothing that says it again. */
export interface PutAwayAsk {
  team_ref: string;
  what: Once;
}
export interface PutAwayAnswer {
  team_ref: string;
  put_away: Once[];
}

/** `note-away`: a comment that is for the person leaves their Home, or with `back` is there again. */
export interface NoteAwayAsk {
  team_ref: string;
  note: string;
  back?: boolean;
}
export interface NoteAwayAnswer {
  team_ref: string;
  notes_away: string[];
}

/** `star`: puts one at a place among the person's others, or takes it away. A conflict `too_many_stars` when there are 50. */
export interface StarAsk {
  team_ref: string;
  /** An address in the team, from its page on: `board/<id>`, `roadmap/<id>` or `board?<filter>`. */
  star: string;
  /** From 0, which it is when none is said. */
  place?: number;
  gone?: true;
}
export interface StarAnswer {
  team_ref: string;
  stars: string[];
}
export interface Account {
  provider: "google" | "microsoft";
  name: string;
  address: string;
}

/**
 * `name-person`: what the board shows somebody as, in place of their label, and without a `name` that label again. Whoever asks
 * names themselves, and an owner of the team names anybody. A conflict `name_taken` when somebody else has the name, or had it.
 */
export interface NamePersonAsk {
  team_ref: string;
  person_id: PersonId;
  name?: string;
}
/**
 * `describe-person`: the line that People has of somebody, empty to take it away, by the same people. With a `name`, both at once.
 * A request of its own, because a server from before it takes a `name-person` without a name for "take the name away".
 */
export interface DescribePersonAsk extends NamePersonAsk {
  says: string;
}
export interface NamePersonAnswer {
  team_ref: string;
  person_id: PersonId;
  name: string;
  says: string;
  changed: boolean;
}

/** `sign-out`. */
export interface SignOutAsk {
  everywhere: boolean;
}
export interface SignOutAnswer {
  signed_out: true;
}

/** `people`: who is in the team. What only an owner is told is absent for anyone else. */
export interface PeopleAsk {
  team_ref: string;
}
export interface PeopleAnswer {
  team_ref: string;
  people: TeamPerson[];
  /** The invitations nobody has opened: all for the owner, their own for anyone else. */
  invitations?: Invitation[];
  /** The owner's: false while the team is moving in from another backend. */
  move_done?: boolean;
  /** The owner's: what waits for a word of theirs, and whether there is more than this. */
  waiting?: Line[];
  more?: true;
  /** The owner's: a computer that owns the team, and nobody has said yet whose it is. */
  owner_waits?: OwnerWaits;
}
export interface TeamPerson {
  person_id: PersonId;
  name: string;
  /** The owner's: who gave them their name, for one who has one. The board's own {@link Person} says it to everyone. */
  named?: { by_id: PersonId; at: Time };
  /** They own the team, which everyone is told. */
  owner?: true;
  /** The owner's: since when that is so, as far as it is known. */
  owner_since?: OwnerSince;
  /** What they sign in with: for the owner, and for whoever invited them. */
  accounts?: (Account & { since: Time; invited_by?: By })[];
  /** The owner's. */
  labels?: string[];
  installations?: { principal_ref: string; human_label?: string; active: boolean; confirmed: boolean }[];
  removed?: true;
  /**
   * The owner's, of a gateway. `apart`: whom the server set apart from it, because an owner had said by mistake that they are one; it is told
   * for a month. `named`: only the name that an owner gave them keeps them out of `before`, and it may have been meant for the gateway. `before`: who may be what the gateway was before, which an owner alone can say. Nobody is behind them.
   */
  gateway?: Gateway & { apart?: { people: (By & { named?: true })[]; at: Time }; before?: (By & { person_id: string })[] };
}
/** Since when somebody is an owner. `made`: they made the team. `by`: by whose word, when it was somebody of the team's. */
export interface OwnerSince {
  at: Time;
  made?: true;
  by?: By;
}
/** An installation that owns the team while it is nobody's. */
export interface OwnerWaits {
  principal_ref: string;
  human_label: string;
  since?: OwnerSince;
}
/** Somebody became an owner, or is none any more. `nth` counts them, `by` is absent for whoever runs the server, and an installation that is nobody's has no `person_id`. */
export interface OwnerTold {
  nth: number;
  is: boolean;
  at: Time;
  person_id?: PersonId;
  /** It is a computer that nobody has said whose it is. Without it and with no person, the name is what somebody was called who turned out to be an owner. */
  waits?: true;
  name: string;
  by?: By;
}

/** `owner`, an owner's: whether that person, or the installation that owns the team and is nobody's yet, is an owner. A team keeps at least one. */
export type OwnerAsk = { team_ref: string; owner: boolean } & ({ person_id: PersonId } | { principal_ref: string });
export type OwnerAnswer = { team_ref: string; name: string; owner: boolean; changed: boolean } & ({ person_id: PersonId } | { principal_ref: string });

/** `owners-seen`: they have opened what they were told of the owners, up to that one. */
export interface OwnersSeenAsk {
  team_ref: string;
  nth: number;
}
export interface OwnersSeenAnswer {
  team_ref: string;
  /** What is left. */
  owners_told: OwnerTold[];
}

/** Somebody, or an installation that waits for an owner, by its label alone. */
export interface By {
  person_id?: PersonId;
  name: string;
}
export interface Invitation {
  invitation_id: string;
  name: string;
  person_id?: PersonId;
  by: By;
  ends_at: Time;
}
/** One thing the owner has to say. It has one of `principal_ref` (with `joined_at`), `before` and `into`. */
export interface Line {
  line: string;
  person_id: PersonId;
  human_label: string;
  principal_ref?: string;
  joined_at?: Time;
  before?: Time;
  into?: PersonId;
  /** Somebody else could be meant, so confirming everything leaves it out. */
  apart: boolean;
}

/** `invite`: a new person by a name, or by the owner a person of the team. The link is in this answer alone. */
export type InviteAsk = { team_ref: string } & ({ name: string } | { person_id: PersonId });
export interface InviteAnswer {
  team_ref: string;
  invitation_id: string;
  name: string;
  person_id?: PersonId;
  link: string;
  ends_at: Time;
  /** Somebody goes by that name, or used to: whoever opens the link waits for the owner's word. */
  waits?: true;
}

/** `withdraw`. */
export interface WithdrawAsk {
  team_ref: string;
  invitation_id: string;
}
export interface WithdrawAnswer {
  team_ref: string;
  invitation_id: string;
  name: string;
}

/** `remove`, the owner's. */
export interface RemoveAsk {
  team_ref: string;
  person_id: PersonId;
}
export interface RemoveAnswer {
  team_ref: string;
  person_id: PersonId;
  name: string;
  changed: boolean;
  /** Those of the person that are members still. */
  installations: { principal_ref: string; human_label?: string }[];
}

/** `join-persons`, the owner's: `person_id` is the person `into`. It cannot be undone. */
export interface JoinPersonsAsk {
  team_ref: string;
  person_id: PersonId;
  into: PersonId;
}
export interface JoinPersonsAnswer {
  team_ref: string;
  person_id: PersonId;
}

/** `part-installation`, the owner's: the installation is a new person, or the person is nobody else. */
export type PartInstallationAsk = { team_ref: string } & ({ principal_ref: string } | { person_id: PersonId });
export interface PartInstallationAnswer {
  team_ref: string;
  principal_ref?: string;
  person_id: PersonId;
}

/** `confirm-list`, the owner's: at least one of the three. */
export interface ConfirmListAsk {
  team_ref: string;
  lines?: string[];
  all?: true;
  move_done?: true;
}
export interface ConfirmListAnswer extends PeopleAnswer {
  confirmed: Line[];
}

/** `texts`: every version that a text has had, the latest first; as many as one answer carries. */
export interface TextsAsk {
  team_ref: string;
  in: `items/${ItemId}` | `requirements/${RequirementId}` | `projects/${ProjectId}`;
  /** Of a work item `title` or `description`, of a requirement `title` or `text`, of a project `text` or `out_of_scope`. */
  field: string;
  /** Only those before this version. */
  before?: string;
}
export interface HadText extends TextVersion {
  /** The version that its writer had before them; empty when there was none, and not there when nobody knows. */
  over?: string;
  /** Who chose it, word for word, of several that stood beside each other. */
  kept?: Writer;
  /** It stands beside the one shown, and nobody has chosen yet. */
  is_beside?: true;
  /** Somebody who had read it settled for another one. */
  not_kept?: true;
}
export interface TextsAnswer {
  position: number;
  texts: HadText[];
  /** How many there are before these. */
  more: number;
}

/** Every request by its name. */
export interface Requests {
  board: { asks: BoardAsk; answers: BoardAnswer };
  item: { asks: ItemAsk; answers: ItemAnswer };
  changes: { asks: ChangesAsk; answers: ChangesAnswer };
  search: { asks: SearchAsk; answers: SearchAnswer };
  act: { asks: ActAsk; answers: ActAnswer };
  file: { asks: FileAsk; answers: FileAnswer };
  project: { asks: ProjectAsk; answers: ProjectAnswer };
  "project-since": { asks: ProjectSinceAsk; answers: ProjectSinceAnswer };
  written: { asks: WrittenAsk; answers: WrittenAnswer };
  requirement: { asks: RequirementAsk; answers: RequirementAnswer };
  release: { asks: ReleaseAsk; answers: ReleaseAnswer };
  texts: { asks: TextsAsk; answers: TextsAnswer };
  me: { asks: MeAsk; answers: MeAnswer };
  picture: { asks: PictureAsk; answers: PictureAnswer };
  trials: { asks: TrialsAsk; answers: TrialsAnswer };
  trial: { asks: TrialAsk; answers: TrialsAnswer };
  look: { asks: LookAsk; answers: LookAnswer | StillReading };
  "from-trello": { asks: FromTrelloAsk; answers: FromTrelloAnswer };
  "from-jira": { asks: FromJiraAsk; answers: FromJiraAnswer };
  bring: { asks: BringAsk; answers: { boards: string[] } };
  followed: { asks: { team_ref: string }; answers: FollowedAnswer };
  /** Its archived cards, as many as `can_come` says. A conflict `other_number` when that is another number by now, and nothing comes then. */
  "bring-archived": { asks: OfBoard & { cards: number }; answers: { board: string } };
  /** Of boards that wait for an owner's yes: they stay there. One that does not wait stays as it is. */
  "leave-there": { asks: { team_ref: string; boards: string[] }; answers: { left: true } };
  /** Has those work items of a space come that did not because their copies here were not clear: those that are by now, and the ones of `same`. */
  "follow-copies": { asks: OfBoard & { same: Record<string, string> }; answers: { follow: number } | StillReading };
  "let-go": { asks: OfBoard; answers: { let_go: true } };
  pause: { asks: OfBoard & { is_paused: boolean }; answers: { paused: boolean } };
  /** Who somebody there is here, by their id there: the person, or an empty id for nobody of the team. Without one nothing changes, and the answer is how many work items go with them. */
  "who-is": { asks: { team_ref: string; tool?: "jira"; member: string; person_id?: PersonId }; answers: { goes: number } | { person_id: PersonId } };
  /** Of a board that Brigade was taken off, or that was moved away. A conflict `not_there`, `elsewhere` or `not_shown` says what is to be done there first,
   * and of a space `not_seen` that its code is not there, or not any more. */
  "take-back": { asks: OfBoard; answers: { is: "here" } };
  /** Whether what changes here goes there. */
  "files-come": { asks: FilesComeAsk; answers: { board: string } };
  /** To a space of Jira with the statuses that what ends here goes to, by their ids; without `dropped_to` what is dropped here stays as it is there, and with an empty one an owner has to choose that again still. Asked again with others, it goes on with those. */
  "write-back": { asks: OfBoard & { is_on: boolean; /** That the owner had it in front of them that files go there too. */ with_files?: boolean; done_to?: string; dropped_to?: string }; answers: { writes: boolean } };
  /** Whether that can be, of a space of Jira that is here. */
  "may-write": { asks: OfBoard; answers: MayWriteAnswer };
  /** Whether what is made here goes there too, which it does only while what changes here goes there. Another board that had it gives it up. */
    /** `new_as`: in a space the type of work that it becomes there, which can be chosen before new work goes there. Alone it leaves `is_on` as it is. */
  "new-work": { asks: OfBoard & { is_on?: boolean; new_as?: string }; answers: { new_work: boolean } };
  /** The types of work that somebody can make in a space that is here, each with the fields that a new one needs and that Brigade has nothing for. */
  "new-work-there": { asks: OfBoard; answers: { types: TypeThere[] } };
  star: { asks: StarAsk; answers: StarAnswer };
  "put-away": { asks: PutAwayAsk; answers: PutAwayAnswer };
  "note-away": { asks: NoteAwayAsk; answers: NoteAwayAnswer };
  "sign-out": { asks: SignOutAsk; answers: SignOutAnswer };
  /** A page that stopped: the kind of the error and its place in the script. The server's log has it, by the reference. */
  fault: { asks: { kind: string; place: string; app: string }; answers: { reference?: string } };
  people: { asks: PeopleAsk; answers: PeopleAnswer };
  invite: { asks: InviteAsk; answers: InviteAnswer };
  withdraw: { asks: WithdrawAsk; answers: WithdrawAnswer };
  remove: { asks: RemoveAsk; answers: RemoveAnswer };
  owner: { asks: OwnerAsk; answers: OwnerAnswer };
  "owners-seen": { asks: OwnersSeenAsk; answers: OwnersSeenAnswer };
  "name-person": { asks: NamePersonAsk; answers: NamePersonAnswer };
  "describe-person": { asks: DescribePersonAsk; answers: NamePersonAnswer };
  "join-persons": { asks: JoinPersonsAsk; answers: JoinPersonsAnswer };
  "part-installation": { asks: PartInstallationAsk; answers: PartInstallationAnswer };
  "confirm-list": { asks: ConfirmListAsk; answers: ConfirmListAnswer };
}

/** What the pages before the board ask, which nobody has to be signed in for. */
export interface DoorRequests {
  /** Whom somebody can sign in with here. `work_only`: this server takes no personal account of that one. */
  providers: { asks: Record<string, never>; answers: { providers: { name: string; title: string; work_only?: boolean }[] } };
  /** What a link says before anybody signs in with it: a conflict `link_used`, `link_over` or `link_ended` when it lets nobody in. */
  link: { asks: SignInAsk; answers: LinkAnswer };
  "refuse-link": { asks: SignInAsk; answers: { refused: boolean } };
  "sign-in": { asks: SignInAsk & { provider: string }; answers: { url: string } };
}
/** What a sign-in is for. */
export interface SignInAsk {
  /** The secret of a link. */
  link?: string;
  /** For what the sign-in before it in this browser was for: its link, its page. The browser's cookie says which. */
  again?: boolean;
  /** Whoever opened a member's own link says that it is theirs. */
  mine?: boolean;
  /** One more account of whoever is signed in. */
  add?: boolean;
  /** The app's page to go to then. */
  back?: string;
}
export interface LinkAnswer {
  team_name: string;
  ends_at: string;
  /** Of an invitation: whom it is for, and who made it; `waits` says that no owner of the team has said who that is. */
  name?: string;
  by?: { name: string; waits?: true };
  /** Of a member's own link: the computer it was made on. */
  installation?: { human_label: string; joined_at: string };
}

/** One example: a request and the whole envelope of its answer. A file of `examples/` has one or more, by what each shows. */
export type Example<Name extends keyof Requests = keyof Requests> = {
  [Of in Name]: { request: Of; asks: Requests[Of]["asks"]; answers: Envelope<Requests[Of]["answers"]> };
}[Name];
