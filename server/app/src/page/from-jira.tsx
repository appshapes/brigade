// The way in for a space from Jira, in trial (work item 754): the owner says which one it is, lets Brigade into it there and puts a code into its
// description or behind its name, and then it shows up here by itself. The same window brings one back that Brigade could not open for a while.

import { useEffect, useRef, useState } from "react";
import { useNavigate } from "@tanstack/react-router";
import { ask, LOADS } from "../core/ask.ts";
import { askOf, canCome } from "../core/followed.ts";
import { isKey, noCodeYet } from "../core/from-jira.ts";
import { troubleSaid } from "../core/from-trello.ts";
import type { BoardFollowed, FromJiraAnswer } from "../shapes.ts";
import { Dialog } from "./dialog.tsx";
import { Given, useAsked, useFollowed, useNow } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { useAct } from "./in-step.tsx";
import { useShown, useTeam } from "./team.tsx";
import { useUi, useWhere } from "./ui.tsx";

/** So long after the last letter the key is asked for. */
const TYPED = 400;
/** So long after it somebody is told that what stands there can be no key. */
const RESTED = 2000;

/** For an owner whose team has a space here: the way to the next one. `inRow`: it stands beside the other buttons of the one space. */
export function BringAnother({ inRow = false }: { inRow?: boolean }) {
  const ui = useUi();
  const answer = useFollowed();
  if (!answer) return null;
  if (!canCome("jira", answer)) return <p className="quiet small another">A team can have {answer.most} spaces here at most.</p>;
  const button = <button type="button" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "from-jira" })}>Bring another space…</button>;
  return inRow ? button : <p className="another">{button}</p>;
}

interface Seen {
  answer?: FromJiraAnswer;
  /** When the answer came. */
  at: number;
  failed?: string;
  /** Whether the code is another than the one before it, which ended after its hour or with a restart of the server. */
  isNew?: boolean;
  /** The code and the address that were told last: for a key that is here already neither is told, and both stay where they stand. */
  told?: Pick<FromJiraAnswer, "account" | "code"> | undefined;
}

export function FromJira({ close, back }: { close: () => void; /** The one that is here and comes back. */ back?: Pick<BoardFollowed, "id" | "name" | "paused"> | undefined }) {
  const { store: { team_ref } } = useTeam();
  const { team_name } = useShown();
  const now = useNow();
  const [{ answer, at, failed, isNew, told }, setSeen] = useState<Seen>({ at: 0 });
  // What somebody typed here, and what of it is asked for. Until then the key is the server's.
  const [typed, setTyped] = useState<string>();
  const [key, setKey] = useState<string>();
  useEffect(() => {
    const timer = setTimeout(() => setKey(typed), TYPED);
    return () => clearTimeout(timer);
  }, [typed]);
  const isNone = !!typed?.trim() && !isKey(typed);
  const [isTold, setTold] = useState(false);
  useEffect(() => {
    if (!isNone) return setTold(false);
    const timer = setTimeout(() => setTold(true), RESTED);
    return () => clearTimeout(timer);
  }, [typed, isNone]);
  const [more, setMore] = useState(0);
  const wants = useRef(false);
  const had = useRef<string>(undefined);
  useAsked("jira", close, `${more} ${key}`,
    (signal) => ask("from-jira", { team_ref, ...(back ? { space: back.id } : wants.current ? { another: true } : key !== undefined && { key }) }, signal),
    (answer) => {
      const isOther = had.current !== undefined && had.current !== answer.code;
      if (answer.code) had.current = answer.code;
      wants.current = false;
      setSeen(({ isNew, told }) => ({ answer, at: Date.now(), isNew: answer.here ? !!isNew : !!answer.code && (isOther || !!isNew), told: answer.here ? told : answer }));
    },
    (failed) => setSeen((was) => ({ ...was, failed })));
  const another = () => {
    had.current = undefined;
    wants.current = true;
    setTyped(undefined);
    setKey(undefined);
    setMore((was) => was + 1);
  };
  const { space } = answer ?? {};
  const { account, code } = told ?? {};
  const { team } = useWhere();
  const navigate = useNavigate();
  const take = (board: string) => {
    close();
    void navigate({ to: "/$team/jira", params: { team }, search: { board } });
  };
  const brings = useAct((failed) => failed || close());
  const since = Math.max(0, Math.round((now - at) / 1000));
  const seconds = answer?.seen_seconds === undefined ? undefined : answer.seen_seconds + since;
  const trouble = failed ? [failed, "This page goes on looking."] : answer?.trouble && troubleSaid(answer.trouble, seconds, "Jira");
  const of = back?.name ?? answer?.key;
  const looks = trouble || (of && answer?.for_seconds !== undefined && noCodeYet(of, seconds, (answer.for_seconds + since) * 1000, !!back));
  const changed = isNew ? ["The code has changed.", "If the one from before is in Jira already, put this one in its place."] : undefined;
  const isNext = !back && !!useFollowed()?.boards.length;
  const taken = answer?.here;
  const label = back ? `Bring ${back.name} back` : isNext ? "Bring another Jira space here" : "Bring a Jira space here";
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      {!answer && !failed && <p className="quiet">Asking Jira…</p>}
      {answer?.most !== undefined && <p>Your team has {answer.most} spaces here, and there is no room for another. Let go of one on the page Jira first.</p>}
      {answer && !space && answer.most === undefined && (
        <>
          <p className="quiet its-site">This server works with the Jira at {answer.site}.</p>
          <ol className="to-do">
            {!back && <li>
              <p><label htmlFor="jira-key"><b>Say which space it is.</b> Its key in Jira, the letters in front of each number:</label></p>
              <input id="jira-key" className="its-key" type="text" autoFocus={!matchMedia("(hover: none), (max-width: 760px)").matches /* A phone's keyboard would stand over the steps. */} autoComplete="off" autoCapitalize="characters" spellCheck={false} value={typed ?? answer.key ?? ""} onChange={({ target }) => setTyped(target.value)} onBlur={() => setTold(isNone)} />
              <p className="quiet small" role="status">{isNone && isTold ? <><b>That cannot be a key.</b> In FERRY-41, the key is FERRY.</> : taken && <><b>{taken.name} is here already.</b> Type the key of another space.</>}</p>
            </li>}
            <li>
              <p><b>Let Brigade into it in Jira,</b> as you would a colleague: Space settings, then Access or People. A role that can only read is enough. If everybody on your Jira can open the space, there is nothing to do here.{account && " Its address there:"}</p>
              {account && <><Given text={account.address} /><p className="quiet small">Jira finds it as “{account.name}”. Take that one, and no offer to invite an address.</p></>}
            </li>
            <li>
              <p><b>Put this {back && "new "}code into its description or at the end of its name,</b> so that we know it is {back && "still "}yours: Space settings, then Details. An admin of the space can do that, or one of the whole Jira. You can take it out again once the space shows up here.</p>
              {code && <Given text={code} />}
              {back && <p className="quiet small">A code from before does not count.</p>}
              {changed && <p className="its-change" aria-hidden><b>{changed[0]}</b> {changed[1]}</p>}
              <p className="said" role="status">{changed ? `${changed[0]} It is ${code} now. ${changed[1]}` : ""}</p>
            </li>
          </ol>
        </>
      )}
      {!space && looks && <p className="looks-for" role={trouble ? "status" : undefined}><Icon is="waits" /><span><b>{looks[0]}</b> {looks[1]}</span></p>}
      {space && (
        <ul className="its-boards">
          <li>
            <span><b>{space.name},</b> {space.key}<br /><span className="quiet small">We saw your code in its {space.in_name ? "name" : "description"}, and you can take it out now. {back ? `${back.paused ? "The space is paused here as well. " : ""}What changed there meanwhile comes once you bring it back${back.paused ? " and press “Go on”" : ""}.` : "Nothing comes here before you bring it."}</span></span>
            {back
              ? <button type="button" className="first" aria-disabled={brings.isSent} onClick={() => void brings.run(() => ask("take-back", askOf(team_ref, { id: back.id, tool: "jira" }), AbortSignal.timeout(LOADS)))}>Bring it back</button>
              : <button type="button" className="first" aria-label={`See how it looks here: ${space.name}`} onClick={() => take(space.id)}>See how it looks here</button>}
          </li>
        </ul>
      )}
      {brings.failed && <p role="alert">{brings.failed}</p>}
      {space && answer?.administers && <p className="looks-for"><span className="in-full"><b>Brigade has the rights of an admin in this space, and on Jira’s Free plan everybody has them.</b> On that plan the code shows only that somebody who uses this Jira put it there, and not that they look after the space. Bring it {back && "back "}only if it is yours to share with {team_name}.</span></p>}
      {/* The seconds are not said to whoever hears the page, only what has come. */}
      <p className="said" role="status">{space ? `${space.name} is there.` : ""}</p>
      <footer className="its-end">
        {space && !back && <button type="button" className="plain" onClick={another}>It is another space</button>}
        <span className="space" />
        <button type="button" onClick={close}>Close</button>
      </footer>
    </Dialog>
  );
}
