// The frame around every page: where to go, what is being told, and what is open over it.

import { Outlet, useLocation, useNavigate } from "@tanstack/react-router";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { flushSync } from "react-dom";
import { PRODUCT } from "../product.ts";
import { coloursOf, NO_COLOURS, onFollowed } from "../core/followed.ts";
import { newWith, placeOn } from "../core/given.ts";
import { opened, see } from "../core/own.ts";
import { wordsOf } from "../core/kept.ts";
import { ofProject, onProject } from "../core/named.ts";
import { isDone, labelOf, nameOfProject, releaseName, requirementOf } from "../core/project.ts";
import { settledBy } from "../core/texts.ts";
import { inOrder } from "../core/view.ts";
import { formOf } from "./again.tsx";
import { useSaid } from "./focus.ts";
import { Follows } from "./followed.tsx";
import { asked, inSight, useAsks } from "./asks.ts";
import { PAGES, TopBar, useWhose } from "./bar.tsx";
import { Keys, useCommands, useKeys } from "./commands.tsx";
import { Conflict, Over } from "./over.tsx";
import { conflictKey } from "./drafts.ts";
import type { EntrySought } from "../core/timeline.ts";
import { Icon } from "./icons.tsx";
import { Hints } from "./hints.tsx";
import { useOnce } from "./once.ts";
import { SideBar } from "./side.tsx";
import { sideIsOver, useSide } from "./sidebar.ts";
import { ColoursContext, listName, PeopleContext, standWord } from "./looks.tsx";
import { goneFrom, goneTo, isOffered, read, useTelling } from "./stores.ts";
import { BUILD, NotLetIn, SignedOut, TeamContext, useAnother, useLastShown, useLine, useShown, useTeam, useWhole } from "./team.tsx";
import { useNoFileOpens, useNoStepLeft } from "./files.tsx";
import { useTabIcon } from "./picture.tsx";
import { useFollows, useTrial } from "./timeline.tsx";
import { UiContext, useOpenItem, useSetView, useQuery, useToProject, useUi, useView, useWhere, type AnswerSought, type Over as Open, type Ui, type Writing } from "./ui.tsx";

export function Shell() {
  const [over, setOver] = useState<Open>();
  const [writing, write] = useState<Writing>();
  const [sought, seek] = useState<string>();
  const [answer, seekAnswer] = useState<AnswerSought>();
  const [entry, seekEntry] = useState<EntrySought>();
  const ui = useMemo<Ui>(() => ({ over, setOver, writing, write, sought, seek, answer, seekAnswer, entry, seekEntry }), [over, writing, sought, answer, entry]);
  return <UiContext value={ui}><Frame over={over} /></UiContext>;
}

const none = () => [];

/**
 * The side bar while it is away: whether it is over the page now, what brings it and what puts it away again. The focus is never
 * left in it when it goes, nor on the button that brings it when it stays for good.
 */
function useDrawer() {
  const where = useSide();
  const isAway = where !== "beside";
  const [isOver, setOver] = useState(false);
  // Shown for good it is over nothing, and hidden once more it does not come by itself.
  if (isOver && !isAway) setOver(false);
  const out = isOver && isAway;
  const side = useRef<HTMLElement>(null);
  const menu = useRef<HTMLButtonElement>(null);
  const isIn = () => !!side.current?.contains(document.activeElement);
  const putAway = () => (setOver(false), menu.current?.focus());
  /** Somebody went somewhere, and goes on there. */
  const leave = () => {
    if (!out) return;
    setOver(false);
    if (isIn() || document.activeElement === document.body) document.getElementById("main")?.focus({ preventScroll: true });
  };
  // By a key or a command as well as by a press in it.
  const address = useLocation({ select: ({ href }) => href });
  useEffect(leave, [address]);
  useLayoutEffect(() => {
    const in_ = (what: string) => side.current?.querySelector<HTMLElement>(what);
    if (!isAway && document.activeElement === menu.current) in_(".turns")?.focus();
    if (isAway && !out && isIn()) menu.current?.focus();
    // A narrow window takes the button away from the one that is over the page.
    if (where === "narrow" && out && document.activeElement === in_(".turns")) in_(".team")?.focus();
  }, [where]);
  // A command that was chosen from it is done on the page, once the menu has given the focus back.
  useEffect(() => (out ? sideIsOver(() => (flushSync(() => {}), leave())) : undefined), [out]);
  // Wherever the focus is. Before the page's own keys, and after what holds a star, which Escape lets go of first.
  useEffect(() => {
    if (!out) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.repeat || event.isComposing || document.querySelector("dialog[open]")) return;
      event.preventDefault();
      event.stopPropagation();
      putAway();
    };
    // Nobody goes on with the keys behind it. A dialog that was opened from it gives the focus back.
    const onFocusIn = ({ target: to }: FocusEvent) => {
      if (to instanceof Element && !side.current?.contains(to) && !to.closest("dialog")) setOver(false);
    };
    document.addEventListener("keydown", onKeyDown, true);
    document.addEventListener("focusin", onFocusIn);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      document.removeEventListener("focusin", onFocusIn);
    };
  }, [out]);
  return { out, side, menu, bring: () => setOver(true), putAway, leave };
}

function Frame({ over }: { over: Open | undefined }) {
  const { again, line } = useTeam();
  const shown = useShown();
  const { state } = useLine();
  const isAnother = useAnother();
  const { page, item, release, project } = useWhere();
  const { board, workspace } = useQuery();
  const looks = typeof (board ?? workspace) === "string";
  const colours = useSyncExternalStore(onFollowed, () => coloursOf(shown.team_ref));
  const isFollowing = useFollows();
  const hasFiles = useTrial("files") !== undefined;
  useNoFileOpens();
  useNoStepLeft();
  const { out, side, menu, bring, putAway, leave } = useDrawer();
  const commands = useCommands();
  // Once it is gone it comes back with the board read again, and never as it was.
  const [wasGone, setWasGone] = useState(false);
  const isGone = wasGone || state === "out" || isAnother;
  if (isGone && !wasGone) setWasGone(true);
  // Nothing is done on a board that is not shown.
  const [, putMenu] = useOnce("menu");
  const [, putKeys] = useOnce("keys");
  useKeys(isGone ? none : commands, item, (what) => (what === "menu" ? putMenu : putKeys)());
  useNewBuild(over !== undefined);
  // What is chosen is chosen on the board, and for as long as it is there.
  const { choice } = useTeam().store;
  useEffect(() => (page === "board" ? () => choice.letGo() : undefined), [choice, page]);
  // As the page is drawn: what stands in its place has a title of its own, and it comes after this one is taken away.
  useLayoutEffect(() => {
    if (isGone) return;
    const open = item ? shown.byId.get(item) : undefined;
    const of = release === undefined ? undefined : shown.projects?.find((one) => (project ? one.id === project : one.releases?.some(({ id }) => id === release)));
    const its = of?.releases?.find(({ id, dropped }) => id === release && !dropped);
    const name = open ? `${open.key ?? (open.number || "New")} ${open.title}` : its ? `${of!.name} ${releaseName(its)}` : (project ? (nameOfProject(shown, project) ?? "Project") : PAGES[page]?.name);
    document.title = `${name} · ${shown.team_name}`;
    // A page that shows nothing of the board says nothing of it in its title either.
    return () => void (document.title = PRODUCT);
  }, [item, release, page, project, shown, isGone]);
  useTabIcon(shown.team_ref, !isGone);
  if (isGone) return line.isLetGo && !isAnother ? <NotLetIn team_ref={shown.team_ref} again={again} /> : <SignedOut again={again} />;
  return (
    <PeopleContext value={shown.people}>
    <ColoursContext value={isFollowing ? colours : NO_COLOURS}>
      <div className="app" data-files={hasFiles || undefined}>
        <a className="skip" href="#main">To the page</a>
        <SideBar out={out} bar={side} leave={leave} />
        {out && <div className="behind" onClick={putAway} />}
        <main id="main" tabIndex={-1}>
          <TopBar menu={menu} bring={bring} />
          <State />
          <Asked />
          <Follows />
          <div className={(item ?? release) !== undefined || ((page === "trello" || page === "jira") && looks) ? "stage has-beside" : "stage"}><Outlet /></div>
        </main>
        <Told />
        <Seeing />
        <Over commands={commands} />
        <Conflicts />
      </div>
    </ColoursContext>
    </PeopleContext>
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

/** What only an owner of the team can say, put before them wherever they are, until one of them has said it. */
function Asked() {
  const { team, page } = useWhere();
  const navigate = useNavigate();
  const asks = useAsks();
  const isEmpty = useLastShown().items.length === 0;
  // Home has it among what waits, once there is work on the board; the page of the people has the questions themselves.
  if (page === "people" || (page === "home" && !isEmpty) || !asks) return null;
  return (
    <p className="state-bar" role="status">
      <span>{asked(asks)}</span>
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

/** Marks what the person has seen, while the page is in sight: the comments of the work item that is open, what they were given with it, and the questions there or on the open project. */
function Seeing() {
  const { byId } = useShown();
  const { item, release, project } = useWhere();
  if (item && byId.has(item) && !item.startsWith("new-")) return <Opened key={item} id={item} />;
  // In a narrow window a release stands over the page, as a work item does.
  return project && release === undefined ? <OpenedProject key={project} project={project} /> : null;
}

function OpenedProject({ project }: { project: string }) {
  const whose = useWhose();
  const shown = useShown();
  // An answer on a requirement is read once that is open.
  const answered = (shown.replies ?? []).filter((one) => one.in === `projects/${project}`);
  const asked = (shown.asked ?? []).filter((one) => !one.in.startsWith("items/") && onProject(placeOn(shown, one.in) ?? "")?.project === project);
  const all = [...asked, ...answered].map((one) => `${one.in} ${one.version}`).join("\n");
  useEffect(() => inSight(() => all.split("\n").filter(Boolean).map((one) => one.split(" ")).forEach(([place = "", version = ""]) => opened(whose, place, [version]))), [whose, all]);
  return null;
}

function Opened({ id }: { id: string }) {
  const whose = useWhose();
  const { store } = useTeam();
  const whole = useWhole(id);
  const shown = useShown();
  const { you, people } = shown;
  const given = newWith(shown, id).join(" ");
  useEffect(() => (whole ? inSight(() => see(whose, [whole], you, store.isAsRead, people)) : undefined), [store, whose, whole, you, people]);
  // It is read once its texts are there.
  const isThere = !!whole;
  useEffect(() => (isThere ? inSight(() => opened(whose, id, given.split(" ").filter(Boolean))) : undefined), [whose, id, given, isThere]);
  return null;
}

/** What this person's act may have made true, or untrue: asked where they are, and on the project's page until it is answered. */
function ToSay() {
  const { store, act } = useTeam();
  const shown = useShown();
  const ui = useUi();
  const { page, project } = useWhere();
  const { toSay } = useTelling();
  // Its project is read for as long as it is asked: somebody may have answered, or have opened the work again.
  const projects = [...new Set(toSay.flatMap((one) => (one.store === store ? [onProject(one.id)!.project] : [])))].join();
  useEffect(() => {
    const ends = projects.split(",").filter(Boolean).map((id) => store.opened(ofProject(id)));
    return () => ends.forEach((end) => end());
  }, [store, projects]);
  const all = toSay.filter((one) => {
    const now = requirementOf(shown.pages, one.id)?.one;
    const its = shown.pages.get(onProject(one.id)!.project);
    // Its own page asks it already, and the page of all projects asks of every one.
    return one.store === store && !(page === "projects" && !project) && onProject(one.id)!.project !== project && !!now && !!its && ("done" in one.asks ? isDone(its, now) : !!now.doubt);
  });
  // What was done to many asks many things: they are on their project's page, and this says that they are.
  const of = projects.split(",").map((project) => [project, all.filter((one) => one.isOfSeveral && onProject(one.id)!.project === project)] as const);
  const many = of.filter(([, some]) => some.length > 1);
  const asked = all.filter((one) => !many.some(([, some]) => some.includes(one)));
  return (
    <>
      {many.map(([id, some]) => (
        <div key={id}>
          <p>What you did may change {some.length} requirements of {shown.projects?.find((one) => one.id === id)?.name}.</p>
          <OpenProject id={id} />
          <button type="button" className="plain" aria-label="Leave them for later" onClick={() => read.toSay(...some.map(({ id }) => id))}><Icon is="close" /></button>
        </div>
      ))}
      {asked.map(({ id, asks }) => {
        const { label, title } = asks.requirement;
        const done = "done" in asks;
        return (
          <div key={id} className="to-say">
            <p>{label && <b>{label}</b>} {title.text}<br />{done ? "Work that serves it is done. Does it hold now?" : "This may have changed it. Is it still so?"}</p>
            <span className="answers">
              <button type="button" className="plain" onClick={() => (read.toSay(id), act(done ? { do: "mark-requirement", id, is: "holds" } : { do: "same-requirement", id }))}>{done ? "It holds" : "Still so"}</button>
              <button type="button" className="plain" aria-haspopup="dialog" onClick={() => (read.toSay(id), ui.setOver({ is: "mark", id }))}>Say how it is</button>
              <button type="button" className="plain" aria-label={`Leave ${labelOf(asks.requirement)} for later`} onClick={() => read.toSay(id)}><Icon is="close" /></button>
            </span>
          </div>
        );
      })}
    </>
  );
}

/** What was done, with its undo, and what was refused, which stays until somebody has read it. */
function Told() {
  const { store } = useTeam();
  useShown();
  const open = useOpenItem();
  const { team, page: kind, item, project } = useWhere();
  // Each project's page is one of its own.
  const page = project ? `${kind}/${store.now(project)}` : kind;
  useEffect(() => goneTo(`${team}/${page}`), [team, page]);
  useEffect(() => goneFrom, []);
  const view = useView();
  const set = useSetView();
  const { done, refused: all, inForm } = useTelling();
  const { over, setOver } = useUi();
  const isSettling = done?.notice.act?.do === "edit" ? settledBy(done.notice.act) : undefined;
  // Why something was refused stands in the form it was written in, while that is open.
  const refused = all.filter(({ key }) => !inForm.includes(key));
  const alerts = useRef<HTMLDivElement>(null);
  // The button goes while the form is open that it stands for. The focus goes to the one that is there again, or to the page when there is none.
  const were = useRef<number[]>([]);
  useEffect(() => {
    if (inForm.length > 0) were.current = inForm;
    if (over || were.current.length === 0) return;
    const [key] = were.current;
    were.current = [];
    requestAnimationFrame(() => {
      if (document.activeElement !== document.body) return;
      (alerts.current?.querySelector<HTMLElement>(`[data-goes-on="${key}"]`) ?? document.querySelector<HTMLElement>(".beside") ?? document.getElementById("main"))?.focus({ preventScroll: true });
    });
  }, [over, inForm]);
  const [still, setStill] = useState(false);
  useEffect(() => {
    // What was done to several is a lot to take back: it stays until something else is told, or it is put away.
    if (!done || still || done.notice.several !== undefined) return;
    const timer = setTimeout(read.done, 6000);
    return () => clearTimeout(timer);
  }, [done, still]);
  const to = (id: string | undefined) => {
    const now = id && store.now(id);
    const on = now ? onProject(now) : undefined;
    // One that was not added is nowhere, but its project is.
    const requirement = on?.requirement?.startsWith("new-") ? undefined : on?.requirement;
    if (on && (on.project !== project || requirement)) return <OpenProject id={on.project} requirement={requirement} />;
    const known = now && store.shown?.byId.has(now) && now !== item ? now : undefined;
    return known && <button type="button" className="plain" onClick={() => open.go(known)}>Open it</button>;
  };
  return (
    <div className="told">
      <div ref={alerts} role="alert">
        {refused.map((one) => {
          const { key, store: its, notice } = one;
          // The page can stop offering the form after it was told that this was refused.
          const isOver = !!one.kept && !!its && !isOffered(its, notice);
          const kept = isOver ? undefined : one.kept;
          const written = isOver ? wordsOf(notice.act!) : one.written;
          const form = kept ? formOf(store, one) : undefined;
          return (
            <div key={key} className="refused">
              <div>
                <p>
                  {notice.kind === "refused" && <b>{notice.several ?? "This was not done"}{its === store ? "" : ` in ${its?.shown?.team_name}`}. </b>}
                  {notice.text} {kept}
                  {notice.kind === "refused" && its === store && <Which id={notice.id} />}
                </p>
                {written.length > 0 && <p>This is what you wrote. Copy it before you put this away.</p>}
                {written.map((text, at) => <pre key={at} tabIndex={0}>{text}</pre>)}
              </div>
              {/* Where the text went back to, or what is there in place of what could not be put back. Another refused act has changed
                  nothing, and its work item is where it was: that is not here when the answer came to another page. */}
              {form
                ? <button type="button" className="plain" aria-haspopup="dialog" data-goes-on={key} onClick={() => setOver(form)}>Go on with it</button>
                : its === store && (kept || notice.kind === "not undone" || (notice.page && notice.page !== `${team}/${page}`)) && to(notice.id)}
              <button type="button" className="plain" aria-label="I have read this" onClick={() => read.refused(key)}><Icon is="close" /></button>
            </div>
          );
        })}
      </div>
      <div role="status" onPointerEnter={() => setStill(true)} onPointerLeave={() => setStill(false)}>
        <ToSay />
        {done?.store === store && (
          <div>
            <p>
              {done.notice.text}
              {done.notice.back && done.notice.act?.do !== "order" && <Which id={done.notice.id} />}
            </p>
            {(done.notice.back || done.notice.id?.startsWith("new-")) && to(done.notice.id)}
            {done.notice.act?.do === "add-project" && <OpenProject name={done.notice.act.name} />}
            {isSettling && <button type="button" className="plain" aria-haspopup="dialog" onClick={() => (read.done(), setOver({ is: "texts", id: store.now(done.notice.id!), field: isSettling }))}>See the earlier ones</button>}
            {done.notice.order && <button type="button" className="plain" onClick={() => (read.done(), set(inOrder(view)))}>Show the board's order</button>}
            {/* The press leaves the cursor where it is: to leave a text is to write it, and then there is another message here. */}
            {done.notice.undo && <button type="button" className="plain" onMouseDown={(event) => event.preventDefault()} onClick={() => (read.done(), store.undo(done.notice.undo))}>Undo <Keys keys="z" /></button>}
            {done.notice.several !== undefined && <button type="button" className="plain" aria-label="Put this away" onClick={read.done}><Icon is="close" /></button>}
          </div>
        )}
      </div>
      <Hints />
      <p className="said" role="status">{useSaid()}</p>
    </div>
  );
}

/** The way to a project, or to a requirement on its page. One that was added just now is known by its name: no two of a team have one. */
function OpenProject({ name, id, requirement }: { name?: string; id?: string; requirement?: string | undefined }) {
  const to = useToProject();
  const project = useShown().projects?.find((one) => (id ? one.id === id : one.name === name))?.id;
  const go = () => {
    read.done();
    to(project!, requirement);
  };
  return project && <button type="button" className="plain" onClick={go}>Open it</button>;
}

/** Which work item was put back as it was, or was not changed, and where that is: nobody has to have it before them. */
function Which({ id }: { id: string | undefined }) {
  const { store } = useTeam();
  const shown = useShown();
  const item = id && shown.byId.get(store.now(id));
  const one = id && !item && requirementOf(shown.pages, store.now(id))?.one;
  if (one) return <span className="which"><span className="cut">{one.title.text}</span> <span className="quiet">{one.label}</span></span>;
  if (!item) return null;
  const where = standWord(item)?.toLowerCase() ?? (item.kind ? "on the roadmap" : `in ${listName(shown, item.list)}`);
  return <span className="which"><span className="cut">{item.title}</span> <span className="quiet">{where}</span></span>;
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
