// A board of another tool as it would look here, in trial (work item 758): its cards drawn by what draws the board, and beside them what does
// not come, who is who and who can read it then. Nothing is written by it, and nothing on it can be opened or moved.

import { useCallback, useEffect, useId, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { Navigate, useNavigate } from "@tanstack/react-router";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ask, Failed, inTurn, isNotLetIn, LOADS, sentence } from "../core/ask.ts";
import { arriving, canBeNew, count, differences, goals, isAlone, isMatched, listsOf, numbersOf, sent, shownOf, whoIsWho, type Said } from "../core/look.ts";
import { filesFirst, hangsSaid, linksSaid } from "../core/files-come.ts";
import type { Shown } from "../core/store.ts";
import { isBringing, isNotBringing } from "../core/followed.ts";
import { IN_TRIAL, trialEnded } from "../core/trials.ts";
import type { Column } from "../core/view.ts";
import type { ListThere, LookAnswer, LookAnswers, PersonThere } from "../shapes.ts";
import { Empty, isPlain } from "./bar.tsx";
import { About, ListName, useLong, useMore } from "./board.tsx";
import { isShared } from "../core/in-step.ts";
import { Choose, Pick } from "./dialog.tsx";
import { Icon } from "./icons.tsx";
import { called, ColoursContext, Face, ListMark, PeopleContext } from "./looks.tsx";
import { useOwns } from "./owners.tsx";
import { looksAgain, useShown, useTeam } from "./team.tsx";
import { useFollowed, useFromTrello } from "./from-trello.tsx";
import { FollowedPage, looksForFollowed, useToBoard } from "./followed.tsx";
import { NotOn, useTrial } from "./timeline.tsx";
import { useQuery, useUi, useWhere } from "./ui.tsx";

export function LookPage(): ReactNode {
  const { team } = useWhere();
  const { board } = useQuery();
  const on = useFromTrello();
  const isOn = useTrial("trello") !== undefined;
  const followed = useFollowed();
  const had = useRef(false);
  // Nothing on this page asks the server again by itself, as the timeline does with each change of the board: that it was turned off is asked for.
  useEffect(() => {
    const timer = setInterval(looksAgain, 60_000);
    return () => clearInterval(timer);
  }, []);
  if (isOn) had.current = true;
  if (!isOn) return had.current ? <NotOn page="trello" /> : <Navigate to="/$team/board" params={{ team }} replace />;
  // One that is here, or on its way, is looked at as it is and not as it would be.
  if (!on || typeof board !== "string" || followed?.boards.some(({ id }) => id === board)) return board === undefined ? <FollowedPage /> : <Navigate to="/$team/trello" params={{ team }} search={{}} replace />;
  return <Look key={`${team} ${board}`} board={board} />;
}

/** Why the page shows no new look, or a press brought nothing. */
interface Why {
  /** What matters most of it, before the rest. */
  first?: string;
  says: string;
  /** The server refused it, so that nothing was changed. */
  isRefusal?: true;
}

interface Asked {
  look?: LookAnswer;
  /** What was said so far, as the look that is shown has it. */
  answers: LookAnswers;
  failed?: Why | undefined;
  /** The board is not there for this team any more. */
  isGone?: boolean;
  /** So many cards are read already, of a board that takes its time. */
  cards?: number;
  isAsking: boolean;
  /** It was pressed to come, and the server has not answered. */
  isBringing?: boolean;
}

/** Why a press brought nothing: what comes is what somebody saw. */
const READ_AGAIN: Why = { first: "It was a while ago that this was read, so it is read from Trello again.", says: "Look at it once more, and then bring it." };

/** The lists here are others than those that it was shown with, and it cannot come so. */
const listsChanged = (name: string): Why => ({ first: "The lists on the board here have changed since you looked, so nothing has come yet.", says: `This is how ${name} would come now. Look at it once more, and then bring it.` });

/** The press was made, and no answer came: the server may have done it. */
const lost = (name: string): Why => ({ says: `No answer came, so this page cannot tell whether ${name} is on its way. It goes on asking. You can press again: nothing comes twice.` });

/** What was said in this tab, by whose it is, of which team and of which board: whoever comes back to the page goes on with it. */
const said = new Map<string, LookAnswers>();

/** The look, asked for again with each thing that somebody says of it. One that is refused leaves everything as it was. */
function useLook(board: string) {
  const { store: { team_ref }, refused, me } = useTeam();
  const whose = `${me.account.id} ${team_ref} ${board}`;
  const [asked, setAsked] = useState<Asked>({ answers: {}, isAsking: true });
  const [turn] = useState(inTurn);
  /** With what is asked for and not answered yet: two choices one after the other are both kept. */
  const wanted = useRef<LookAnswers>(said.get(whose) ?? {});
  const last = useRef<{ asked?: LookAnswers | undefined; shown?: LookAnswers }>({});
  /** What the server read, so that each choice is drawn from the same board and Trello is asked once. */
  const reading = useRef<string>(undefined);
  /** The look by what was read, or read anew where the server has that no more. */
  const lookNow = useCallback(async (answers: LookAnswers, isOver: () => boolean): Promise<LookAnswer | undefined> => {
    const said = { team_ref, ...(Object.keys(answers).length > 0 && { answers }) };
    while (!isOver()) {
      const by = reading.current;
      try {
        const look = await ask("look", { ...said, ...(by === undefined ? { board } : { reading: by }) }, AbortSignal.timeout(LOADS));
        if (!("still_reading" in look)) return (reading.current = look.reading), look;
        const { cards } = look.still_reading;
        setAsked((was) => ({ ...was, cards }));
      } catch (error) {
        if (by === undefined || !(error instanceof Failed && error.reason === "read_again")) throw error;
        if (reading.current === by) reading.current = undefined;
      }
    }
    return undefined;
  }, [team_ref, board]);
  const isAway = useRef(false);
  useEffect(() => ((isAway.current = false), () => void (isAway.current = true)), []);
  const toBoard = useToBoard();
  /** `because`: what is said over it until something else is asked for. */
  const send = useCallback((answers: LookAnswers, because?: Why) => {
    const isNews = turn();
    wanted.current = last.current.asked = answers;
    setAsked(({ failed: _, isGone: __, ...was }) => ({ ...was, isAsking: true, failed: because }));
    // One that a later choice has overtaken is not asked for again.
    lookNow(answers, () => isAway.current || wanted.current !== answers).then(
      (look) => {
        if (!look || !isNews()) return;
        last.current.shown = answers;
        if (last.current.asked === answers) last.current.asked = undefined;
        // One that comes after a later one was refused is what the page shows, and what the next choice goes on from.
        const isLast = !last.current.asked;
        if (isLast) said.set(whose, (wanted.current = answers));
        setAsked((was) => ({ look, answers, failed: was.failed, isAsking: !isLast }));
      },
      (error: unknown) => {
        if (error instanceof Failed && error.reason === "not_on") return trialEnded(team_ref, "trello");
        if (isNotLetIn(error)) return refused(error);
        if (last.current.asked !== answers) return;
        last.current.asked = undefined;
        // What is shown is what the next choice goes on from, also for whoever comes back.
        if (last.current.shown) said.set(whose, (wanted.current = last.current.shown));
        const isGone = error instanceof Failed && error.reason === "not_seen";
        setAsked((was) => ({ ...was, failed: { says: sentence(error), isRefusal: true }, isGone, isAsking: false }));
      },
    );
  }, [team_ref, whose, turn, refused, lookNow]);
  useEffect(() => send(wanted.current), [send]);
  const say = useCallback((change: (was: LookAnswers) => LookAnswers) => send(change(wanted.current)), [send]);
  /** Brings the board as the page shows it now. One that the server has not any more is read again, and is to be looked at first. */
  const bring = async (look: LookAnswer): Promise<void> => {
    const { left } = look.beside;
    const { shown = {} } = last.current;
    const files = look.beside.hangs?.files;
    // What the switch showed is the owner's word, also where they left it as it was.
    const answers: LookAnswers = { ...shown, ...(files && files.files > 0 && { files: files.comes }) };
    const archived = left.filter(({ why }) => why === "archived_cards").reduce((sum, { count }) => sum + count, 0);
    // Said before it is asked: the answer can be lost, and the board come all the same.
    isBringing(team_ref, board, archived);
    setAsked(({ failed: _, ...was }) => ({ ...was, isBringing: true }));
    try {
      await ask("bring", { team_ref, reading: look.reading, ...(look.beside.shown && { shown: look.beside.shown }), ...(Object.keys(answers).length > 0 && { answers }) }, AbortSignal.timeout(LOADS));
      said.delete(whose);
      looksForFollowed();
      if (!isAway.current) toBoard();
    } catch (error) {
      if (error instanceof Failed && error.code === "unavailable") {
        looksForFollowed();
        return setAsked((was) => ({ ...was, isBringing: false, failed: lost(nameOf(look)) }));
      }
      isNotBringing(team_ref, board);
      if (error instanceof Failed && error.reason === "not_on") return trialEnded(team_ref, "trello");
      if (isNotLetIn(error)) return refused(error);
      const isOld = error instanceof Failed && error.reason === "read_again";
      const because = isOld ? READ_AGAIN : error instanceof Failed && error.reason === "lists_changed" ? listsChanged(nameOf(look)) : undefined;
      setAsked((was) => ({ ...was, isBringing: false, isAsking: !!because, failed: because ?? { says: sentence(error), isRefusal: true } }));
      if (!because) return;
      if (isOld) reading.current = undefined;
      send(wanted.current, because);
    }
  };
  return { ...asked, say, bring, again: () => send(wanted.current) };
}

function Look({ board }: { board: string }) {
  const { look, answers, failed, isGone, cards, isAsking, isBringing: isSent, say, again, bring } = useLook(board);
  const ui = useUi();
  const shown = useMemo(() => look && shownOf(look.board), [look]);
  if (!look || !shown) {
    return (
      <div className="page" data-look="">
        <h1 className="said">Trello</h1>
        {failed ? <Empty icon="link" title="The board did not come."><p className="quiet" role="alert">{failed.says}</p>{isGone && <button type="button" className="first" onClick={() => ui.setOver({ is: "from-trello" })}>Look for it</button>}{!isGone && <button type="button" onClick={again}>Ask again</button>}</Empty>
          : <Empty icon="link" title="Reading the board on Trello…">{cards !== undefined && cards > 0 && <p className="quiet" role="status">{count(cards)} cards so far.</p>}</Empty>}
      </div>
    );
  }
  if (!look.beside.boards.some(({ comes }) => comes)) {
    return (
      <div className="page" data-look="">
        <h1 className="said">Trello</h1>
        <Empty icon="link" title="This board cannot come here.">{differences(look.beside).map(({ what }) => <p key={what}>{what}</p>)}</Empty>
      </div>
    );
  }
  return (
    <PeopleContext value={shown.people}>
      <AsBoard look={look} shown={shown} />
      <Beside look={look} shown={shown} answers={answers} say={say} failed={failed} isAsking={isAsking} isSent={isSent} bring={() => bring(look)} />
    </PeopleContext>
  );
}

const nameOf = ({ beside: { boards, tool } }: LookAnswer): string => boards.find(({ comes }) => comes)?.name ?? tool;

/** How many cards it shows, and how many of them are here since it was brought before. */
function howMany(cards: number, known: number): string {
  if (cards === 1) return `One card. It is ${known > 0 ? "here already" : "not on the board yet"}.`;
  const are = known === 0 ? "None of them is on the board yet." : known >= cards ? "All of them are here already." : known === 1 ? "One of them is here already." : `${count(known)} of them are here already.`;
  return `${count(cards)} cards. ${are}`;
}

function AsBoard({ look, shown }: { look: LookAnswer; shown: Shown }) {
  const root = useRef<HTMLDivElement>(null);
  const all = useMemo(() => arriving(shown, look.beside), [shown, look]);
  useMore(root, all.length, false);
  useLong(root, all.map(({ list }) => list.name).join("\n"), false);
  const cards = shown.items.length;
  const { known = 0 } = look.beside.boards.find(({ comes }) => comes) ?? {};
  return (
    <ColoursContext value={look.beside.colours}>
      <div className="board" data-look="">
        <h1 className="said">{nameOf(look)} as it will look here</h1>
        <div className="board-bar look-bar">
          <b>This is how {nameOf(look)} will look here</b>
          <span className="quiet count">{howMany(cards, known)}</span>
        </div>
        <div ref={root} className="lists as-columns" style={{ "--lists": all.length } as CSSProperties}>
          {all.map((column) => <Cards key={column.list.key} column={column} shown={shown} />)}
        </div>
      </div>
    </ColoursContext>
  );
}

/** A list and its cards, as the board draws them, and with nothing to press. */
function Cards({ column: { list, items }, shown }: { column: Column; shown: Shown }) {
  const box = useRef<HTMLDivElement>(null);
  const name = useId();
  const virtual = useVirtualizer({
    count: items.length,
    getScrollElement: () => box.current,
    estimateSize: (at) => 66 + 20 * Math.min(4, Math.ceil(items[at]!.title.length / 26)),
    getItemKey: (at) => items[at]!.id,
    overscan: 4,
  });
  return (
    <section className="column" data-list={list.key} aria-labelledby={name}>
      <header><ListMark shown={shown} list={list.key} /><ListName id={name} name={list.name} count={items.length} /></header>
      {/* Nothing in it takes the focus, so it does itself: a key scrolls it then. */}
      <div className="cards" ref={box} tabIndex={0} role="group" aria-labelledby={name}>
        <ul style={{ height: virtual.getTotalSize() }}>
          {virtual.getVirtualItems().map(({ index, key, start }) => (
            <li key={key} ref={virtual.measureElement} data-index={index} aria-setsize={items.length} aria-posinset={index + 1} style={{ transform: `translateY(${start}px)` }}>
              <div className="card"><About item={items[index]!} isChosen={false} under={undefined} waits={undefined} who={called(shown, items[index]!.assignee)} /></div>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

const Sentences = ({ of, files }: { of: Said[]; /** What stands behind the sentence about them. */ files?: ReactNode }) => <>{of.map(({ what, then }) => <li key={`${what} ${then}`}><b>{what}</b> {then}{what === "Files" && files && <> {files}</>}</li>)}</>;

interface Panel {
  look: LookAnswer;
  shown: Shown;
  answers: LookAnswers;
  say(change: (was: LookAnswers) => LookAnswers): void;
}

function Beside({ failed, isAsking, isSent = false, bring, ...panel }: Panel & { failed: Why | undefined; isAsking: boolean; isSent: boolean | undefined; bring: () => Promise<void> }) {
  const { look: { beside, board }, answers } = panel;
  const { team } = useWhere();
  const now = useShown();
  const navigate = useNavigate();
  const [isChoosing, setChoosing] = useState(false);
  const { tool, boards } = beside;
  const from = boards.find(({ comes }) => comes);
  const name = from?.name ?? tool;
  const { known = 0, cards = 0 } = from ?? {};
  const isYours = useOwns();
  const who = whoIsWho(beside, board.you, isYours);
  const joined = listsOf(beside, board);
  const { hangs = {} } = beside;
  // Where they can come, the part about them says what becomes of them.
  const left = hangs.files ? beside.left.filter(({ why }) => why !== "files") : beside.left;
  const turnsOn = <>They can come once “Files” is on for your team. <a href={`/app/${team}/people#${IN_TRIAL}`} onClick={(event) => isPlain(event) && (event.preventDefault(), void navigate({ to: "/$team/people", params: { team: team! }, hash: IN_TRIAL }))}>Turn it on</a></>;
  const first = hangs.files && filesFirst(hangs.files, tool);
  const links = linksSaid(hangs);
  // Where no file could come, the links stand among what is different.
  const hung = first ? [...hangsSaid(hangs, tool), ...(links ? [links] : [])] : [];
  const differs = [...numbersOf(beside, board), ...differences({ ...beside, left }, first ? undefined : links)];
  const comes = first !== undefined && hangs.files!.comes;
  const readers = now.people.filter(({ id, not_here }) => !not_here && !now.gone.includes(id)).length;
  const goes = useRef<HTMLHeadingElement>(null);
  // The button that opened them is gone, and whoever pressed it goes on at them.
  useEffect(() => void (isChoosing && goes.current?.focus()), [isChoosing]);
  // The button stays in sight while the text is scrolled: whoever presses it at the end of the text is shown what came of it.
  const alert = useRef<HTMLParagraphElement>(null);
  const wasSent = useRef(false);
  useEffect(() => {
    if (wasSent.current && !isSent) alert.current?.scrollIntoView({ block: "center" });
    wasSent.current = isSent;
  }, [isSent]);
  return (
    <aside className="beside look" aria-label="Before it comes">
      <div className="body" aria-busy={isAsking}>
        <h2 className="its-title">Bring {name} here?</h2>
        <p>{from?.workspace ? `Only this board of the workspace ${from.workspace} comes here.` : "Only this board comes here."} It follows {tool} after that: what changes there changes here, and Brigade changes nothing on {tool}.</p>
        {known > 0 && <p>{known === cards ? (known === 1 ? "Its one card is" : `All ${count(known)} of its cards are`) : known === 1 ? "One of its cards is" : `${count(known)} of its cards are`} here already, and {known === 1 ? "stays" : "stay"} as {known === 1 ? "it is" : "they are"}.</p>}
        {failed && <p ref={alert} role="alert">{failed.first && <><b>{failed.first}</b> </>}{failed.says}{failed.isRefusal && " Nothing was changed."}</p>}
        {joined && (
          <section>
            <h3>{joined.title}</h3>
            {joined.isOver && <p className="quiet small">A board here has at most {board.limits.lists} lists. No card is lost.</p>}
            <ul className="unfit">
              <Sentences of={joined.said} />
              {joined.isJoined && !isChoosing && !isMatched(beside, answers) && <li><button type="button" className="plain as-link" onClick={() => setChoosing(true)}>Choose others</button></li>}
            </ul>
          </section>
        )}
        {(isChoosing || isMatched(beside, answers)) && (
          <section>
            <h3 ref={goes} tabIndex={-1}>Where each list goes</h3>
            <ul className="who-is-who">{beside.lists.map((list) => <ListRow key={list.id} of={list} {...panel} />)}</ul>
          </section>
        )}
        {beside.people.length > 0 && (
          <section>
            <h3>Who is who</h3>
            {who.same && <p className="quiet small">{who.same}</p>}
            <ul className="who-is-who">{beside.people.map((person) => <PersonRow key={person.id} of={person} isOneOfTwo={isShared(person.name, beside.people)} {...panel} />)}</ul>
            {beside.people.flatMap(({ id, joins, person_id }) => {
              const into = now.people.find((one) => one.id === person_id)?.name;
              return joins && into ? <p key={id} className="small">With “Bring it here”, everything {joins} did and is assigned to goes to {person_id === board.you ? "you" : called(now, into)}. This cannot be undone.</p> : [];
            })}
            {isYours && !beside.people.some(({ joins }) => joins) && <p className="quiet small">You can change this later on the page Trello.</p>}
            {who.others && <p className="quiet small">{who.others}</p>}
          </section>
        )}
        {first && (
          <section className="files-come" aria-label="Files come too">
            <label>
              <span><b>Files come too</b><span className="its-files quiet small">{first}</span></span>
              <input type="checkbox" role="switch" checked={comes} aria-disabled={isAsking || isSent} onChange={() => isSent || panel.say((was) => ({ ...was, files: !comes }))} />
            </label>
            {hung.length > 0 && <ul className="unfit"><Sentences of={hung} /></ul>}
          </section>
        )}
        {differs.length > 0 && <section><h3>What is different here</h3><ul className="unfit"><Sentences of={differs} files={hangs.is_off && turnsOn} /></ul></section>}
        <section>
          <h3>Who can read it then</h3>
          {from?.public && (
            <p>
              <b>{name} is public on {tool}.</b> Anybody can read it there{from.commenters === "anybody" && <>, and anybody with a {tool} account can comment. Comments of people who are not on that board do not come here</>}.
            </p>
          )}
          <p>
            {readers === 1 ? "You and your coding sessions, and a copy lies on your computers." : `All ${count(readers)} people in ${now.team_name} and their coding sessions, and a copy lies on their computers.`} That goes for the whole
            board, also for what {tool} shows only to some. {comes ? `What is deleted on ${tool} later stays here, but for files: one that is removed there is removed here too. The files lie on Brigade’s server alone.` : `What is deleted on ${tool} later stays here.`}
          </p>
          <p>Your coding sessions read what is written on {tool}. The members of {name} can write there, and so can whoever has the mail address that {tool} gives each of them for it.</p>
          <p>Brigade looks for a password by the word before it, as in “password: …”. One that it does not find comes with its text.{comes && " It does not look into files."}</p>
          <p className="quiet small">Brigade is on that {tool} board as a member. It sees only the boards it was added to. Take it off there, and it reads nothing more.</p>
        </section>
      </div>
      <footer>
        {/* What comes is what is shown: while a choice is on its way there is nothing to press. */}
        <button type="button" className="first" aria-disabled={isAsking || isSent} onClick={() => isAsking || isSent || void bring()}>Bring it here</button>
        <button type="button" className="plain" onClick={() => void navigate({ to: "/$team/board", params: { team } })}>Not now</button>
      </footer>
    </aside>
  );
}

const NEW = "";
function ListRow({ of, look, shown, answers, say }: Panel & { of: ListThere }) {
  const { beside, board } = look;
  const all = goals(board, beside, of, answers);
  const isOwn = isAlone(beside, of);
  const here = board.lists.find(({ key }) => key === of.to);
  const is = !here ? <span className="quiet">does not come</span> : isOwn ? <><Icon is="add" />new here</> : <><ListMark shown={shown} list={here.key} /><span className="cut">{here.name}</span></>;
  return (
    <li>
      <span className="cut" title={of.name}>{of.name}</span>
      <Choose name={`Where ${of.name} goes`} is={is}>
        {(at, close) => (
          <Pick
            label={`Where ${of.name} goes`} hint="Find a list…" at={at} close={close} chosen={isOwn ? NEW : here?.key}
            options={[...(canBeNew(board, beside, of) ? [{ key: NEW, name: "A new list here", mark: <Icon is="add" /> }] : []), ...all.map(({ list: { key, name } }) => ({ key, name, mark: <ListMark shown={shown} list={key} /> }))]}
            pick={(key) => say((was) => ({ ...was, lists: sent(look, was.lists ?? {}, of.id, all.find(({ list }) => list.key === key)?.goes ?? "new") }))}
          />
        )}
      </Choose>
    </li>
  );
}

const NOBODY = "";
/** `isOneOfTwo`: somebody else in the list has the name too. */
function PersonRow({ of, isOneOfTwo, look: { board }, say }: Panel & { of: PersonThere; isOneOfTwo: boolean }) {
  const now = useShown();
  const people = now.people.filter(({ id }) => !now.gone.includes(id));
  const here = of.here ? people.find(({ id }) => id === of.person_id) : undefined;
  const is = !of.here ? <span className="quiet">not in the team</span> : <span className="cut">is {of.person_id === board.you ? "you" : (called(now, here?.name) ?? "somebody of the team")}</span>;
  const isToSay = isOneOfTwo && of.username !== "";
  const who = isToSay ? `${of.name} (${of.username})` : of.name;
  return (
    <li>
      <Face name={of.name} id={of.person_id} />
      <span className="who-there" title={of.username ? `${of.name}, ${of.username}` : of.name}>{of.name}{isToSay && <span className="quiet">, @{of.username}</span>}</span>
      <Choose name={`Who ${who} is`} is={is}>
        {(at, close) => (
          <Pick
            label={`Who ${who} is`} hint="Find somebody…" at={at} close={close} chosen={of.here ? of.person_id : NOBODY}
            options={[
              { key: NOBODY, name: "Not in the team" },
              ...people.map(({ id, name }) => ({ key: id, name: called(now, name) ?? name, mark: <Face name={name} id={id} />, ...(id === board.you && { hint: "you" }) })),
            ]}
            pick={(id) => say((was) => ({ ...was, people: { ...was.people, [of.id]: id } }))}
          />
        )}
      </Choose>
    </li>
  );
}
