// The frame around every page: where to go, what is being told, and what is open over it.

import { Outlet, useNavigate } from "@tanstack/react-router";
import { useEffect, useMemo, useState, type MouseEvent } from "react";
import { ask, sentence } from "../core/ask.ts";
import { inOrder } from "../core/view.ts";
import { Keys, useCommands, useKeys } from "./commands.tsx";
import { Conflict, Over } from "./over.tsx";
import { conflictKey, useWritten } from "./drafts.ts";
import { leaveNothing, read, useTelling } from "./stores.ts";
import { BUILD, SignedOut, TeamContext, useLine, useShown, useTeam } from "./team.tsx";
import { useTheme } from "./theme.ts";
import { UiContext, useOpenItem, useSetView, useView, useWhere, type Over as Open, type Page, type Ui, type Writing } from "./ui.tsx";

const PAGES: [Page, string][] = [["board", "Board"], ["roadmap", "Roadmap"], ["search", "Search"], ["lists", "Lists"], ["people", "People"]];

export function Shell() {
  const [over, setOver] = useState<Open>();
  const [writing, write] = useState<Writing>();
  const ui = useMemo<Ui>(() => ({ over, setOver, writing, write }), [over, writing]);
  return <UiContext value={ui}><Frame over={over} setOver={setOver} /></UiContext>;
}

function Frame({ over, setOver }: { over: Open | undefined; setOver: (over: Open | undefined) => void }) {
  const { me, again } = useTeam();
  const shown = useShown();
  const { state } = useLine();
  const { team, page, item } = useWhere();
  const navigate = useNavigate();
  const commands = useCommands();
  const { theme, next } = useTheme();
  useKeys(commands);
  useNewBuild(over !== undefined);
  useEffect(() => {
    const open = item ? shown.byId.get(item) : undefined;
    const name = open ? `${open.number || "New"} ${open.title}` : PAGES.find(([key]) => key === page)?.[1];
    document.title = `${name} · ${shown.team_name}`;
  }, [item, page, shown]);
  if (state === "out") return <SignedOut again={again} />;
  const go = (event: MouseEvent, to: Page) => {
    if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey) return;
    event.preventDefault();
    void navigate({ to: `/$team/${to}` as "/$team/board", params: { team } });
  };
  return (
    <div className={item ? "app has-beside" : "app"}>
      <a className="skip" href="#main">To the page</a>
      <nav aria-label="The board">
        <select aria-label="Team" value={team} onChange={({ target }) => void navigate({ to: "/$team/board", params: { team: target.value } })}>
          {me.teams.map(({ team_ref, team_name }) => <option key={team_ref} value={team_ref}>{team_name}</option>)}
        </select>
        <button type="button" className="first" onClick={() => setOver({ is: "add", roadmap: page === "roadmap" })}>Add <Keys keys="c" /></button>
        <ul>
          {PAGES.map(([key, name]) => (
            <li key={key}><a href={`/app/${team}/${key}`} aria-current={page === key ? "page" : undefined} onClick={(event) => go(event, key)}>{name}</a></li>
          ))}
        </ul>
        <span className="space" />
        <button type="button" className="plain" onClick={() => setOver({ is: "menu", items: false })}>Commands <Keys keys="mod+k" /></button>
        <button type="button" className="plain" onClick={() => setOver({ is: "keys" })}>Keys <Keys keys="?" /></button>
        <button type="button" className="plain" onClick={next}>{{ auto: "Dark or light: system", light: "Light", dark: "Dark" }[theme]}</button>
        <Account />
      </nav>
      <main id="main" tabIndex={-1}>
        <State />
        <Asked />
        <Outlet />
      </main>
      <Told />
      <Over commands={commands} />
      <Conflicts />
    </div>
  );
}

function Account() {
  const { me: { account } } = useTeam();
  const [error, setError] = useState("");
  const written = useWritten();
  const out = (everywhere: boolean) => () => void ask("sign-out", { everywhere }).then(
    () => {
      leaveNothing();
      location.reload();
    },
    (error) => setError(sentence(error)),
  );
  return (
    <details className="account">
      <summary>{account.name || account.address}</summary>
      <p className="quiet small">{account.address}</p>
      <a href="/app/sign-in">Add another account</a>
      {written.length > 0 && <p className="small">What you have written and not sent goes when you sign out.</p>}
      <button type="button" onClick={out(false)}>Sign out</button>
      <button type="button" onClick={out(true)}>Sign out everywhere</button>
      {error && <p role="alert">{error}</p>}
    </details>
  );
}

/** Says when what is on the page may be old, or when something has not reached the server. */
function State() {
  const { state } = useLine();
  const { unsent } = useShown();
  const [late, setLate] = useState(false);
  // An act that is answered soon is not worth a word.
  useEffect(() => {
    if (unsent === 0) return setLate(false);
    const timer = setTimeout(() => setLate(true), 3000);
    return () => clearTimeout(timer);
  }, [unsent]);
  if (state === "live" && !late) return null;
  const waits = unsent === 0 ? "" : unsent === 1 ? " One change of yours waits to be sent." : ` ${unsent} changes of yours wait to be sent.`;
  return <p className="state-bar" role="status">{state === "lost" ? "The server does not answer. This is what it said last, and it is asked again." : ""}{waits}</p>;
}

/** What only the team's owner can say, put before them wherever they are, until they have said it. */
function Asked() {
  const { me } = useTeam();
  const { people } = useShown();
  const { team, page } = useWhere();
  const navigate = useNavigate();
  const [asks, setAsks] = useState(0);
  const own = me.teams.find(({ team_ref }) => team_ref === team)?.owner ?? false;
  useEffect(() => {
    if (!own || page === "people") return;
    let left = false;
    const look = () => {
      if (document.visibilityState !== "visible") return;
      ask("people", { team_ref: team }).then(
        ({ waiting = [], move_done }) => left || setAsks(waiting.length + (move_done === false ? 1 : 0)),
        // The page of the people says what is wrong, when there is something.
        () => undefined,
      );
    };
    look();
    // A computer that joins can wait for the owner and change nothing that the board shows.
    const often = setInterval(look, 60_000);
    document.addEventListener("visibilitychange", look);
    return () => {
      left = true;
      clearInterval(often);
      document.removeEventListener("visibilitychange", look);
    };
  }, [own, team, page, people]);
  if (!own || page === "people" || asks === 0) return null;
  return (
    <p className="state-bar" role="status">
      {asks === 1 ? "One question about who is who waits" : `${asks} questions about who is who wait`} for you, the team's owner.{" "}
      <button type="button" onClick={() => void navigate({ to: "/$team/people", params: { team } })}>{asks === 1 ? "Answer it" : "Answer them"}</button>
    </p>
  );
}

const RELOADED = "brigade-reloaded";

/** The server has another build of the app: this page loads itself anew, and never over what would be lost with it. */
function useNewBuild(over: boolean): void {
  const { newer } = useLine();
  const { holds } = useTelling();
  useEffect(() => {
    if (!newer || over || holds) return;
    // Once for each build: a page that comes back as it was does not load itself for ever.
    if (sessionStorage.getItem(RELOADED) === BUILD) return;
    sessionStorage.setItem(RELOADED, BUILD);
    location.reload();
  }, [newer, over, holds]);
}

/** What was done, with its undo, and what was refused, which stays until somebody has read it. */
function Told() {
  const { store } = useTeam();
  const open = useOpenItem();
  const { item } = useWhere();
  const view = useView();
  const set = useSetView();
  const { done, refused } = useTelling();
  const [still, setStill] = useState(false);
  useEffect(() => {
    if (!done || still) return;
    const timer = setTimeout(read.done, 6000);
    return () => clearTimeout(timer);
  }, [done, still]);
  const to = (id: string | undefined) => {
    const now = id && store.now(id);
    const known = now && store.shown?.byId.has(now) && now !== item ? now : undefined;
    return known && <button type="button" className="plain" onClick={() => open.go(known)}>Open it</button>;
  };
  return (
    <div className="told">
      <div role="alert">
        {refused.map(({ key, store: its, notice, kept, written }) => (
          <div key={key} className="refused">
            <div>
              <p>
                {notice.kind === "refused" && <b>This was not done{its === store ? "" : ` in ${its?.shown?.team_name}`}. </b>}
                {notice.text} {kept}
              </p>
              {written.length > 0 && <p>This is what you wrote. Copy it before you put this away.</p>}
              {written.map((text, at) => <pre key={at} tabIndex={0}>{text}</pre>)}
            </div>
            {its === store && to(notice.id)}
            <button type="button" className="plain" aria-label="I have read this" onClick={() => read.refused(key)}>×</button>
          </div>
        ))}
      </div>
      <div role="status" onPointerEnter={() => setStill(true)} onPointerLeave={() => setStill(false)}>
        {done?.store === store && (
          <div>
            <p>{done.notice.text}</p>
            {done.notice.id?.startsWith("new-") && to(done.notice.id)}
            {done.notice.order && <button type="button" className="plain" onClick={() => (read.done(), set(inOrder(view)))}>Show the board's order</button>}
            {done.notice.undo && <button type="button" className="plain" onClick={() => (read.done(), store.undo())}>Undo <Keys keys="z" /></button>}
          </div>
        )}
      </div>
    </div>
  );
}

/** The first edit that somebody else's came before, whichever team's it is. */
function Conflicts() {
  const team = useTeam();
  const [first] = useTelling().conflicts;
  if (!first) return null;
  const { key, store, edit } = first;
  return (
    <TeamContext value={{ ...team, store, act: (act) => store.act(act) }}>
      <Conflict key={key} edit={edit} draft={conflictKey(store.team_ref, edit.id, key)} close={() => read.conflict(key)} />
    </TeamContext>
  );
}
