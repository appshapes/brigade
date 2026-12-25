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
  /** Neither of the work items it was to go beside is in the list any more. Nothing was written. */
  | "neighbours_gone"
  /** So many work items were put between those two that nothing more goes there. Nothing was written. */
  | "no_room"
  | "no_such_work_item"
  | "no_such_list"
  | "no_such_person"
  | "not_a_roadmap_item"
  | "is_a_roadmap_item"
  | "roadmap_item_closed"
  /** It would wait on itself, directly or through others. */
  | "waits_on_itself"
  /** It would wait on somebody, and for what is not said. */
  | "words_needed"
  | "empty"
  | "too_long"
  | "secret_shaped"
  | "too_many"
  | "duplicate"
  | "name_taken"
  | "board_full"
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
  /** The ids of those who turned out to be this person, so that an address with one of them still finds them. */
  former_ids?: PersonId[];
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

/** One thing an item waits on: another item, or a member and what for in a few words. */
export type Wait = { item: ItemId } | { member: string; member_id?: PersonId; for?: string };

/** A work item or a roadmap item without its texts: an `Item`, but for what `ItemWhole` adds, and `comments` counted. */
export interface Item {
  id: ItemId;
  number: number;
  /** The numbers it had before, oldest first. */
  former_numbers?: number[];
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
  state: State;
  stands: Stands;
  /** As its last change wrote it: one on an item that stands as `done` is over, and what ended waits on nothing. */
  waits_on?: Wait[];
  /** Whether it ended, whatever was said of how: `state` is `done`, `dropped` or `ended`. */
  closed: boolean;
  kind?: "roadmap";
  /** The id its last change wrote. It is under a roadmap item when the board has that item as one. */
  roadmap?: ItemId;
  created_at: Time;
  updated_at: Time;
  comments: number;
  /** How many of them each person wrote, their sessions' too. Absent when nobody known wrote one. */
  commented?: Record<PersonId, number>;
  /** Who wrote the last of them with their own hand. Absent when a session wrote it. */
  answered_by?: PersonId;
}

export interface Comment {
  at: Time;
  by?: string;
  by_id?: PersonId;
  /** The name of the session it was written in; a change made in the app has none. */
  session?: string;
  text: string;
}

/** One change, said in the fold's own words. */
export interface Event {
  at: Time;
  by?: string;
  by_id?: PersonId;
  session?: string;
  what: string;
}

/** One version of a title or a description, and who wrote it. An empty text is one that was removed. */
export interface TextVersion {
  version: string;
  at: Time;
  by?: string;
  by_id?: PersonId;
  session?: string;
  text: string;
}

/** One work item whole, as `brigade work-item show --json` has it. */
export interface ItemWhole extends Omit<Item, "comments" | "commented" | "answered_by"> {
  description?: string;
  /** The versions of the title and the description that are shown. The stand-in server names none. */
  title_version?: string;
  description_version?: string;
  /** What was written at the same time as the one shown, the latest first, and settled by nobody: at most eight. */
  title_beside?: TextVersion[];
  description_beside?: TextVersion[];
  /** The name of its list; absent for a list the board no longer has. */
  list_name?: string;
  created_by?: string;
  created_by_id?: PersonId;
  comments: Comment[];
  history: Event[];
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
  limits: Limits;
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
  wait_seconds: number;
}
export type ChangesAnswer = Changes | Reset;
/** A member of `Frame` is here, whole, when it changed. */
export interface Changes extends Stand, Partial<Frame> {
  /** As in `BoardAnswer`. */
  you: PersonId;
  app: string;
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
 * `search`: every word, letter case aside, somewhere in the title, the description or the comments of one work item.
 * Titles come first, then descriptions, then comments; within each the last changed first.
 */
export interface SearchAsk {
  team_ref: string;
  query: string;
}
export interface SearchAnswer {
  /** At most 50. */
  found: Found[];
  more?: true;
}
export interface Found {
  id: ItemId;
  in: "title" | "description" | "comment";
  /** One line of the text around the first word found: what is before it, the word as it is written, what is after. */
  excerpt: [before: string, word: string, after: string];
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
}

/**
 * Where a work item goes in a list: directly after the one or, when that is not in the list any more, directly before the
 * other; an end of the list; or back to a `place` it had. A roadmap item has none: the act is refused
 * `is_a_roadmap_item`, since its order is the roadmap's.
 */
export type Spot = { after?: ItemId; before?: ItemId } | "top" | "bottom" | { back: string };

/** One change, named as the commands name it. */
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
    }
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
  | { do: "comment"; id: ItemId; text: string }
  /** How it is said to stand: work, put off, or ended and how. */
  | { do: "state"; id: ItemId; is: Exclude<State, "ended"> }
  /**
   * Everything it waits on, the whole of it each time, and nothing for none. A member is somebody of the board, by the id or
   * by a label, with what it waits for from them; one that is there already needs no words.
   */
  | { do: "waits"; id: ItemId; on: Wait[] }
  /** Under a roadmap item, or under none. */
  | { do: "put"; id: ItemId; roadmap: ItemId | null }
  /** The open roadmap items in order; one that is left out follows. */
  | { do: "order"; roadmap: ItemId[] }
  /**
   * The board's lists in order, each by the key or the name of one it has or had, or a new name. `was` has the keys of
   * those the browser had, in order: when the board has others by now, the act is refused `lists_changed`.
   */
  | { do: "lists"; was: ListKey[]; lists: string[] }
  | { do: "rename-list"; list: ListKey; name: string }
  | { do: "hide-list"; list: ListKey }
  | { do: "unhide-list"; list: ListKey };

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
}

// ---------------------------------------------------------------------------------------------------------------------
// The person and the team's people. `me`, `invite`, `withdraw`, `remove` and `sign-out` are on master (work item 586).
// ---------------------------------------------------------------------------------------------------------------------

/** `me`, which asks nothing. `unauthenticated` for a browser that is signed in no more. */
export interface MeAnswer {
  account: Account & {
    /** The server's own name for it. A page says it with everything it asks, and is refused once another account is signed in. */
    id: string;
  };
  /** `stars` is what the person starred there, in their own order. Nobody else is told. */
  teams: { team_ref: string; team_name: string; person_id: PersonId; name: string; owner: boolean; stars: string[] }[];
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

/** `sign-out`. */
export interface SignOutAsk {
  everywhere: boolean;
}
export interface SignOutAnswer {
  signed_out: true;
}

/** `people`: who is in the team. What only the owner is told is absent for anyone else. */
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
}
export interface TeamPerson {
  person_id: PersonId;
  name: string;
  /** The team's owner, which everyone is told. */
  owner?: true;
  /** What they sign in with: for the owner, and for whoever invited them. */
  accounts?: (Account & { since: Time; invited_by?: By })[];
  /** The owner's. */
  labels?: string[];
  installations?: { principal_ref: string; human_label?: string; active: boolean; confirmed: boolean }[];
  removed?: true;
}
/** Somebody, or an installation that waits for the owner, by its label alone. */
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

/** `part-installation`, the owner's: the installation is a new person. */
export interface PartInstallationAsk {
  team_ref: string;
  principal_ref: string;
}
export interface PartInstallationAnswer {
  team_ref: string;
  principal_ref: string;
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

/** Every request by its name. */
export interface Requests {
  board: { asks: BoardAsk; answers: BoardAnswer };
  item: { asks: ItemAsk; answers: ItemAnswer };
  changes: { asks: ChangesAsk; answers: ChangesAnswer };
  search: { asks: SearchAsk; answers: SearchAnswer };
  act: { asks: ActAsk; answers: ActAnswer };
  me: { asks: Record<string, never>; answers: MeAnswer };
  star: { asks: StarAsk; answers: StarAnswer };
  "sign-out": { asks: SignOutAsk; answers: SignOutAnswer };
  people: { asks: PeopleAsk; answers: PeopleAnswer };
  invite: { asks: InviteAsk; answers: InviteAnswer };
  withdraw: { asks: WithdrawAsk; answers: WithdrawAnswer };
  remove: { asks: RemoveAsk; answers: RemoveAnswer };
  "join-persons": { asks: JoinPersonsAsk; answers: JoinPersonsAnswer };
  "part-installation": { asks: PartInstallationAsk; answers: PartInstallationAnswer };
  "confirm-list": { asks: ConfirmListAsk; answers: ConfirmListAnswer };
}

/** One example: a request and the whole envelope of its answer. A file of `examples/` has one or more, by what each shows. */
export type Example<Name extends keyof Requests = keyof Requests> = {
  [Of in Name]: { request: Of; asks: Requests[Of]["asks"]; answers: Envelope<Requests[Of]["answers"]> };
}[Name];
