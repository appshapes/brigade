// A project's page, which is its PRD: what it must do and which of it is true, with the order in which the rest is made.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type FormEvent, type ReactNode } from "react";
import { flushSync } from "react-dom";
import type { DecisionLine, Item, Project, Requirement } from "../shapes.ts";
import { oneLine } from "../core/acts.ts";
import { bareId, ofProject, ofRequirement, onProject } from "../core/named.ts";
import { comingOf, confirming, isToAnswer, listed, nextOf, released, releaseName, saidWith, standingOf, toConfirmTogether, underHeadings, type Standing } from "../core/project.ts";
import { countsOf, inWords, isAsked, roadmapOf, waitsOf } from "../core/view.ts";
import { useRefusedHere } from "./again.tsx";
import { useFocusBack } from "./back.ts";
import { Empty } from "./bar.tsx";
import { TwoTexts } from "./beside.tsx";
import { HowMuchChanged, WhatChanged } from "./changed.tsx";
import { asksYou } from "./decision.tsx";
import { Dialog } from "./dialog.tsx";
import { fromBoth, useDraft, useDraftOf } from "./drafts.ts";
import { Icon } from "./icons.tsx";
import { isUnkept, keyOf } from "./keeping.ts";
import { numbered, Title } from "./looks.tsx";
import { Marks } from "./marks.tsx";
import { countWords, Question, RequirementRow, Sign, type Wanted } from "./requirement.tsx";
import { Story, Write } from "./story.tsx";
import { PROJECT_NAME } from "./stores.ts";
import { useShown, useTeam } from "./team.tsx";
import { IsKept, Text, type At } from "./text.tsx";
import { ReleaseLinks, useToRelease } from "./release.tsx";
import { show, useOpenItem, useUi, useWhere } from "./ui.tsx";

/** A project whole, read now and whenever it changes. `null` when the board has none by that id. */
export function useProject(id: string | undefined): Project | null | undefined {
  const { store } = useTeam();
  useEffect(() => (id ? store.opened(ofProject(id)) : undefined), [store, id]);
  return useSyncExternalStore(store.subscribe, () => (!id ? undefined : store.isMissing(ofProject(id)) ? null : store.shown?.pages.get(id)));
}

export function ProjectPage(): ReactNode {
  const { project: id } = useWhere();
  const project = useProject(id);
  const { seek, seekAnswer } = useUi();
  useEffect(() => () => (seek(undefined), seekAnswer(undefined)), [id, seek, seekAnswer]);
  if (project === null) return <div className="page"><h1 className="said">No such project</h1><Empty icon="page" title="The board has no such project"><p className="quiet">The link may have lost its end on the way, or it leads to another team. Nothing is gone from this board.</p></Empty></div>;
  if (!project) return <div className="page"><h1 className="said">Project</h1><p className="quiet" role="status">Reading the project…</p></div>;
  return <Whole key={project.id} project={project} />;
}

type Only = Standing | "answer";
const SHOWN: Standing[] = ["holds", "in_part", "not_yet", "no_longer", "awaits", "unsaid", "dropped", "replaced"];

/** The line with the counts stays over what scrolls, in as many rows as it takes. Whatever is gone to comes to stand under it. */
function overRows(line: HTMLElement | null): (() => void) | undefined {
  const page = line?.closest<HTMLElement>(".page");
  if (!line || !page) return undefined;
  const over = () => void (page.style.scrollPaddingTop = `${line.offsetHeight}px`);
  // At once: a browser that is busy tells of the first size late, and the first key may be sooner.
  over();
  const looks = new ResizeObserver(over);
  looks.observe(line);
  return () => looks.disconnect();
}

interface Fold {
  isOpen: boolean;
  turn: () => void;
}
/**
 * A text of the project that is folded until somebody opens it. One that waits for somebody is never folded away: one that is not kept, was
 * refused, or was written twice at once. Whoever settled it there finds it open still, with the focus that they had in it.
 */
function useFold(id: string, field: "description" | "out_of_scope", isTwice: boolean, isFirst = false): Fold {
  const { store } = useTeam();
  const draft = useDraftOf(keyOf(store, id, field));
  const fromAll = useDraftOf(fromBoth(keyOf(store, id, field)));
  const waits = isTwice || isUnkept(field, draft) || !!fromAll?.text.trim();
  const [isTold, setTold] = useState(isFirst);
  useEffect(() => {
    if (waits && !isTold) setTold(true);
  }, [waits, isTold]);
  const isOpen = isTold || waits;
  return { isOpen, turn: () => setTold(!isOpen) };
}

/** Whoever pressed a link further down sees what is said at the top. */
const isSeen = (says: HTMLElement | null): void => says?.scrollIntoView({ block: "nearest" });

function Whole({ project }: { project: Project }) {
  const { store, act } = useTeam();
  const ui = useUi();
  const id = ofProject(project.id);
  const limits = store.projectLimits;
  const [at, setAt] = useState<At>();
  const [only, setOnly] = useState<Only>();
  const { requirements } = project;
  const fits = (one: Requirement) => !only || (only === "answer" ? isToAnswer(project, one) : standingOf(project, one) === only);
  const answers = requirements.filter((one) => isToAnswer(project, one)).length;
  // One that is answered goes from what is filtered, and what was the last leaves the filter with nothing.
  const isNone = !requirements.some(fits);
  // One that somebody adds is seen, whatever was filtered.
  const isAdding = requirements.some(({ id }) => id.startsWith("new-"));
  useEffect(() => {
    if (only && (isNone || isAdding)) setOnly(undefined);
  }, [only, isNone, isAdding]);
  // The one that somebody is at stays under them, whatever becomes of it: its row, and the focus in it.
  const focused = useRef<string>(undefined);
  const at_ = focused.current && bareId(store.now(focused.current));
  const some = requirements.filter((one) => fits(one) || one.id === at_);
  useLayoutEffect(() => {
    if (focused.current && document.activeElement === document.body) document.getElementById(bareId(store.now(focused.current)))?.focus({ preventScroll: true });
  });
  const opens = useFocusBack();
  // A way to one that the filter leaves out shows them all again, and goes to it then. One that is not here is said.
  const { sought, seek } = ui;
  const [lost, setLost] = useState<{ id: string; nth: number }>();
  useLayoutEffect(() => {
    const to = sought ? onProject(sought) : undefined;
    if (!to?.requirement || to.project !== project.id) return;
    const row = document.getElementById(to.requirement);
    if (!row && only && requirements.some(({ id }) => id === to.requirement)) return setOnly(undefined);
    if (row) {
      // One near the end of the page cannot come to its top, so where it stands does not say that it was meant.
      // The address can name a part of the page as well, which needs no ring.
      if (row.dataset.requirement) show(row);
      // With the heading over it, where it is the first there.
      (row.closest("li") ?? row).scrollIntoView();
      row.focus({ preventScroll: true });
    }
    setLost((had) => (row ? undefined : { id: to.requirement!, nth: (had?.nth ?? 0) + 1 }));
    seek(undefined);
  }, [sought, seek, only, requirements, project.id]);
  // A decision that was pressed is shown where it stands on this page, whatever was filtered.
  const [wanted, setWanted] = useState<Wanted>();
  const got = useCallback(() => setWanted(undefined), []);
  const want = useCallback((line: DecisionLine) => {
    const [kind, on = ""] = line.in.split("/");
    if (kind === "requirements" && !document.getElementById(on)) setOnly(undefined);
    setWanted({ in: line.in, version: line.version, from: document.activeElement });
  }, []);
  // From Home somebody comes to the answer that they opened there.
  const { answer, seekAnswer } = ui;
  useEffect(() => {
    const [kind, on = ""] = answer?.in.split("/") ?? [];
    if (!answer || !(kind === "projects" ? on === project.id : requirements.some(({ id }) => id === on))) return;
    if (kind === "requirements" && !document.getElementById(on)) setOnly(undefined);
    setWanted({ ...answer, from: document.activeElement });
    seekAnswer(undefined);
  }, [answer, seekAnswer, project.id, requirements]);
  // An address can name a requirement: the browser looked for it before it was here.
  useEffect(() => {
    const goes = () => location.hash && seek(ofRequirement(project.id, location.hash.slice(1)));
    goes();
    // Or it is typed over the one of this page, or pressed there. To what is there the browser went itself, and this is told later:
    // whoever is there still is shown it, and whoever is elsewhere by now stays there.
    const changes = ({ oldURL, newURL }: HashChangeEvent) => {
      if (oldURL.split("#")[0] !== newURL.split("#")[0]) return;
      const row = document.getElementById(location.hash.slice(1));
      if (row && (row !== document.activeElement || !row.dataset.requirement)) setLost(undefined);
      else goes();
    };
    addEventListener("hashchange", changes);
    return () => removeEventListener("hashchange", changes);
  }, [seek, project.id]);
  const pick = (is: Only, sign: ReactNode, words: string) => (
    <button key={is} type="button" aria-pressed={only === is} className={is === "answer" ? "plain to-answer" : "plain"} onClick={() => setOnly(only === is ? undefined : is)}>{sign}{words}</button>
  );
  const { last } = released(project);
  const next = nextOf(project.releases);
  // Both give way to what it must do. Where nothing is there yet that they could give way to, the first is what there is to read.
  const what = useFold(id, "description", !!project.text?.beside?.length, requirements.length === 0);
  const not = useFold(id, "out_of_scope", !!project.out_of_scope?.beside?.length);
  const fold = ({ isOpen, turn }: Fold, name: string) => <button type="button" className="plain" aria-expanded={isOpen} onClick={turn}><Icon is={isOpen ? "open" : "next"} />{name}</button>;
  return (
    <div
      className="page project"
      onFocus={({ target }) => {
        focused.current = target.closest<HTMLElement>("[data-requirement]")?.dataset.requirement;
        opens(target);
      }}
      // It went elsewhere, or somebody clicked on nothing. When a button goes, nothing else has it; a dialog gives it back.
      onBlur={({ relatedTarget }) => relatedTarget && !relatedTarget.closest("dialog") && (focused.current = undefined)}
      onPointerDown={() => (focused.current = undefined)}
      onClick={(event) => {
        const { target, metaKey, ctrlKey, shiftKey } = event;
        // Safari gives a link that is clicked no focus.
        if (!metaKey && !ctrlKey && !shiftKey && (target as Element).closest("a:is([data-id], [data-release])")) opens(target as Element);
        const to = (target as Element).closest('a[href^="#"]')?.getAttribute("href")?.slice(1);
        if (!to || metaKey || ctrlKey || shiftKey) return;
        const row = document.getElementById(to);
        if (!row) seek(ofRequirement(project.id, to));
        // The address has it already, so nothing tells of going there again.
        else if (row.dataset.requirement && location.hash === `#${to}`) {
          event.preventDefault();
          seek(ofRequirement(project.id, to));
        }
      }}
    >
      <div>
        {/* What this tab has can be older than the requirement, which is no longer lost when it comes. Each is said anew. */}
        {lost && !requirements.some(({ id }) => id === lost.id) && (
          <div key={lost.nth} ref={isSeen} role="alert" className="no-such">
            <p className="warn">This project has no such requirement. The link may have lost its end on the way.</p>
            <button type="button" className="plain" aria-label="I have read this" onClick={() => setLost(undefined)}><Icon is="close" /></button>
          </div>
        )}
        <header className="of-project" data-texts tabIndex={-1}>
          <h1 className="said">{project.name}</h1>
          {project.dropped && <p className="quiet">This project is dropped. <button type="button" onClick={() => act({ do: "drop-project", id, dropped: false })}>Take it up again</button></p>}
          <p className="quiet">{last.length > 0 && <>Released: <ReleaseLinks all={last} />. </>}{(typeof next === "number" || next.length > 0) && <span className="where-narrow">Next: {typeof next === "number" ? <a href={`#${COMING}`} className="quiet-link how-much" onClick={() => document.getElementById(COMING)?.focus()}>{next} releases</a> : <ReleaseLinks all={next} />}. </span>}<HowMuchChanged project={project} /></p>
          <UnsentName id={id} now={project.name} />
          <div className="two-folds">
            {fold(what, "What it is for")}
            {fold(not, "What it is not to do")}
          </div>
          {what.isOpen && (
            <div className="purpose">
              <TwoTexts id={id} field="description" />
              <Text id={id} field="description" text={project.text?.text ?? ""} at={at} setAt={setAt} label="What the project is for" limit={limits?.text}>
                {(text) => (text ? <Marks text={text} level={2} /> : <p className="quiet">Nobody has written yet what it is for.</p>)}
              </Text>
            </div>
          )}
          {not.isOpen && (
            <div className="scope">
              {/* Under the other text its button is too far away to say what this is. */}
              {what.isOpen && <h2>What it is not to do</h2>}
              <TwoTexts id={id} field="out_of_scope" />
              <Text id={id} field="out_of_scope" text={project.out_of_scope?.text ?? ""} at={at} setAt={setAt} label="What it is not to do" limit={limits?.out_of_scope}>
                {(text) => (text ? <Marks text={text} level={2} /> : <p className="quiet">Nothing is said to be out of scope.</p>)}
              </Text>
            </div>
          )}
          {/* Under what is written, which it would push down from above. A text that is not kept holds its fold open. */}
          {(what.isOpen || not.isOpen) && <IsKept id={id} />}
        </header>
        <div className="on-narrow"><Waits project={project} /></div>
        <div ref={overRows} className="tally" role="group" aria-label="Show only">
          <h2>What it must do</h2>
          {answers > 0 && pick("answer", null, `${answers} to answer`)}
          <div className="counts-of">
            {SHOWN.flatMap((is) => {
              const count = requirements.filter((one) => standingOf(project, one) === is).length;
              return count > 0 ? [pick(is, <Sign is={is} />, countWords(is, count))] : [];
            })}
          </div>
        </div>
        {requirements.length === 0 && (
          <Empty icon="check" title="What will be true when it is done?">
            <p className="quiet">Write down one thing that this project is to do. Each stands here with whether it is so already, and with the work that gets it there. “A ticket can be bought on the phone” would be one.</p>
            <button type="button" className="first" onClick={() => ui.setOver({ is: "add-requirement", project: project.id })}>Add the first requirement</button>
          </Empty>
        )}
        <Together project={project} show={only === "answer" ? undefined : () => setOnly("answer")} />
        {/* One list, and not one under each heading: a row that goes under another one would be another there, and what is being written in it lost. */}
        <ul className="needs">
          {underHeadings(some).flatMap(({ heading, requirements }, group) =>
            requirements.map((one, nth) => (
              <RequirementRow key={store.keyOf(ofRequirement(project.id, one.id))} project={project} one={one} want={want} got={got} {...(wanted?.in === `requirements/${one.id}` && { wanted })} heading={nth === 0 && (heading || group > 0) ? heading || "Under no heading" : undefined} />
            )))}
        </ul>
        {requirements.length > 0 && <button type="button" className="plain add-need" aria-haspopup="dialog" onClick={() => ui.setOver({ is: "add-requirement", project: project.id })}><Icon is="add" />Add a requirement</button>}
        <section id="comments" aria-label="Comments and history of the project" data-texts tabIndex={-1}>
          <h2>Comments and history <span className="quiet">{project.comments.length}</span></h2>
          <Story on={id} comments={project.comments} history={project.history} had={project.had} {...(wanted?.in === `projects/${project.id}` && { sought: wanted })} found={got} />
          <Write on={id} label="Comment on the project" draft={`${store.team_ref} ${id} comment`} most={limits?.comment} send={(text) => act({ do: "comment-project", id, text })} />
        </section>
      </div>
      <aside aria-label="Its work">
        <div className="on-wide"><Waits project={project} /></div>
        <ComesNext project={project} />
        <Goals project={project.id} isNoneSaid={!project.releases.some(({ published, dropped }) => !published && !dropped)} />
        <WhatChanged project={project} />
      </aside>
    </div>
  );
}

/** `of`: how many were asked about. One that was refused is not confirmed, and the others are. */
export const areConfirmed = (count: number, of: number, names: string): string => `${count < of ? `${count} of ${of}` : of === 2 ? "Both" : `All ${of}`} ${count === 1 ? "is" : "are"} confirmed for ${names}`;

/** What was said of several for a release that is out, which one answer can confirm. Each asks for itself as well. */
function Together({ project, show }: { project: Project; show: (() => void) | undefined }) {
  const { answerAll } = useTeam();
  return toConfirmTogether(project).filter(({ asked }) => asked.length > 1).map(({ releases, asked }) => {
    const names = releases.map(releaseName);
    // The focus goes to the first that it is about, when the button goes.
    // A filter can leave that out, and then to the filter.
    const toFirst = (preventScroll: boolean) => (document.getElementById(asked[0]!.id) ?? document.querySelector<HTMLElement>('.tally [aria-pressed="true"]'))?.focus({ preventScroll });
    const confirm = () => {
      toFirst(true);
      answerAll(asked.map(({ id, mark }) => confirming(ofRequirement(project.id, id), mark)), (count) => areConfirmed(count, asked.length, listed(names)));
    };
    return (
      <Question key={names.join()} words={<><b><ReleaseLinks all={releases} /> {names.length === 1 ? "is" : "are"} out.</b> {saidWith(names, asked)}. Is it so?</>}>
        <button type="button" onClick={confirm}>Yes, {asked.length === 2 ? "both" : `all ${asked.length}`} are so</button>
        {show && <button type="button" className="plain" onClick={() => (flushSync(show), toFirst(false))}>Look at each</button>}
      </Question>
    );
  });
}

export function Part({ name, id, icon, count, end, children }: { name: string; id?: string; icon?: "waits"; count?: ReactNode; end?: ReactNode; children: ReactNode }) {
  return (
    <section className="part" aria-label={name} id={id} tabIndex={id ? -1 : undefined}>
      <header>{icon && <Icon is={icon} />}<h2>{name} {count !== undefined && <span className="quiet">{count}</span>}</h2>{end}</header>
      {children}
    </section>
  );
}

const PARTS = [["settle", "To settle", undefined], ["now", "Now", "Nothing is in progress."], ["next", "Next", "Nothing is planned."], ["later", "Later", undefined]] as const;

const COMING = "comes-next";

/** What of the project is not out yet, each with how far its work is. */
function ComesNext({ project }: { project: Project }) {
  const shown = useShown();
  const to = useToRelease();
  const [isWhole, setWhole] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  const { all, first, rest } = comingOf(shown, project);
  if (all.length === 0) return null;
  const some = isWhole ? [...first, ...all.filter((one) => !first.includes(one))] : first;
  const showAll = () => {
    flushSync(() => setWhole(true));
    // The button is gone, and the focus goes on to the first that it showed.
    list.current?.querySelectorAll<HTMLElement>("a")[first.length]?.focus();
  };
  return (
    <Part name="Comes out next" id={COMING} count={all.length}>
      <ul className="lines goals" ref={list}>
        {some.map(({ release, counts }) => {
          const count = (release.planned ?? []).length;
          const words = count === 0 ? "No work is in it yet" : inWords(counts);
          const name = releaseName(release);
          return (
            <li key={release.id}>
              <a {...to(release.id)}>
                <span className="title one-line" title={release.elsewhere?.name ?? name}>{name}</span>
                <span className="far"><progress max={Math.max(1, count - counts.dropped)} value={counts.done} aria-label={words} /><span className="quiet small" aria-hidden="true">{words}</span></span>
              </a>
            </li>
          );
        })}
      </ul>
      {some.length < all.length && <button type="button" className="plain more" onClick={showAll}>{rest}<Icon is="open" /></button>}
    </Part>
  );
}

/** The project's part of the roadmap. */
function Goals({ project, isNoneSaid }: { project: string; /** Whether a part that has nothing says so: where it is said what comes out next, there is something. */ isNoneSaid: boolean }) {
  const shown = useShown();
  const open = useOpenItem();
  const { under, parts } = roadmapOf(shown);
  return PARTS.map(([part, name, none]) => {
    const items = parts[part].filter(({ in_project }) => in_project === project);
    if (items.length === 0 && !(none && isNoneSaid)) return null;
    return (
      <Part key={part} name={name} count={items.length || undefined}>
        {items.length === 0 ? <p className="nothing quiet">{none}</p> : (
          <ul className="lines goals">
            {items.map((goal) => {
              const all = under.get(goal.id) ?? [];
              const counts = countsOf(all);
              const words = all.length === 0 ? "Nothing under it" : inWords(counts);
              return (
                <li key={goal.id}>
                  <a href={open.address(goal.id)} data-id={goal.id} onClick={(event) => open.click(event, goal.id)}>
                    <span className="title"><span className="number">{numbered(goal)}</span> {goal.title}</span>
                    <span className="far"><progress max={Math.max(1, all.length - counts.dropped)} value={counts.done} aria-label={words} /><span className="quiet small" aria-hidden="true">{words}</span></span>
                  </a>
                </li>
              );
            })}
          </ul>
        )}
      </Part>
    );
  });
}

/** What of the project waits for something from the person who reads. */
function Waits({ project }: { project: Project }) {
  const shown = useShown();
  const open = useOpenItem();
  const waits = useMemo(() => {
    const work = shown.items.filter(({ in_project }) => in_project === project.id);
    const needed = work.flatMap((item: Item) => waitsOf(shown, item).flatMap((wait) => (!("member" in wait) || isAsked(wait) || wait.member_id !== shown.you ? [] : [{ item, key: `${item.id} ${wait.for}`, name: "for:", words: wait.for }])));
    const asked = (shown.asked ?? []).filter((one) => asksYou(shown, one)).flatMap(({ in: place, version, question }) => {
      const [kind, id] = place.split("/");
      const item = kind === "items" ? work.find((item) => item.id === id) : undefined;
      const requirement = kind === "requirements" ? project.requirements.find((one) => one.id === id) : undefined;
      return item || requirement || id === project.id ? [{ item, requirement, key: `${place} ${version}`, name: "asks:", words: question }] : [];
    });
    return [...asked, ...needed] as { item?: Item; requirement?: Requirement; key: string; name: string; words?: string }[];
  }, [shown, project]);
  if (waits.length === 0) return null;
  return (
    <Part name="Waiting on you" icon="waits" count={waits.length}>
      <ul className="lines">
        {waits.map(({ item, requirement, key, name, words }) => {
          const says = (
            <span className="change">
              {item ? <Title item={item}><span className="number">{numbered(item)}</span> {item.title}</Title> : <span className="title">{requirement ? <>{requirement.label && <><span className="number">{requirement.label}</span> </>}{requirement.title.text}</> : project.name}</span>}
              {words && <span className="small"><span className="quiet">{name}</span> {words}</span>}
            </span>
          );
          return (
            <li key={key}>
              {item ? <a href={open.address(item.id)} data-id={item.id} onClick={(event) => open.click(event, item.id)}>{says}</a>
                : requirement ? <a href={`#${requirement.id}`}>{says}</a>
                : <a href="#comments" onClick={() => document.getElementById("comments")?.focus()}>{says}</a>}
            </li>
          );
        })}
      </ul>
    </Part>
  );
}

/** Says of a name that was written in the window and is not on the board that it is there still. */
function UnsentName({ id, now }: { id: string; now: string }) {
  const { store } = useTeam();
  const { over, setOver } = useUi();
  const [typed, setTyped, was] = useDraft(keyOf(store, id, "title"));
  const name = oneLine(typed ?? "");
  // Somebody else can have given it that very name since.
  if (over?.is === "rename-project" || !name || name === was || name === now) return null;
  return (
    <Question words={<><b>The name “{name}” is not on the board.</b> The project is called “{now}”.</>}>
      <button type="button" aria-haspopup="dialog" onClick={() => setOver({ is: "rename-project", id })}>Go on with it</button>
      <button type="button" className="plain" onClick={({ currentTarget }) => (currentTarget.closest<HTMLElement>("[data-texts]")?.focus(), setTyped(undefined))}>Let go of it</button>
    </Question>
  );
}

/** Another name for a project. What is typed waits here until it is sent, and is here again when it was refused. */
export function RenameProject({ id, close }: { id: string; close: () => void }) {
  const { act, store } = useTeam();
  const name = useProject(onProject(id)?.project)?.name;
  const [typed, setTyped, was] = useDraft(keyOf(store, id, "title"), name);
  const first = useRef<HTMLInputElement>(null);
  const isChosen = useRef(false);
  const refused = useRefusedHere({ is: "rename-project", id });
  if (name === undefined) return null;
  const rename = (event: FormEvent) => {
    event.preventDefault();
    const is = oneLine(typed ?? name);
    if (!is) return first.current?.focus();
    refused.again();
    setTyped(undefined);
    if (is !== name) act({ do: "edit", id, title: { was, is } });
    close();
  };
  return (
    <Dialog label="Rename the project" close={close} tells={refused.tells} as="picker">
      {refused.why}
      <form className="what-for" onSubmit={rename}>
        <label htmlFor="project-name">What is it called?</label>
        <input
          ref={first} data-first id="project-name" type="text" autoFocus required autoComplete="off" maxLength={store.projectLimits?.name ?? 64} value={typed ?? name}
          // The first letter takes the place of the name, and of nothing when somebody comes back from another window.
          onFocus={({ target }) => isChosen.current || (target.select(), (isChosen.current = true))} onChange={({ target }) => setTyped(target.value === name ? undefined : target.value)}
        />
        <button type="submit" className="first">Rename the project</button>
      </form>
    </Dialog>
  );
}

/** A new project: its name, and the rest is written on its page. */
export function AddProject({ close }: { close: () => void }) {
  const { act, store } = useTeam();
  // One that was refused, or not sent, is there again.
  const [name = "", setName] = useDraft(`${store.team_ref} ${PROJECT_NAME}`);
  const first = useRef<HTMLInputElement>(null);
  const refused = useRefusedHere({ is: "add-project" });
  const add = (event: FormEvent) => {
    event.preventDefault();
    if (!oneLine(name)) return first.current?.focus();
    refused.again();
    setName(undefined);
    act({ do: "add-project", name: oneLine(name) });
    close();
  };
  return (
    <Dialog label="Add a project" close={close} tells={refused.tells} as="picker">
      {refused.why}
      <form className="what-for" onSubmit={add}>
        <label htmlFor="project-name">What is it called?</label>
        <input ref={first} data-first id="project-name" type="text" autoFocus required autoComplete="off" maxLength={store.projectLimits?.name ?? 64} value={name} onChange={({ target }) => setName(target.value)} />
        <button type="submit" className="first">Add the project</button>
      </form>
    </Dialog>
  );
}

