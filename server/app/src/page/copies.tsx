// The work items that somebody copied from a space of Jira by a script before the space came (work item 836): what becomes of them, in the look
// before it comes and on the page Jira, and what an owner can say of those that are not clear.

import { Fragment, useId, useRef, useState, type ReactNode } from "react";
import { ask, LOADS } from "../core/ask.ts";
import { allHave, between, clearSaid, copiesRow, copiesSaid, differSaid, followNow, isTicked, noneNow, sameThen, SETTLE, severalSaid, ticked } from "../core/copies.ts";
import { askOf } from "../core/followed.ts";
import { count, type Said } from "../core/look.ts";
import type { BoardFollowed, CopiesHere, LookAnswers, SpaceLooked, UnclearCopy } from "../shapes.ts";
import { Dialog } from "./dialog.tsx";
import { useAct } from "./in-step.tsx";
import { Icon } from "./icons.tsx";
import { useTeam } from "./team.tsx";
import { useWhere } from "./ui.tsx";

const Sentence = ({ id, of: { what, then }, children }: { id?: string; of: Said; children?: ReactNode }) => <p id={id}><b>{what}</b> {then}{children}</p>;

const HEADING = "Copies that are here already";
/** As many rows show at first where there are more than one more. */
const AT_FIRST = 5;
/** Rows of which the first few show, and all of them for whoever asks. */
function Rows({ of, isOpen, open, about, children }: { of: readonly UnclearCopy[]; isOpen: boolean; open: () => void; about: string; children: (one: UnclearCopy) => ReactNode }) {
  const list = useRef<HTMLUListElement>(null);
  const isShort = !isOpen && of.length > AT_FIRST + 1;
  return (
    <>
      <ul className="its-rows" ref={list} tabIndex={-1} aria-labelledby={about}>{(isShort ? of.slice(0, AT_FIRST) : of).map((one) => <li key={one.id}>{children(one)}</li>)}</ul>
      {isShort && <button type="button" className="plain more" onClick={() => (open(), list.current?.focus())}>Show all {count(of.length)}<Icon is="open" /></button>}
    </>
  );
}

/** A work item here by its number, which opens it beside this page. */
function Opens({ of: { id, number, title } }: { of: UnclearCopy["here"][number] }) {
  const { team } = useWhere();
  return <a href={`/app/${team}/board/${id}`} target="_blank" rel="noopener noreferrer" title={title}>{number}</a>;
}
const There = ({ of: { key, title } }: { of: UnclearCopy }) => <span><span className="number">{key}</span> {title}</span>;

/** Those with another title. Without `say` nobody can say anything of them here. */
function Differ({ of, isHere, isBusy, say, lets }: { of: readonly UnclearCopy[]; isHere: boolean; isBusy: boolean; say?: ((which: string | "all" | "none") => void) | undefined; /** What sends the ticks, where that is its own press. */ lets?: ReactNode }) {
  const [isOpen, setOpen] = useState(false);
  const about = useId();
  const isAll = of.every(({ same }) => same);
  return (
    <div className="copies">
      <Sentence id={about} of={differSaid(of.length, isHere)} />
      <Rows of={of} isOpen={isOpen} open={() => setOpen(true)} about={about}>
        {(one) => {
          const said = <span><There of={one} /><span className="quiet small">{one.here.map((here) => <Fragment key={here.id}>Here <Opens of={here} /> is called “{here.title}”.</Fragment>)}</span></span>;
          return say ? <label><input type="checkbox" checked={one.same} aria-disabled={isBusy} onChange={() => isBusy || say(one.id)} /><span className={one.same ? "box done" : "box"} />{said}</label> : <div>{said}</div>;
        }}
      </Rows>
      {say && (lets || of.length > 1) && (
        <div className="acts">
          {lets}
          {of.length > 1 && <button type="button" aria-disabled={isBusy} onClick={() => isBusy || (setOpen(true), say(isAll ? "none" : "all"))}>{isAll ? "Tick none" : `Tick all ${count(of.length)}`}</button>}
        </div>
      )}
    </div>
  );
}

function Several({ of, isYours, again }: { of: readonly UnclearCopy[]; /** Whether whoever looks can settle it. */ isYours: boolean; /** What looks again, where it stands nowhere else. */ again?: ReactNode }) {
  const [isOpen, setOpen] = useState(false);
  const about = useId();
  return (
    <div className="copies">
      <Sentence id={about} of={severalSaid(of.length)} />
      <Rows of={of} isOpen={isOpen} open={() => setOpen(true)} about={about}>
        {(one) => <div><span><There of={one} /><span className="quiet small">{one.here.map((here, at) => <Fragment key={here.id}>{between(one.here.length, at)}<Opens of={here} /></Fragment>)} {allHave(one.here.length)}</span></span></div>}
      </Rows>
      {isYours && <p className="quiet small">{SETTLE}</p>}
      {again && <p>{again}</p>}
    </div>
  );
}

/** What becomes of them once the space is here, before who is who. */
export function CopiesLooked({ copies, there, isBusy, say, again }: { copies: CopiesHere; there: SpaceLooked; isBusy: boolean; say: (change: (was: LookAnswers) => LookAnswers) => void; again: () => void }) {
  const { differ, several } = copies;
  return (
    <section>
      <h3>{HEADING}</h3>
      <ul className="unfit">{copiesSaid(copies, there.releases > 0 ? there.releases_are : undefined).map((of) => <li key={of.what}><b>{of.what}</b> {of.then}</li>)}</ul>
      {differ.length > 0 && <Differ of={differ} isHere={false} isBusy={isBusy} say={(which) => say((was) => sameThen(was, differ, which))} />}
      {several.length > 0 && <Several of={several} isYours again={<button type="button" aria-disabled={isBusy} onClick={() => isBusy || again()}>Look again</button>} />}
    </section>
  );
}

/** The one line for them among what did not come. */
export function CopiesRow({ board, see }: { board: BoardFollowed; see: () => void }) {
  const row = copiesRow(board.space?.copies);
  return row && (
    <li>
      <div className="room">
        <Icon is="page" />
        <span className="change"><span className="title">{row.title}</span><span className="quiet small">{row.says}</span></span>
        <button type="button" aria-haspopup="dialog" onClick={see}>See which…</button>
      </div>
    </li>
  );
}

/** Which they are. What its last press did stands in it until somebody closes it, also when there is nothing more to settle, and no line for it either. */
export function Waiting({ board, isYours: mayPress, close }: { board: BoardFollowed; isYours: boolean; close: () => void }) {
  const { store: { team_ref } } = useTeam();
  const { differ = [], several = [], clear = 0 } = board.space?.copies ?? {};
  const notNow = mayPress ? noneNow(board) : undefined;
  const isYours = mayPress && !notNow;
  const title = copiesRow(board.space?.copies)?.title ?? HEADING;
  const [same, setSame] = useState<Record<string, string>>({});
  const [told, setTold] = useState<string>();
  const { isSent, failed, run } = useAct(() => undefined);
  const all = differ.map((one) => ({ ...one, same: isTicked(same, one) }));
  const chosen = ticked(all);
  const looks = (same: Record<string, string>) => {
    setTold(undefined);
    void run(async () => {
      // A large space takes longer than one answer: until it is read, the server says how far it is.
      for (;;) {
        const answer = await ask("follow-copies", { ...askOf(team_ref, board), same }, AbortSignal.timeout(LOADS));
        if ("still_reading" in answer) continue;
        setTold(followNow(answer.follow));
        return setSame((was) => Object.fromEntries(Object.entries(was).filter(([id]) => !(id in same))));
      }
    });
  };
  const again = isYours && <button type="button" aria-disabled={isSent} onClick={() => isSent || looks({})}>Look again</button>;
  const many = Object.keys(chosen).length;
  return (
    <Dialog label={title} close={close}>
      <h2>{title}</h2>
      {notNow && <p>{notNow}</p>}
      {clear > 0 && <><Sentence of={clearSaid(clear, isYours)} />{again && <p>{again}</p>}</>}
      {all.length > 0 && (
        <Differ
          of={all} isHere isBusy={isSent} say={isYours ? (which) => setSame((was) => sameThen({ same: was }, all, which).same!) : undefined}
          lets={<button type="button" className="first" aria-disabled={isSent || many === 0} onClick={() => isSent || many === 0 || looks(chosen)}>Let {count(many)} follow Jira</button>}
        />
      )}
      {several.length > 0 && <Several of={several} isYours={isYours} again={clear === 0 && again} />}
      <p className="quiet small" role="status">{isSent ? "Reading the space in Jira again." : told}</p>
      {failed && <p role="alert">{failed}</p>}
      <div className="acts"><button type="button" autoFocus onClick={close}>Close</button></div>
    </Dialog>
  );
}
