// A board of another tool as it would look here, in trial (work item 758): its cards drawn by what draws the board, and beside them what does
// not come, who is who and who can read it then. Nothing is written by it, and nothing on it can be opened or moved.

import { useCallback, useEffect, useId, useMemo, useRef, useState, type CSSProperties, type MouseEvent, type ReactNode } from "react";
import { Navigate, useNavigate } from "@tanstack/react-router";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ask, Failed, inTurn, isNotLetIn, LOADS, sentence } from "../core/ask.ts";
import { arriving, canBeNew, count, differences, goals, isAlone, isMatched, listsOf, shownOf, whoIsWho, type Said } from "../core/look.ts";
import type { Shown } from "../core/store.ts";
import { trialEnded } from "../core/trials.ts";
import type { Column } from "../core/view.ts";
import type { ListThere, LookAnswer, LookAnswers, PersonThere } from "../shapes.ts";
import { Empty } from "./bar.tsx";
import { About, ListName, useLong, useMore } from "./board.tsx";
import { atOf, Pick, type At } from "./dialog.tsx";
import { Icon } from "./icons.tsx";
import { called, ColoursContext, Face, ListMark, PeopleContext } from "./looks.tsx";
import { looksAgain, useShown, useTeam } from "./team.tsx";
import { useFromTrello } from "./from-trello.tsx";
import { NotOn } from "./timeline.tsx";
import { useQuery, useUi, useWhere } from "./ui.tsx";

export function LookPage(): ReactNode {
  const { team } = useWhere();
  const { board } = useQuery();
  const on = useFromTrello();
  const had = useRef(false);
  // Nothing on this page asks the server again by itself, as the timeline does with each change of the board: that it was turned off is asked for.
  useEffect(() => {
    const timer = setInterval(looksAgain, 60_000);
    return () => clearInterval(timer);
  }, []);
  if (on && typeof board === "string") {
    had.current = true;
    return <Look key={`${team} ${board}`} board={board} />;
  }
  return had.current && !on ? <NotOn page="trello" /> : <Navigate to="/$team/board" params={{ team }} replace />;
}

interface Asked {
  look?: LookAnswer;
  /** What was said so far, as the look that is shown has it. */
  answers: LookAnswers;
  failed?: string | undefined;
  /** The board is not there for this team any more. */
  isGone?: boolean;
  /** So many cards are read already, of a board that takes its time. */
  cards?: number;
  isAsking: boolean;
}

/** What was said in this tab, by whose it is, of which team and of which board: whoever comes back to the page goes on with it. */
const said = new Map<string, LookAnswers>();

/** The look, asked for again with each thing that somebody says of it. One that is refused leaves everything as it was. */
function useLook(board: string) {
  const { store: { team_ref }, again: readAgain, me } = useTeam();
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
  const send = useCallback((answers: LookAnswers) => {
    const isNews = turn();
    wanted.current = last.current.asked = answers;
    setAsked(({ failed: _, isGone: __, ...was }) => ({ ...was, isAsking: true }));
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
        if (isNotLetIn(error)) return readAgain();
        if (last.current.asked !== answers) return;
        last.current.asked = undefined;
        // What is shown is what the next choice goes on from, also for whoever comes back.
        if (last.current.shown) said.set(whose, (wanted.current = last.current.shown));
        const isGone = error instanceof Failed && error.reason === "not_seen";
        setAsked((was) => ({ ...was, failed: sentence(error), isGone, isAsking: false }));
      },
    );
  }, [team_ref, whose, turn, readAgain, lookNow]);
  useEffect(() => send(wanted.current), [send]);
  const say = useCallback((change: (was: LookAnswers) => LookAnswers) => send(change(wanted.current)), [send]);
  return { ...asked, say, again: () => send(wanted.current) };
}

function Look({ board }: { board: string }) {
  const { look, answers, failed, isGone, cards, isAsking, say, again } = useLook(board);
  const ui = useUi();
  const shown = useMemo(() => look && shownOf(look.board), [look]);
  if (!look || !shown) {
    return (
      <div className="page" data-look="">
        <h1 className="said">Trello</h1>
        {failed ? <Empty icon="link" title="The board did not come."><p className="quiet" role="alert">{failed}</p>{isGone && <button type="button" className="first" onClick={() => ui.setOver({ is: "from-trello" })}>Look for it</button>}{!isGone && <button type="button" onClick={again}>Ask again</button>}</Empty>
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
      <Beside look={look} shown={shown} answers={answers} say={say} failed={failed} isAsking={isAsking} />
    </PeopleContext>
  );
}

const nameOf = ({ beside: { boards, tool } }: LookAnswer): string => boards.find(({ comes }) => comes)?.name ?? tool;

function AsBoard({ look, shown }: { look: LookAnswer; shown: Shown }) {
  const root = useRef<HTMLDivElement>(null);
  const all = useMemo(() => arriving(shown, look.beside), [shown, look]);
  useMore(root, all.length, false);
  useLong(root, all.map(({ list }) => list.name).join("\n"), false);
  const cards = shown.items.length;
  return (
    <ColoursContext value={look.beside.colours}>
      <div className="board" data-look="">
        <h1 className="said">{nameOf(look)} as it will look here</h1>
        <div className="board-bar look-bar">
          <b>This is how {nameOf(look)} will look here</b>
          <span className="quiet count">{cards === 1 ? "One card. It is not on the board yet." : `${count(cards)} cards. None of them is on the board yet.`}</span>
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

const Sentences = ({ of }: { of: Said[] }) => <>{of.map(({ what, then }) => <li key={what}><b>{what}</b> {then}</li>)}</>;

interface Panel {
  look: LookAnswer;
  shown: Shown;
  answers: LookAnswers;
  say(change: (was: LookAnswers) => LookAnswers): void;
}

function Beside({ failed, isAsking, ...panel }: Panel & { failed: string | undefined; isAsking: boolean }) {
  const { look: { beside, board }, answers } = panel;
  const { team } = useWhere();
  const { me } = useTeam();
  const now = useShown();
  const navigate = useNavigate();
  const [isChoosing, setChoosing] = useState(false);
  const { tool, boards } = beside;
  const from = boards.find(({ comes }) => comes);
  const name = from?.name ?? tool;
  const isYours = me.teams.find(({ team_ref }) => team_ref === team)?.owner ?? false;
  const who = whoIsWho(beside, board.you, isYours);
  const joined = listsOf(beside, board);
  const differs = differences(beside);
  const readers = now.people.filter(({ id }) => !now.gone.includes(id)).length;
  const why = useId();
  const goes = useRef<HTMLHeadingElement>(null);
  // The button that opened them is gone, and whoever pressed it goes on at them.
  useEffect(() => void (isChoosing && goes.current?.focus()), [isChoosing]);
  return (
    <aside className="beside look" aria-label="Before it comes">
      <div className="body" aria-busy={isAsking}>
        <h2 className="its-title">Bring {name} here?</h2>
        <p>{from?.workspace ? `Only this board of the workspace ${from.workspace} comes here.` : "Only this board comes here."} It follows {tool} after that. What changes there changes here, and Brigade changes nothing on {tool}.</p>
        {failed && <p role="alert">{failed} Nothing was changed.</p>}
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
            <ul className="who-is-who">{beside.people.map((person) => <PersonRow key={person.id} of={person} {...panel} />)}</ul>
            {who.others && <p className="quiet small">{who.others}</p>}
          </section>
        )}
        {differs.length > 0 && <section><h3>What is different here</h3><ul className="unfit"><Sentences of={differs} /></ul></section>}
        <section>
          <h3>Who can read it then</h3>
          {from?.public && (
            <p>
              <b>{name} is public on {tool}.</b> Anybody can read it there{from.commenters === "anybody" && <>, and anybody with a {tool} account can comment. Comments of people who are not on that board do not come here</>}.
            </p>
          )}
          <p>
            {readers === 1 ? "You and your coding sessions, and a copy lies on your computers." : `All ${count(readers)} people in ${now.team_name} and their coding sessions, and a copy lies on their computers.`} That goes for the whole
            board, also for what {tool} shows only to some. What is deleted on {tool} later stays here.
          </p>
          <p>Your coding sessions read what is written on {tool}. The members of {name} can write there, and so can whoever has the mail address that {tool} gives each of them for it.</p>
          <p>Brigade looks for a password by the word before it, as in “password: …”. One that it does not find comes with its text.</p>
          <p className="quiet small">Brigade is on that {tool} board as a member. It sees only the boards it was added to. Take it off there, and it reads nothing more.</p>
        </section>
      </div>
      <footer>
        <button type="button" className="first" aria-disabled="true" aria-describedby={why}>Bring it here</button>
        <button type="button" className="plain" onClick={() => void navigate({ to: "/$team/board", params: { team } })}>Not now</button>
        <p id={why} className="quiet small">So far you can only look. Nothing can be brought here yet.</p>
      </footer>
    </aside>
  );
}

/** A choice at the end of a line, and the window that it opens. */
function Choose({ name, is, children }: { name: string; is: ReactNode; children: (at: At, close: () => void) => ReactNode }) {
  const [at, setAt] = useState<At>();
  return (
    <>
      <button type="button" className="plain" aria-haspopup="dialog" onClick={(event: MouseEvent<HTMLButtonElement>) => setAt(atOf(event))}><span className="said">{name}: </span>{is}<Icon is="open" /></button>
      {at && children(at, () => setAt(undefined))}
    </>
  );
}

const NEW = "";
function ListRow({ of, look: { beside, board }, shown, answers, say }: Panel & { of: ListThere }) {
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
            pick={(key) => say((was) => ({ ...was, lists: { ...was.lists, [of.id]: all.find(({ list }) => list.key === key)?.goes ?? "new" } }))}
          />
        )}
      </Choose>
    </li>
  );
}

const NOBODY = "";
function PersonRow({ of, look: { board }, say }: Panel & { of: PersonThere }) {
  const now = useShown();
  const people = now.people.filter(({ id }) => !now.gone.includes(id));
  const here = of.here ? people.find(({ id }) => id === of.person_id) : undefined;
  const is = !of.here ? <span className="quiet">not in the team</span> : <span className="cut">is {of.person_id === board.you ? "you" : (called(now, here?.name) ?? "somebody of the team")}</span>;
  return (
    <li>
      <Face name={of.name} id={of.person_id} />
      <span className="cut" title={of.username ? `${of.name}, ${of.username}` : of.name}>{of.name}</span>
      <Choose name={`Who ${of.name} is`} is={is}>
        {(at, close) => (
          <Pick
            label={`Who ${of.name} is`} hint="Find somebody…" at={at} close={close} chosen={of.here ? of.person_id : NOBODY}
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
