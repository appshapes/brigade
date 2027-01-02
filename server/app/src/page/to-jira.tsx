// Whether what is changed here goes to a space of Jira too, in trial (work item 837), and for an owner of the team how that begins and ends. It is
// offered only on a server whose operator lets it.

import { useRef, useState } from "react";
import { ask, LOADS } from "../core/ask.ts";
import { askOf } from "../core/followed.ts";
import { ago } from "../core/from-trello.ts";
import { barOf } from "../core/in-step.ts";
import { dayOf } from "../core/project.ts";
import { goesTo, lacksSaid, type GoesTo } from "../core/to-jira.ts";
import type { BoardFollowed, EndsThere, MayWriteAnswer } from "../shapes.ts";
import { Choose, Dialog, Pick } from "./dialog.tsx";
import { Given, useAsked, useNow } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { LetsThemGo, useAct } from "./in-step.tsx";
import { called } from "./looks.tsx";
import { useShown, useTeam } from "./team.tsx";

/** Has changes go there, and what ends here to these statuses. */
const lets = (team_ref: string, board: BoardFollowed, { done, dropped }: GoesTo) =>
  ask("write-back", { ...askOf(team_ref, board), is_on: true, done_to: done, ...(dropped !== undefined && { dropped_to: dropped }) }, AbortSignal.timeout(LOADS));

const isSame = (one: GoesTo, other: GoesTo) => one.done === other.done && one.dropped === other.dropped;

/** `isOfMany`: it is one of several, and a row among them. */
export function ToJira({ board, isYours, isOfMany = false }: { board: BoardFollowed; isYours: boolean; isOfMany?: boolean }) {
  const shown = useShown();
  const { store: { team_ref } } = useTeam();
  const [asks, setAsks] = useState<"to go" | "to stop">();
  const button = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const chooses = useAct(() => undefined);
  const { name, writes, paused, cut, only_reads, space } = board;
  const waits = writes && !cut && (paused ? `While ${name} is paused nothing goes there. What is changed here meanwhile goes once it goes on.` : barOf(board) && `They go to ${name} once Brigade may change work items there again.`);
  const goes = writes && !cut;
  const said = goesTo(board);
  // What was chosen, until the server says so. Both choices go together, so another one waits for that: it would take the first back.
  const [sent, setSent] = useState<{ was: GoesTo; to: GoesTo }>();
  // Afterwards it is over: another owner may choose again what stood there before.
  if (sent && said && !isSame(said, sent.was)) setSent(undefined);
  const tells = sent && !chooses.failed && said && isSame(said, sent.was) ? sent.to : undefined;
  const to = tells ?? said;
  const pick = (to: GoesTo) => {
    if (!said || isSame(said, to)) return;
    setSent({ was: said, to });
    void chooses.run(() => lets(team_ref, board, to));
  };
  const who = writes?.by === shown.you ? "You" : called(shown, shown.people.find(({ id }) => id === writes?.by)?.name) ?? "An owner of the team";
  const close = () => {
    setAsks(undefined);
    // The button is another one by then, in the same place, or there is none.
    requestAnimationFrame(() => (button.current ?? heading.current)?.focus());
  };
  const canAsk = isYours && (goes || (!cut && !only_reads && to));
  const ends = goes && !waits && to && <HowItEnds ends={space?.ends ?? []} to={to} waits={chooses.isSent || tells !== undefined} pick={isYours ? pick : undefined} />;
  const window = asks === "to go" ? <LetsGo board={board} close={close} />
    : asks === "to stop" && <LetsThemGo board={board} isToGo={false} waits={Boolean(waits || board.held)} isRead={!paused && !cut} close={close} />;
  if (isOfMany) return (
    <li aria-label={`Changes to ${name}`}>
      <div className="room its-board">
        <span className="change">
          <span ref={heading} tabIndex={-1} className="title">{name}</span>
          <span className="quiet small">{waits || (goes ? `Changes go there too. ${who} allowed it on ${dayOf(writes.since)}.`
            : writes ? "Nothing goes there while Brigade cannot open it, and what is changed here meanwhile stays here. Once it is back, an owner of the team can let changes go there again."
            : `Changes stay here.${only_reads && isYours ? " This server may only read there. Whoever runs it can change that." : ""}`)}</span>
          {chooses.failed && <span role="alert" className="small">{chooses.failed}</span>}
        </span>
        {canAsk && <span className="acts"><button ref={button} type="button" aria-haspopup="dialog" aria-label={`${writes ? "Stop sending changes" : "Let them go to Jira"}: ${name}`} onClick={() => setAsks(writes ? "to stop" : "to go")}>{writes ? "Stop sending changes…" : "Let them go there…"}</button></span>}
      </div>
      {ends && <div className="its-ends">{ends}</div>}
      {window}
    </li>
  );
  return (
    <section aria-label="Changes made here">
      <h3 ref={heading} tabIndex={-1}>{waits ? "Changes made here wait" : goes ? `Changes made here go to ${name}` : "Changes made here stay here"}</h3>
      <p className="quiet">{waits || (goes ? `What is moved, commented on, ended or opened again here changes its work item there too, and everybody who can read that space there reads it. ${who} allowed it on ${dayOf(writes.since)}.`
        : writes ? `Nothing goes to Jira while ${name} is cut off, and what is changed here meanwhile stays here. Once the space is back, an owner of the team can let changes go there again.`
        : `A work item that is moved or commented on here keeps its place in Jira.${only_reads && isYours ? " This server may only read there. Before changes can go to Jira too, whoever runs it has to change that." : ""}`)}</p>
      {ends}
      {chooses.failed && <p role="alert">{chooses.failed}</p>}
      {canAsk && <p><button ref={button} type="button" aria-haspopup="dialog" onClick={() => setAsks(writes ? "to stop" : "to go")}>{writes ? "Stop sending changes…" : "Let them go to Jira…"}</button></p>}
      {window}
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
          <p>What is moved, commented on, ended or opened again here from now on changes its work item there too. Everybody who can read {name} in Jira reads it, and that can be your whole company: also what the team’s coding sessions write, with the name of whoever they work for.</p>
          <p><b>Jira mails whoever watches a work item, reported it or has it,</b> at each change and each comment. A coding session that writes ten comments sends each of them ten mails. Rules that somebody made in Jira can start too.</p>
          <h3>How work ends there</h3>
          <HowItEnds ends={space?.ends ?? []} to={to} waits={isSent} pick={setTo} />
          <p><b>Jira can forbid a move,</b> or ask for something first. Then the move stays here, and the work item says why.</p>
          <p className="quiet small">Titles, descriptions, tags and who has it stay here, and so does new work. What was changed here before now does not go there. You can stop it at any time.</p>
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
