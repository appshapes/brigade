// The page Trello for a board that is here, in trial (work item 760): whether it is in step, what came, what is another here than there and
// what stayed there; how to pause it, and how to bring it back once Brigade was taken off it.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { ask, Failed, isNotLetIn, LOADS, sentence } from "../core/ask.ts";
import { clockOf } from "../core/followed.ts";
import { alsoThere, apartName, apartSaid, cameSaid, standsOf, stayed, staysSaid } from "../core/in-step.ts";
import { count } from "../core/look.ts";
import { nameThere, personThere } from "../core/elsewhere.ts";
import { dayOf } from "../core/project.ts";
import { trialEnded } from "../core/trials.ts";
import type { BoardFollowed, FollowedAnswer, Person } from "../shapes.ts";
import { Dialog } from "./dialog.tsx";
import { placeOfKnown } from "./elsewhere.tsx";
import { looksForFollowed } from "./followed.tsx";
import { Given, ListName, useNow, useSeen } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { called, Face, ListMark, Writer } from "./looks.tsx";
import { useShown, useTeam, When } from "./team.tsx";
import { useOpenItem, useWhere } from "./ui.tsx";

/** Asks the server for something of the owner's, and says what became of it. */
function useAct(done: (failed?: Failed) => void) {
  const { store: { team_ref }, refused } = useTeam();
  const [isSent, setSent] = useState(false);
  const [failed, setFailed] = useState<string>();
  const run = async (asks: () => Promise<unknown>) => {
    if (isSent) return;
    setSent(true);
    setFailed(undefined);
    try {
      await asks();
      done();
    } catch (error) {
      if (error instanceof Failed && error.reason === "not_on") return trialEnded(team_ref, "trello");
      if (isNotLetIn(error)) return refused(error);
      if (error instanceof Failed && (error.reason === "not_there" || error.reason === "not_shown")) done(error);
      setFailed(sentence(error));
    } finally {
      setSent(false);
      looksForFollowed();
    }
  };
  return { isSent, failed, run };
}

/** What is so, at the top, with what can be done about it. */
export function ItsState({ board, answer, isYours, lets }: { board: BoardFollowed; answer: FollowedAnswer; isYours: boolean; lets: ReactNode }) {
  const { store: { team_ref } } = useTeam();
  const shown = useShown();
  const now = useNow() + clockOf(team_ref);
  const [helps, setHelps] = useState<string>();
  const { id, name, paused } = board;
  const by = paused && (paused.by === shown.you ? "You" : called(shown, shown.people.find(({ id }) => id === paused.by)?.name));
  const stands = standsOf(board, answer, now, by, isYours);
  const back = useAct((failed) => setHelps(failed?.reason));
  const goesOn = useAct(() => undefined);
  const icon = { "in step": "check", asking: "waits", behind: "waits", paused: "waits", cut: "link" } as const;
  const look = { "in step": "its-state", asking: "its-state is-paused", behind: "its-state is-moving", paused: "its-state is-paused", cut: "its-state is-stopped" };
  const brings = () => back.run(() => ask("take-back", { team_ref, board: id }, AbortSignal.timeout(LOADS)));
  return (
    <div className={look[stands.is]}>
      <Icon is={icon[stands.is]} />
      <div>
        <h2 aria-live="polite">{stands.title}</h2>
        <p className={stands.is === "cut" ? undefined : "quiet small"}>{stands.says}</p>
        {(back.failed && !helps || goesOn.failed) && <p role="alert">{back.failed ?? goesOn.failed}</p>}
        {isYours && stands.is === "cut" && <p className="acts">{stands.back && <button type="button" className="first" aria-disabled={back.isSent} onClick={() => void brings()}>Bring it back</button>}{lets}</p>}
        {isYours && stands.is === "paused" && <p><button type="button" className="first" aria-disabled={goesOn.isSent} onClick={() => void goesOn.run(() => ask("pause", { team_ref, board: id, is_paused: false }, AbortSignal.timeout(LOADS)))}>Go on</button></p>}
      </div>
      {board.link && <a className="button" href={board.link} target="_blank" rel="noopener noreferrer">Open it on Trello <Icon is="out" /></a>}
      {helps && <BringsBack key={helps} board={id} name={name} isToShow={helps === "not_shown"} says={back.failed} isSent={back.isSent} again={() => void brings()} close={() => setHelps(undefined)} />}
    </div>
  );
}

/** Has it wait: what changes there meanwhile comes when it goes on. */
export function Pauses({ board: { id } }: { board: BoardFollowed }) {
  const { store: { team_ref } } = useTeam();
  const { isSent, failed, run } = useAct(() => undefined);
  return <><button type="button" aria-disabled={isSent} onClick={() => void run(() => ask("pause", { team_ref, board: id, is_paused: true }, AbortSignal.timeout(LOADS)))}>Pause</button>{failed && <span role="alert"> {failed}</span>}</>;
}

/** Who can let Brigade write there again. */
const MAY_LET = {
  key_only_reads: "Whoever runs this server can give it a key that writes.",
  board_only_reads: "An admin of that board on Trello can let Brigade change it.",
};

/** Whether what changes here goes there too, and for an owner of the team how that begins and ends. */
export function Changes({ board, isYours }: { board: BoardFollowed; isYours: boolean }) {
  const shown = useShown();
  const [asks, setAsks] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const { name, writes, paused, cut } = board;
  // A board that was cut off asks its owner anew once it is back, but for one that is only closed there.
  const isOver = cut !== undefined && cut.is !== "closed";
  const goes = writes && !isOver;
  const barred = goes && writes.bar && `Brigade may only read ${name} on Trello now, so nothing goes there. What is changed here meanwhile goes once it may write there again. ${MAY_LET[writes.bar]}`;
  const waits = goes && (cut ? `While ${name} is closed on Trello nothing goes there. What is changed here meanwhile goes once it is open again.` : paused ? `While ${name} is paused nothing goes there. What is changed here meanwhile goes once it goes on.` : barred);
  const by = writes && (writes.by === shown.you ? "You" : called(shown, shown.people.find(({ id }) => id === writes.by)?.name) ?? "An owner of the team");
  const close = () => {
    setAsks(false);
    // The button is another one by then, in the same place, or there is none.
    requestAnimationFrame(() => (button.current ?? heading.current)?.focus());
  };
  return (
    <section aria-label="Changes made here">
      <h3 ref={heading} tabIndex={-1}>{waits ? "Changes made here wait" : goes ? `Changes made here go to ${name}` : "Changes made here stay here"}</h3>
      <p className="quiet">{waits || (goes ? `What is moved, written or ended here changes its card there too, and everybody who can read that board there reads it. ${by} turned it on on ${dayOf(writes.since)}.` : writes ? `Nothing goes to Trello while ${name} is cut off, and what is changed here meanwhile stays here. Once the board is back, an owner of the team can let changes go there again.` : "A work item that is moved or commented on here keeps its place on Trello.")}</p>
      {isYours && (goes || !cut) && <p><button ref={button} type="button" aria-haspopup="dialog" onClick={() => setAsks(true)}>{writes ? "Stop sending changes…" : "Let them go to Trello…"}</button></p>}
      {asks && <LetsThemGo board={board} isToGo={!goes} waits={Boolean(waits || board.held)} close={close} />}
    </section>
  );
}

function LetsThemGo({ board: { id, name: called }, isToGo: now, waits, close }: { board: BoardFollowed; isToGo: boolean; /** That something can wait here to go there. */ waits: boolean; close: () => void }) {
  const { store: { team_ref } } = useTeam();
  // Another owner may press it meanwhile, and what is read here stays what it was asked.
  const [isToGo] = useState(now);
  const [name] = useState(called);
  const { isSent, failed, run } = useAct((failed) => failed || close());
  const label = isToGo ? `Let changes go to ${name}?` : `Stop sending changes to ${name}?`;
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      {isToGo ? (
        <>
          <p>What is moved, written, assigned or ended here from now on changes its card there too. Everybody who can read {name} on Trello reads it: also what your coding sessions write, with the name of whoever they work for.</p>
          <p><b>What ends here is archived there.</b> A release that ends many work items archives as many cards.</p>
          <p className="quiet small">What was changed here before now does not go there, and new work stays here. You can stop it at any time.</p>
        </>
      ) : <><p>What changes here stays here from now on. What went to Trello stays there, and what changes there goes on coming here.</p>{waits && <p>What waits here does not go there any more.</p>}</>}
      {failed && <p role="alert">{failed}</p>}
      <div className="acts">
        <button type="button" autoFocus onClick={close}>{isToGo ? "Not now" : "Go on sending them"}</button>
        <button type="button" className="first" aria-disabled={isSent} onClick={() => void run(() => ask("write-back", { team_ref, board: id, is_on: isToGo }, AbortSignal.timeout(LOADS)))}>{isToGo ? "Let them go there" : "Stop sending them"}</button>
      </div>
    </Dialog>
  );
}

/** What is to be done on Trello before it can be brought back: what the server missed there. */
function BringsBack({ board, name, isToShow, says, isSent, again, close }: { board: string; name: string; /** That it is this team's. */ isToShow: boolean; says: string | undefined; isSent: boolean; again: () => void; close: () => void }) {
  const { answer, failed, isNew, another } = useSeen(close, isToShow);
  const isShown = answer?.boards.some(({ id }) => id === board) ?? false;
  // The name did its work on another board, and this one needs one of its own.
  const isMissed = isToShow && answer !== undefined && !answer.word && !isShown;
  const [wasMissed, setWasMissed] = useState(false);
  useEffect(() => {
    if (isMissed) setWasMissed(true), another();
  }, [isMissed]);
  return (
    <Dialog label={`Bring ${name} back`} close={close}>
      <h2>Bring {name} back</h2>
      {says && !(isToShow && answer && !answer.word) && <p role="alert">{says}</p>}
      {!answer || isMissed ? <p className="quiet" role="status">{failed ?? "Asking Trello…"}</p> : isToShow && answer.word ? (
        <div className="to-do"><p><b>Make a list there with this name, as an admin of the board,</b> so that we know it is still yours. You can archive it once the board is back here.</p><ListName word={answer.word} isNew={isNew} missedOn={wasMissed ? name : undefined} /></div>
      ) : isToShow ? <p role="status"><b>We see that it is yours.</b> Press “Bring it back”.</p> : <div className="to-do"><p><b>Add Brigade to {name} on Trello,</b> as you would a colleague. Its address:</p><Given text={answer.mail_address} /></div>}
      <p className="quiet small">The cards are known, and nothing comes twice.</p>
      <div className="acts">
        <button type="button" onClick={close}>Close</button>
        <button type="button" className="first" aria-disabled={isSent} onClick={again}>Bring it back</button>
      </div>
    </Dialog>
  );
}

const Its = ({ name, count: many, children }: { name: string; count?: number | undefined; children: ReactNode }) => (
  <section aria-label={name}>
    <h3>{name}{many !== undefined && <span className="quiet"> {count(many)}</span>}</h3>
    {children}
  </section>
);

/** A work item, with what is to say of it under its title. */
function Row({ id, number, title, says, mark, end }: { id: string | undefined; number?: number | undefined; title: string; says: string; mark: ReactNode; end?: ReactNode }) {
  const open = useOpenItem();
  const words = <>{mark}<span className="change"><span className="title">{number !== undefined && <><span className="number">{number}</span> </>}{title}</span><span className="quiet small">{says}</span></span>{end && <span className="end quiet small">{end}</span>}</>;
  return <li>{id ? <a href={open.address(id)} data-id={id} onClick={(event) => open.click(event, id)}>{words}</a> : <div className="room">{words}</div>}</li>;
}

const AT_FIRST = 8;
/** The first of many, and all of them for whoever asks. */
function Some<T>({ of, children }: { of: readonly T[]; children: (one: T) => ReactNode }) {
  const [all, setAll] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  const isShort = !all && of.length > AT_FIRST + 1;
  return (
    <>
      <ul className="lines" ref={list} tabIndex={-1}>{(isShort ? of.slice(0, AT_FIRST) : of).map(children)}</ul>
      {isShort && <button type="button" className="plain more" onClick={() => (setAll(true), list.current?.focus())}>Show all {count(of.length)}<Icon is="open" /></button>}
    </>
  );
}

/** What is another here than there, what came, and what stayed there. */
export function ItsWork({ board: { id: board, apart: others = [], apart_count: many = 0, left = [], stays: kept = [] }, came: all = [] }: { board: BoardFollowed; came: FollowedAnswer["came"] }) {
  const shown = useShown();
  const came = all.filter((one) => one.board === board);
  const stays = stayed(left);
  // A roadmap item can have the number of a work item.
  const items = shown.items.filter(({ kind }) => !kind);
  const byNumber = new Map(items.map(({ number, id }) => [number, id]));
  // One that does not go there says why, and stands there alone.
  const here = items.flatMap((item) => {
    const says = [...new Set(kept.filter(({ number }) => number === item.number).map(staysSaid))];
    return says.length > 0 ? [{ item, says: says.join(" ") }] : [];
  });
  const apart = others.filter(({ number }) => !kept.some((one) => one.number === number));
  const apart_count = many - others.length + apart.length;
  const listOf = (id: string) => shown.byId.get(id)?.list;
  return (
    <>
      {here.length > 0 && (
        <Its name="Does not go to Trello" count={here.length}>
          <Some of={here}>{({ item, says }) => <Row key={item.id} id={item.id} number={item.number} title={item.title} says={says} mark={<ListMark shown={shown} list={item.list} />} />}</Some>
        </Its>
      )}
      {apart.length > 0 && (
        <Its name={apartName(apart)} count={apart_count}>
          <Some of={apart}>{(one) => <Row key={one.id} {...one} says={apartSaid(one)} mark={listOf(one.id) ? <ListMark shown={shown} list={listOf(one.id)!} /> : <Icon is="page" />} />}</Some>
          {apart_count > apart.length && <p className="quiet small">And {count(apart_count - apart.length)} more.</p>}
        </Its>
      )}
      {came.length > 0 && (
        <Its name="What came">
          <Some of={came}>{(one) => <Row key={`${one.id} ${one.at} ${one.what}`} {...one} says={`${nameThere(one.by, one.theirs) || "Somebody"} ${cameSaid(one)}`} mark={<Writer shown={shown} name={one.by} id={undefined} theirs={one.theirs} />} end={<When at={one.at} />} />}</Some>
        </Its>
      )}
      {stays.length > 0 && (
        <Its name="What did not come" count={stays.length}>
          <Some of={stays}>{({ key, card, title, says, isPassword }) => <Row key={key} id={card === undefined ? undefined : byNumber.get(card)} number={card} title={title} says={says} mark={<Icon is={isPassword ? "lock" : "page"} />} />}</Some>
        </Its>
      )}
    </>
  );
}

/** Who somebody there is here. It is said and changed on the page People, where whoever comes along is invited. */
export function WhoIsWho({ isYours }: { isYours: boolean }) {
  const shown = useShown();
  const { team } = useWhere();
  const theirs = shown.people.filter((person) => person.elsewhere?.some(({ tool }) => tool === "trello")).sort((a, b) => Number(!!a.not_here) - Number(!!b.not_here) || a.name.localeCompare(b.name));
  if (theirs.length === 0) return null;
  const is = (person: Person) => person.id === shown.you ? "is you" : person.not_here ? <span className="quiet">not in the team</span> : "in the team";
  return (
    <Its name="Who is who">
      <ul className="who-is-who">{theirs.map((person) => <li key={person.id}><Face name={person.name} id={personThere(shown.people, { tool: "trello", by: person.elsewhere!.find(({ tool }) => tool === "trello")!.id }) ?? person.id} /><span className="cut">{called(shown, person.name)}{alsoThere(person, "trello") && <span className="quiet">, {alsoThere(person, "trello")} on Trello</span>}</span><span>{is(person)}</span></li>)}</ul>
      {isYours && theirs.some(({ not_here }) => not_here) && <p className="quiet small"><a href={`/app/${team}/people#${placeOfKnown()}`}>On the page People</a> you invite whoever is not in the team, or say which of you they are.</p>}
    </Its>
  );
}
