// Whether what is changed here and new work go to a space of Jira too, in trial (work items 837 and 838), and for an owner of the team how that begins
// and ends. It is offered only on a server whose operator lets it.

import { useEffect, useRef, useState } from "react";
import { ask, LOADS, sentence } from "../core/ask.ts";
import { askOf } from "../core/followed.ts";
import { ago } from "../core/from-trello.ts";
import { aKind, barOf } from "../core/in-step.ts";
import { dayOf } from "../core/project.ts";
import { goesTo, lacksSaid, needsSaid, type GoesTo } from "../core/to-jira.ts";
import type { BoardFollowed, EndsThere, MayWriteAnswer, TypeThere } from "../shapes.ts";
import { Choose, Dialog, Pick, type At } from "./dialog.tsx";
import { Given, useAsked, useNow } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { LetsThemGo, useAct } from "./in-step.tsx";
import { called } from "./looks.tsx";
import { useShown, useTeam } from "./team.tsx";

/** Has changes go there, and what ends here to these statuses. */
const lets = (team_ref: string, board: BoardFollowed, { done, dropped }: GoesTo) =>
  ask("write-back", { ...askOf(team_ref, board), is_on: true, done_to: done, ...(dropped !== undefined && { dropped_to: dropped }) }, AbortSignal.timeout(LOADS));

/** Has new work go there or not, and become that type of work. */
const newWork = (team_ref: string, board: BoardFollowed, is_on: boolean, new_as?: string) =>
  ask("new-work", { ...askOf(team_ref, board), is_on, ...(new_as !== undefined && { new_as }) }, AbortSignal.timeout(LOADS));

/** What is chosen there: the one that was sent, until the server says so. Another choice waits for that: it would take the first back. */
function useChoice<T>(said: T, key: (one: T) => string, sends: (to: T) => Promise<unknown>) {
  const { isSent, failed, run } = useAct(() => undefined);
  const now = key(said);
  const [sent, setSent] = useState<{ was: string; to: T }>();
  // Afterwards it is over: another owner may choose again what stood there before.
  if (sent && now !== sent.was) setSent(undefined);
  const waits = sent !== undefined && !failed && now === sent.was;
  const pick = (to: T) => {
    if (key(to) === now) return;
    setSent({ was: now, to });
    void run(() => sends(to));
  };
  return { is: waits ? sent.to : said, waits: isSent || waits, failed, pick };
}


export function ToJira({ board, isYours }: { board: BoardFollowed; isYours: boolean }) {
  const shown = useShown();
  const { store: { team_ref } } = useTeam();
  const [asks, setAsks] = useState<"to go" | "to stop">();
  const button = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  
  const { name, writes, paused, cut, only_reads, space } = board;
  const waits = writes && !cut && (paused ? `While ${name} is paused nothing goes there. What is changed here meanwhile goes once it goes on.` : barOf(board) && `They go to ${name} once Brigade may change work items there again.`);
  const goes = writes && !cut;
  // Both statuses go together.
  const { is: to, ...chooses } = useChoice(goesTo(board), (one) => (one ? `${one.done} ${one.dropped}` : ""), (to) => lets(team_ref, board, to!));

  const who = writes?.by === shown.you ? "You" : called(shown, shown.people.find(({ id }) => id === writes?.by)?.name) ?? "An owner of the team";
  const close = () => {
    setAsks(undefined);
    // The button is another one by then, in the same place, or there is none.
    requestAnimationFrame(() => (button.current ?? heading.current)?.focus());
  };
  return (
    <section aria-label="Changes made here">
      <h3 ref={heading} tabIndex={-1}>{waits ? "Changes made here wait" : goes ? `Changes made here go to ${name}` : "Changes made here stay here"}</h3>
      <p className="quiet">{waits || (goes ? `What is moved, written, assigned or ended here changes its work item there too, and everybody who can read that space there reads it. ${who} allowed it on ${dayOf(writes.since)}.`
        : writes ? `Nothing goes to Jira while ${name} is cut off, and what is changed here meanwhile stays here. Once the space is back, an owner of the team can let changes go there again.`
        : `A work item that is moved or commented on here keeps its place in Jira.${only_reads && isYours ? " This server may only read there. Before changes can go to Jira too, whoever runs it has to change that." : ""}`)}</p>
      {goes && !waits && writes.lacks?.includes("assign") && <p>Brigade may not assign work in {name}, so who has it stays here. An admin of the space can let it.</p>}
      {goes && !waits && to && <HowItEnds ends={space?.ends ?? []} to={to} waits={chooses.waits} pick={isYours ? chooses.pick : undefined} />}
      {chooses.failed && <p role="alert">{chooses.failed}</p>}
      {goes && !waits && <NewWork board={board} isYours={isYours} />}

      {isYours && (goes || (!cut && !only_reads && to)) && <p><button ref={button} type="button" aria-haspopup="dialog" onClick={() => setAsks(writes ? "to stop" : "to go")}>{writes ? "Stop sending changes…" : "Let them go to Jira…"}</button></p>}
      {asks === "to go" && <LetsGo board={board} close={close} />}
      {asks === "to stop" && <LetsThemGo board={board} isToGo={false} waits={Boolean(waits || board.held)} isRead={!paused && !cut} close={close} />}
    </section>
  );
}

const STAYS = "";
/** To which status there what ends here goes. Only an owner can `pick` another one. */
function HowItEnds({ ends, to, waits, pick }: { ends: readonly EndsThere[]; to: GoesTo; waits: boolean; pick: ((to: GoesTo) => void) | undefined }) {
  const nameOf = (id: string | undefined) => ends.find((end) => end.id === id)?.name;
  // After a start the server has not read yet which statuses there are.
  const isKnown = ends.length > 0;
  const row = (what: string, chosen: string | undefined, options: { key: string; name: string }[], picked: (id: string) => void) => {
    const is = nameOf(chosen) !== undefined ? `goes to ${nameOf(chosen)}` : chosen === undefined || isKnown ? "stays as it is there" : "goes to the status that was chosen";
    const label = `What is ${what.toLowerCase()}`;
    return (
      <li>
        <span className="cut">{what}</span>
        {pick && isKnown ? <Choose name={label} is={<span className="cut">{is}</span>} waits={waits}>{(at, close) => <Pick label={label} hint="Find a status…" at={at} close={close} chosen={chosen ?? STAYS} options={options} pick={picked} />}</Choose> : <span className="cut">{is}</span>}
      </li>
    );
  };
  const those = (is_dropped: boolean) => ends.filter((end) => end.is_dropped === is_dropped).map(({ id, name }) => ({ key: id, name }));
  return (
    <>
      <ul className="who-is-who">
        {row("Done here", to.done, those(false), (done) => pick?.({ ...to, done }))}
        {row("Dropped here", to.dropped, [...those(true), { key: STAYS, name: "Stays as it is there" }], (id) => pick?.({ ...to, dropped: id === STAYS ? undefined : id }))}
      </ul>
      {lacksSaid(ends, to).map((says) => <p key={says} className="quiet small">{says}</p>)}
    </>
  );
}

type NewAs = NonNullable<NonNullable<BoardFollowed["writes"]>["new_as"]>;
/** Whether new work goes there too, and what it becomes: an owner of the team says both apart from what changes here. */
function NewWork({ board, isYours }: { board: BoardFollowed; isYours: boolean }) {
  const { store: { team_ref } } = useTeam();
  const { name, new_work, writes } = board;
  const [asks, setAsks] = useState(false);
  const row = useRef<HTMLInputElement>(null);
  const stops = useAct(() => undefined);
  const { is: type, ...chooses } = useChoice<NewAs | undefined>(writes?.new_as, (one) => one?.id ?? "", (to) => newWork(team_ref, board, new_work !== undefined, to!.id));
  const may = !writes?.lacks?.includes("make");
  const says = !may ? `Brigade may not make work items in ${name}. An admin of the space can let it.` : new_work ? "Whoever adds something can still keep it here." : type ? "Whoever adds something can still put it there." : "Nobody has chosen yet what it becomes there.";
  const becomes = may && <Becomes board={board} type={type} waits={chooses.waits} pick={isYours ? chooses.pick : undefined} />;
  if (!isYours) return <><p className="quiet">New work {new_work ? "goes there too" : "stays here"}. {says}</p>{becomes}</>;
  const close = () => {
    setAsks(false);
    requestAnimationFrame(() => row.current?.focus());
  };
  // What goes there by now can always be stopped.
  const isOff = new_work ? stops.isSent : !may || !type || chooses.waits;
  // Turned on it asks first, because others read it then. To stop needs no question: what is there stays there.
  const press = () => !isOff && (new_work ? void stops.run(() => newWork(team_ref, board, false)) : setAsks(true));
  const failed = stops.failed ?? chooses.failed;
  return (
    <>
      <label className="switch-row new-work"><span>New work goes there too<span className="quiet small">{says}</span></span><input ref={row} type="checkbox" role="switch" aria-haspopup={new_work ? undefined : "dialog"} aria-disabled={isOff} checked={new_work !== undefined} onChange={press} /></label>
      {becomes}
      {failed && <p role="alert">{failed}</p>}
      {asks && type && <LetsNewWorkGo board={board} type={type} close={close} />}
    </>
  );
}

/** What type of work new work becomes there. Only an owner can `pick` another one. */
function Becomes({ board, type, waits, pick }: { board: BoardFollowed; type: NewAs | undefined; waits: boolean; pick: ((to: NewAs) => void) | undefined }) {
  // After a start the server has not read yet what it is called there.
  const is = <span className="cut">{type?.name ? aKind(type.name) : type ? "the type that was chosen" : "nothing yet"}</span>;
  return (
    <ul className="who-is-who">
      <li>
        <span className="cut">New work becomes</span>
        {pick ? <Choose name="What new work becomes" is={is} waits={waits}>{(at, close) => <Types board={board} chosen={type?.id} at={at} close={close} pick={pick} />}</Choose> : is}
      </li>
    </ul>
  );
}
function Types({ board, chosen, at, close, pick }: { board: BoardFollowed; chosen: string | undefined; at: At; close: () => void; pick: (to: NewAs) => void }) {
  const { store: { team_ref } } = useTeam();
  const [types, setTypes] = useState<TypeThere[]>();
  const [failed, setFailed] = useState<string>();
  useEffect(() => {
    const over = new AbortController();
    ask("new-work-there", askOf(team_ref, board), AbortSignal.any([over.signal, AbortSignal.timeout(LOADS)])).then(({ types }) => setTypes(types), (error) => over.signal.aborted || setFailed(sentence(error)));
    return () => over.abort();
  }, []);
  const options = (types ?? []).map(({ id, name, wants }) => ({ key: id, name, ...(wants.length > 0 && { hint: needsSaid(wants), isOff: true }) }));
  return <Pick label="What new work becomes" hint="Find a type…" at={at} close={close} chosen={chosen} options={options} {...(!types && { none: failed ?? "Asking Jira…" })} pick={(id) => pick({ id, name: types!.find((one) => one.id === id)!.name })} />;
}

function LetsNewWorkGo({ board, type: had, close }: { board: BoardFollowed; type: NewAs; close: () => void }) {
  const { store: { team_ref } } = useTeam();
  const { team_name } = useShown();
  // What is read here stays what it was asked.
  const [{ name }] = useState(board);
  const [type, setType] = useState(had);
  const { isSent, failed, run } = useAct((failed) => failed || close());
  const label = `Let new work go to ${name} too?`;
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      <p>Whatever somebody in {team_name} or their coding session adds from now on gets a work item there, unless they keep it here. Everybody who can read {name} in Jira reads it, and that can be your whole company. They also read what is written on it later.</p>
      <Becomes board={board} type={type} waits={isSent} pick={setType} />
      <p className="quiet small">Jira can mail people about it, and rules can start, as with each change. What is here already stays here, and can be put there one by one.</p>
      {failed && <p role="alert">{failed}</p>}
      <div className="acts">
        <button type="button" autoFocus onClick={close}>Not now</button>
        <button type="button" className="first" aria-disabled={isSent} onClick={() => void run(() => newWork(team_ref, board, true, type.id))}>Let it go there</button>
      </div>
    </Dialog>
  );
}

/** Asks an owner, once Brigade may change work items there. Until then it says who can let it, and goes on by itself. */
function LetsGo({ board, close }: { board: BoardFollowed; close: () => void }) {
  const { store: { team_ref } } = useTeam();
  // What is read here stays what it was asked.
  const [{ name, space }] = useState(board);
  const [to, setTo] = useState(() => goesTo(board)!);
  const [may, setMay] = useState(false);
  const { isSent, failed, run } = useAct((failed) => failed || close());
  const label = `Let changes go to ${name}?`;
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      <p className="said" role="status">{may ? "Brigade may change work items there. Read what that means." : ""}</p>
      {!may ? <MayNotYet board={board} close={close} may={() => setMay(true)} /> : (
        <>
          <p>What is moved, written, assigned or ended here from now on changes its work item there too. Everybody who can read {name} in Jira reads it, and that can be your whole company: also what the team’s coding sessions write, with the name of whoever they work for.</p>
          <p><b>Jira mails whoever watches a work item, reported it or has it,</b> at each change and each comment. A coding session that writes ten comments sends each of them ten mails. Rules that somebody made in Jira can start too.</p>
          <h3>How work ends there</h3>
          <HowItEnds ends={space?.ends ?? []} to={to} waits={isSent} pick={setTo} />
          <p><b>Jira can forbid a change,</b> or ask for something first. Then it stays here, and the work item says why.</p>
          <p className="quiet small">What was changed here before now does not go there, and files that are added here stay here. So does new work, unless whoever adds it puts it there. You can stop it at any time.</p>
        </>
      )}
      {failed && <p role="alert">{failed}</p>}
      <div className="acts">
        <button type="button" autoFocus onClick={close}>Not now</button>
        {may && <button type="button" className="first" aria-disabled={isSent} onClick={() => void run(() => lets(team_ref, board, to))}>Let them go there</button>}
      </div>
    </Dialog>
  );
}

function MayNotYet({ board, close, may }: { board: BoardFollowed; close: () => void; may: () => void }) {
  const { store: { team_ref } } = useTeam();
  const now = useNow();
  const [{ answer, at, failed }, setSeen] = useState<{ answer?: MayWriteAnswer; at: number; failed?: string }>({ at: 0 });
  useAsked("jira", close, board.id, (signal) => ask("may-write", askOf(team_ref, board), signal), (answer) => (answer.bar ? setSeen({ answer, at: Date.now() }) : may()), (failed) => setSeen((was) => ({ ...was, failed })));
  const seen = answer && ago(answer.seen_seconds * 1000 + Math.max(0, now - at));
  return (
    <>
      <div role="status">
        {!answer && !failed && <p className="quiet">Asking Jira…</p>}
        {answer?.bar === "key_only_reads" && <p>This server may only read there. Before changes can go to Jira too, whoever runs it has to change that.</p>}
        {answer?.bar === "board_only_reads" && (
          <div className="to-do">
            <p><b>Brigade may not change work items there yet.</b> An admin of the space can give it a role that may comment on them, move them and edit them: Space settings, then Access or People. Its address there:</p>
            <Given text={answer.account.address} />
            <p className="quiet small">Jira finds it as “{answer.account.name}”. Take that one, and no offer to invite an address.</p>
          </div>
        )}
      </div>
      {(answer || failed) && <p className="looks-for" role={failed ? "status" : undefined}><Icon is="waits" /><span>{failed ? <><b>{failed}</b> This page goes on looking.</> : <><b>It may not yet, seen {seen}.</b> This page goes on by itself, mostly within a minute.</>}</span></p>}
    </>
  );
}
