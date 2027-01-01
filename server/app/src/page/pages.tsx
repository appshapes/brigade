// The smaller pages: search in every text, the board's lists, and the team's people.

import { useNavigate } from "@tanstack/react-router";
import { Fragment, useCallback, useEffect, useMemo, useRef, useState, type FormEvent, type MouseEvent, type ReactNode } from "react";
import type { Found, FoundRequirement, InviteAnswer, Item, Line, PeopleAnswer, Person, TeamPerson } from "../shapes.ts";
import { ask, Failed, inTurn, sentence } from "../core/ask.ts";
import { keysOf, oneLine } from "../core/acts.ts";
import { wasUnsure } from "../core/called.ts";
import { andOf, cameWith, signsInAs, toolName } from "../core/elsewhere.ts";
import { placeOfKnown } from "./elsewhere.tsx";
import { dayOf } from "../core/project.ts";
import type { Shown } from "../core/store.ts";
import { hasWords, isOff, personNow, seenIn } from "../core/view.ts";
import { useRows } from "./aim.ts";
import { atOf, Pick, pressed, Sure, type At } from "./dialog.tsx";
import { Empty } from "./bar.tsx";
import { AsksToBring, useFollowed } from "./from-trello.tsx";
import { Icon } from "./icons.tsx";
import { ofRequirement } from "../core/named.ts";
import { called, Face, ItemMark, ListMark, NotConfirmed, numbered, signed, standWord, Title, whereWord, whose } from "./looks.tsx";
import { Excerpt, Marked, projectOf, useSearch } from "./over.tsx";
import { inFull, Sign } from "./requirement.tsx";
import { heardOwner } from "../core/owners.ts";
import { Owners, shortOf, useOwns } from "./owners.tsx";
import { TeamPicture } from "./picture.tsx";
import { TrialSwitches } from "./trials.tsx";
import { SessionsOf } from "./sayings.tsx";
import { looksAgain, useShown, useTeam, When } from "./team.tsx";
import { useOpenItem, useQuery, useToProject, useUi, useWhere, useWords } from "./ui.tsx";
import { placeOfThere } from "./who-is.tsx";

// Search

type Hit = { excerpt: Found | undefined } & ({ item: Item } | { id: string; one: FoundRequirement });

export function SearchPage(): ReactNode {
  const shown = useShown();
  const open = useOpenItem();
  const navigate = useNavigate();
  const { team, item: beside } = useWhere();
  const query = useQuery();
  const box = useRef<HTMLInputElement>(null);
  const hitsAt = useRef<HTMLUListElement>(null);
  const asked = typeof query.words === "string" ? query.words : "";
  const [words, type] = useWords(asked, (words) => {
    void navigate({ to: "/$team/search", params: { team }, search: (words ? { words } : {}) as never, replace: true });
  });
  const { found, more, moreRequirements, state } = useSearch(words);
  const onKeyDown = useRows(hitsAt, box, state === "asks");
  const byNumber = /^(#?\d+|[a-z]\w*-\d+)$/i.test(words.trim()) ? shown.items.filter((item) => hasWords(item, words)) : [];
  const hits: Hit[] = [
    ...byNumber.map((item) => ({ item, excerpt: undefined })),
    ...found.flatMap((hit): Hit[] => {
      const excerpt = hit.in === "title" ? undefined : hit;
      if (hit.requirement) return [{ id: hit.id, one: hit.requirement, excerpt }];
      const item = shown.byId.get(hit.id);
      return item && !byNumber.includes(item) ? [{ item, excerpt }] : [];
    }),
  ];
  const hasProjects = !!shown.projects?.length;
  const requirements = hits.filter((hit) => "one" in hit).length;
  const items = hits.length - requirements;
  const counted = (count: number, isMore: boolean, name: string) => count > 0 && `${count}${isMore ? " and more" : ""} ${name}${count === 1 ? "" : "s"}`;
  const all = requirements === 0 ? `${items}${more ? " and more" : ""}` : [counted(items, more, "work item"), counted(requirements, moreRequirements, "requirement")].filter(Boolean).join(", ");
  const hitOf = ({ item, excerpt }: { item: Item; excerpt: Found | undefined }) => (
    <li key={item.id}>
      <a href={open.address(item.id)} data-id={item.id} aria-current={beside === item.id || undefined} onClick={(event) => open.click(event, item.id)}>
        <span className="number">{numbered(item)}</span>
        <Title item={item}><Marked text={item.title} words={words} /></Title>
        <span className="in"><ItemMark shown={shown} item={item} /><span className="cut">{item.stands === "ended" ? "Ended" : standWord(item) ?? whereWord(shown, item)}</span></span>
        {excerpt && <Excerpt of={excerpt} words={words} />}
      </a>
    </li>
  );
  return (
    <div className="page" onKeyDown={onKeyDown}>
      <h1 className="said">Search</h1>
      <div className="search">
        <Icon is="search" />
        <input ref={box} type="search" autoFocus={!beside} aria-label={`Words in titles, descriptions and comments, or a number${hasProjects ? " or label" : ""}`} placeholder="Words in titles, descriptions and comments" value={words} onChange={({ target }) => type(target.value)} />
        {words && <button type="button" className="quiet-act" aria-label="Take the words away" title="Take the words away" onClick={() => (type(""), box.current?.focus())}><Icon is="close" /></button>}
      </div>
      <p role="status" className={words.trim() ? "quiet" : "said"}>
        {typeof state === "object" ? state.error : !words.trim() ? "" : state === "asks" ? "Searching…" : `${all} found`}
      </p>
      {!words.trim() && (
        <Empty icon="search" title={hasProjects ? "Search work items and requirements" : "Search everything anybody wrote"}>
          <p className="quiet">
            {hasProjects ? "Titles, descriptions and comments, whatever became of them. Every word has to be somewhere in the one work item or requirement." : "Titles, descriptions and comments, whatever became of the work item. Every word has to be somewhere in the work item."}
          </p>
        </Empty>
      )}
      {words.trim() && state !== "asks" && typeof state !== "object" && hits.length === 0 && (
        <Empty icon="search" title="Nothing has all of these words"><p className="quiet">Try fewer words, or the beginning of one.</p></Empty>
      )}
      <ul className="hits" ref={hitsAt}>
        {hits.map((hit) => "one" in hit ? <RequirementHit key={hit.id} {...hit} words={words} /> : hitOf(hit))}
      </ul>
    </div>
  );
}

/** A requirement among what was found: a press goes to it on its project's page. */
function RequirementHit({ id, one, excerpt, words }: { id: string; one: FoundRequirement; excerpt: Found | undefined; words: string }) {
  const shown = useShown();
  const { team } = useWhere();
  const to = useToProject();
  const project = projectOf(shown, one);
  const click = (event: MouseEvent) => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    to(one.project, id);
  };
  return (
    <li>
      <a href={`/app/${team}/projects/${one.project}#${id}`} data-way={ofRequirement(one.project, id)} onClick={click}>
        <span className="number"><Marked text={one.label} words={words} /></span>
        <span className="title"><Marked text={one.title} words={words} /></span>
        <span className="in"><Sign is={one.awaits ? "awaits" : one.reads} />{inFull(one.awaits ? "awaits" : one.reads)}{project && <span className="cut">· <Marked text={project} words={words} /></span>}</span>
        {excerpt && <Excerpt of={excerpt} words={words} />}
      </a>
    </li>
  );
}

// The lists

export function ListsPage(): ReactNode {
  const shown = useShown();
  const { act } = useTeam();
  const [name, setName] = useState("");
  const [asks, setAsks] = useState<string>();
  const { lists, past_lists, limits } = shown;
  const keys = keysOf(lists);
  const move = (from: number, to: number) => {
    const next = [...keys];
    next.splice(to, 0, ...next.splice(from, 1));
    act({ do: "lists", was: keys, lists: next });
  };
  // As the board shows it: what is put off is not among what is open.
  const count = (key: string) => {
    const open = seenIn(shown, { list: [key] }).length;
    const off = shown.items.filter((item) => item.list === key && !isOff(item) && !item.kind).length - open;
    return `${open} open${off > 0 ? `, ${off} put off` : ""}`;
  };
  const add = (event: FormEvent) => {
    event.preventDefault();
    if (!oneLine(name)) return;
    act({ do: "lists", was: keys, lists: [...keys, oneLine(name)] });
    setName("");
  };
  const asked = lists.find(({ key }) => key === asks);
  // What the server goes by when it holds a list. A Brigade up to 0.65.0 put a roadmap item in one too, where no page shows it.
  const held = shown.items.filter((item) => item.list === asks && !isOff(item));
  const work = held.filter((item) => !item.kind).length;
  const goals = held.length - work;
  return (
    <div className="page">
      <h1 className="said">Lists</h1>
      <p className="quiet">These are the columns of the board, for everyone in the team. A hidden list is left out until somebody asks for it.</p>
      <ol className="settings">
        {lists.map((list, at) => (
          <li key={list.key}>
            <ListMark shown={shown} list={list.key} />
            <Named name={list.name} label={`The name of the list ${list.name}`} most={limits.list_name} save={(name) => act({ do: "rename-list", list: list.key, name })} />
            <span className="quiet">{count(list.key)}{list.key === shown.finished_list ? ", finished work" : ""}{list.hidden ? ", hidden" : ""}</span>
            <span className="space" />
            <div className="its-acts">
              <button type="button" className="quiet-act" disabled={at === 0} aria-label={`Move ${list.name} up`} title={`Move ${list.name} up`} onClick={() => move(at, at - 1)}><Icon is="up" /></button>
              <button type="button" className="quiet-act" disabled={at === lists.length - 1} aria-label={`Move ${list.name} down`} title={`Move ${list.name} down`} onClick={() => move(at, at + 1)}><Icon is="down" /></button>
              <button type="button" className="plain" onClick={() => act({ do: list.hidden ? "unhide-list" : "hide-list", list: list.key })}><span className="one-word" data-other={list.hidden ? "Hide" : "Show"}>{list.hidden ? "Show" : "Hide"}</span><span className="said"> {list.name}</span></button>
              <button type="button" className="plain" disabled={lists.length === 1} onClick={() => setAsks(list.key)}>Take off<span className="said"> the board: {list.name}</span></button>
            </div>
          </li>
        ))}
      </ol>
      <form className="row" onSubmit={add}>
        <label><span className="said">The name of a new list</span><input type="text" placeholder="A new list" maxLength={limits.list_name} value={name} onChange={({ target }) => setName(target.value)} /></label>
        <button type="submit" disabled={!oneLine(name)}>Add</button>
      </form>
      {past_lists.length > 0 && (
        <section>
          <h2>Not on the board any more</h2>
          <ul className="settings">
            {past_lists.map((list) => (
              <li key={list.key}>
                {list.name} <span className="quiet">{count(list.key)}</span><span className="space" />
                <button type="button" onClick={() => act({ do: "lists", was: keys, lists: [...keys, list.key] })}>Bring back<span className="said"> {list.name}</span></button>
              </li>
            ))}
          </ul>
        </section>
      )}
      <AsksToBring isWhole of={(where) => <h2>Is some of the work {where}?</h2>} />
      {asked && (
        // The act names the list only where this said that work is in it: what comes to it meanwhile is for the server to refuse.
        <Sure
          label={`Take ${asked.name} off the board?`} yes="Take it off" close={() => setAsks(undefined)}
          run={() => act({ do: "lists", was: keys, lists: keys.filter((key) => key !== asked.key), ...(held.length > 0 && { drop: [asked.key] }) })}
        >
          {work > 0
            ? `The ${work} work ${work === 1 ? "item in it stays, and is" : "items in it stay, and are"} shown under its name until somebody moves ${work === 1 ? "it" : "them"}.`
            : "No open work item is in it."}{" "}
          {goals > 0 && `An older Brigade put ${goals === 1 ? "a roadmap item in it, which stays" : `${goals} roadmap items in it, which stay`} on the roadmap. `}
          It can be brought back.
        </Sure>
      )}
    </div>
  );
}

/** A name that can be changed where it stands. */
function Named({ name, label, most, save }: { name: string; label: string; most: number; save: (name: string) => void }) {
  const [text, setText] = useState(name);
  // Another name takes the place of what is typed, and the first one of nothing: somebody may type before an effect has run.
  const [had, setHad] = useState(name);
  if (had !== name) (setHad(name), setText(name));
  const end = () => {
    const next = oneLine(text);
    if (next && next !== name) save(next);
    else setText(name);
  };
  return (
    <label className="named">
      <span className="as-wide" data-text={text}>
        <input
          type="text" size={1} aria-label={label} value={text} maxLength={most} onChange={({ target }) => setText(target.value)} onBlur={end}
          onKeyDown={(event) => {
            if (event.key === "Enter") end();
            if (event.key === "Escape") setText(name);
          }}
        />
      </span>
      <Icon is="edit" />
    </label>
  );
}

// The people

/** `line`: it is a line of the owners' list that joins the two, and `computer` one of it that would give that person's place as an owner, or take it from the computer. */
type Asked = { is: "computer"; person: string; line: string; owns: boolean } | { is: "remove"; person: string } | { is: "same"; person: string; at: At } | { is: "join"; person: string; into: string; line?: string };

export function PeoplePage(): ReactNode {
  const { team } = useWhere();
  const shown = useShown();
  const ui = useUi();
  const [people, setPeople] = useState<PeopleAnswer>();
  const [error, setError] = useState<string>();
  const [name, setName] = useState("");
  const [link, setLink] = useState<InviteAnswer>();
  const [copied, setCopied] = useState(false);
  const [asks, setAsks] = useState<Asked>();
  const own = useOwns();
  // Whoever is an owner no more finds what only owners have gone, and the focus that was on it would be nowhere.
  const owned = useRef(own);
  useEffect(() => {
    // A question that only an owner is asked goes with it, and gives the focus back first.
    if (!own && asks) return setAsks(undefined);
    if (owned.current && !own && document.activeElement === document.body) document.getElementById("main")?.focus({ preventScroll: true });
    owned.current = own;
  }, [own, asks]);

  // A question about a gateway goes with its answer, and with it the button that had the focus.
  const asked = people?.people.reduce((all, { gateway }) => all + (gateway?.before?.length ?? 0), 0) ?? 0;
  const had = useRef(asked);
  useEffect(() => {
    if (asked < had.current && document.activeElement === document.body) document.getElementById("main")?.focus({ preventScroll: true });
    had.current = asked;
  }, [asked]);

  const isTold = !!useFollowed()?.boards.some(({ is }) => is === "here") && own;

  // A question that was answered since does not come back with what was asked before that.
  const [next] = useState(inTurn);
  const hear = useCallback((request: Promise<PeopleAnswer>) => {
    const isNews = next();
    return request.then((answer) => {
      if (!isNews()) return;
      setPeople({ ...answer, people: inOrder(answer.people) });
      // Only an owner is told how the move stands. What they are told of it comes with who they are, asked for after this.
      if (heardOwner(team, answer.move_done !== undefined)) looksAgain();
    });
  }, [next, team]);
  const read = useCallback(() => {
    hear(ask("people", { team_ref: team })).catch((error) => setError(sentence(error)));
  }, [hear, team]);
  // A person who turned out to be another changes the board's people too, and an owner reads more than anybody else.
  useEffect(read, [read, shown.people, own]);

  /** Asks the server for something, then reads who is there again. */
  const run = async <Result,>(request: Promise<Result>, then?: (result: Result) => void) => {
    setError(undefined);
    try {
      // On a line of its own: a call that is not made does not wait for what it would be given.
      const result = await request;
      then?.(result);
      read();
    } catch (error) {
      setError(error instanceof Failed ? sentence(error) : String(error));
      // Somebody took the ownership away meanwhile, or who can be an owner is not what it was.
      if (error instanceof Failed && !error.retryable) (looksAgain(), read());
    }
  };
  const invite = (event: FormEvent) => {
    event.preventDefault();
    if (!oneLine(name)) return;
    void run(ask("invite", { team_ref: team, name: oneLine(name) }), (answer) => {
      setLink(answer);
      setCopied(false);
      setName("");
    });
  };
  /** A link for somebody whom the board knows from another tool: whoever opens it is that person, with their work. */
  const letIn = (person_id: string) => void run(ask("invite", { team_ref: team, person_id }), (answer) => {
    setLink(answer);
    setCopied(false);
  });
  // An address can lead to those who came with another tool, or to one of them: to what lets them in, where that is there.
  const isRead = !!people;
  useEffect(() => {
    const place = isRead && location.hash.length > 1 ? document.getElementById(location.hash.slice(1)) : null;
    place?.scrollIntoView({ block: "center" });
    (place?.querySelector("button") ?? place)?.focus({ preventScroll: true });
  }, [isRead]);
  /** Whether a link was made for them that nobody has opened yet. */
  const isInvited = (id: string) => !!people?.invitations?.some(({ person_id }) => person_id === id);
  const names = useMemo(() => callEach(people?.people ?? [], (id) => !!shown.people.find((one) => one.id === id)?.gateway), [people, shown.people]);
  const nameOf = (id: string) => names.get(id) ?? "somebody";
  /** Where the owner settles who somebody is: with the label, since a name can be anything. */
  const fullOf = (id: string) => whose(shown, people?.people.find(({ person_id }) => person_id === id)?.name, id) ?? nameOf(id);
  const namedOf = (id: string) => shown.people.find((one) => one.id === id)?.named;
  const named = (id: string) => (namedOf(id) ? fullOf(id) : nameOf(id));
  /**
   * Whether somebody reads so now: by a name or a label, by what is before the at sign of one, or by the name with a label beside it. One who
   * was invited by a name and given another has the first one still: the board says it, and the list of people does not.
   */
  const goesBy = (id: string, word: string): boolean => {
    const person = people?.people.find(({ person_id }) => person_id === id);
    if (!person) return true;
    const labels = [...(person.labels ?? []), ...[namedOf(id)?.label ?? []].flat()];
    const words = [person.name, ...labels, ...labels.map((label) => `${person.name} (${label})`)];
    const plain = (one = "") => one.trim().toLowerCase();
    return words.some((had) => [had, had.split("@")[0]].some((one) => [word, word.split("@")[0]].some((is) => plain(one) === plain(is))));
  };
  const waits = (id: string) => shown.people.some((one) => one.id === id && one.waits);
  /** Whose invitation somebody came by who is at no computer of the team. */
  const inviterOf = (id: string) => {
    const one = people?.people.find(({ person_id }) => person_id === id);
    const by = one?.installations?.length ? undefined : one?.accounts?.find(({ invited_by }) => invited_by)?.invited_by;
    return by && (by.person_id === shown.you ? "you" : signed(shown, by.name, by.person_id));
  };
  /** Whether the person signed in from a computer that calls its user so, with an account that nobody invited. Whose computer it was, the server does not say. */
  const isFrom = (id: string, label: string) => {
    const one = people?.people.find(({ person_id }) => person_id === id);
    const isSo = one?.installations?.some(({ human_label }) => human_label?.trim().toLowerCase() === label.trim().toLowerCase());
    return !!isSo && !!one?.accounts?.some(({ invited_by }) => !invited_by);
  };
  /** Whether the list is what an owner reads, and not one from before they were one. */
  const isOwners = people?.move_done !== undefined;
  const lines = people?.waiting ?? [];
  const alone = lines.filter(({ apart }) => !apart);
  const apart = shown.people.filter(({ not_here }) => not_here).sort((a, b) => BY_NAME.compare(a.name, b.name));
  const isAnOwner = (id: string) => !!people?.people.find(({ person_id }) => person_id === id)?.owner;
  /** Whether a yes makes somebody an owner who is none, or a computer an owner's: it is asked about once more, and is never taken with the others. */
  const givesPlace = ({ principal_ref, person_id, apart }: Line): boolean => {
    if (!principal_ref) return false;
    const owns = principal_ref === people?.owner_waits?.principal_ref;
    return owns !== isAnOwner(person_id) && (owns || apart);
  };
  /** Of two who are to be one: what whoever signs in as the one that owns nothing gets with it. */
  const ownsThen = (one: string, other: string): ReactNode => {
    if (isAnOwner(one) === isAnOwner(other)) return null;
    const [owner, joins] = isAnOwner(one) ? [one, other] : [other, one];
    const { accounts, installations } = people!.people.find(({ person_id }) => person_id === joins) ?? {};
    // Whoever is known from work on the board alone signs in as nobody.
    if (!accounts?.length && !installations?.length && !isInvited(joins)) return null;
    return <> <b>{named(owner)} owns the team, so whoever signs in as {named(joins)} is an owner then too.</b></>;
  };
  const from = andOf([...new Set(apart.map((one) => cameWith(one)!))]);
  const gatewayOf = (id: string) => shown.people.find((one) => one.id === id)?.gateway;
  /** Whether somebody's name is that gateway's too. */
  const isOf = (name: string, gateway: string) => oneLine(name).toLowerCase() === oneLine(nameOf(gateway)).toLowerCase();
  /** Whether only its sign says that it is a gateway, because an owner wrote another line: that is no sign to who hears the page. */
  const isGateUnsaid = (id: string) => shown.people.some((one) => one.id === id && one.gateway && one.says);
  const persons = people?.people.filter(({ person_id }) => !gatewayOf(person_id)) ?? [];
  const inTeam = people && persons.filter(({ person_id }) => !apart.some(({ id }) => id === person_id));
  /** The server's own gateways stand after the people, as long as it has them. An owner's word from before that one is out ends none of them. */
  const gateways = people?.people.filter(({ person_id }) => gatewayOf(person_id) && !gatewayOf(person_id)!.ended).map(({ removed: _, ...one }): TeamPerson => one) ?? [];
  /** Who can be what a gateway was before, and which one. Whoever is given a name is somebody, and is asked about no more. */
  const past = own ? (people?.people ?? []).flatMap(({ person_id: into, gateway }) => (gateway?.before ?? []).map(({ person_id }) => ({ person_id, into }))) : [];
  /** Whose rows have the owner's acts: a row without one keeps its place, so that each act stands in one line down the page. */
  const others = inTeam?.filter(({ owner }) => !owner) ?? [];
  const itsLink = link && (
    <div className="link" role="status">
      <p>This link is for {link.name}, and is shown only now. Send it to nobody else.</p>
      {link.waits && (
        <p>
          Somebody in the team goes by this name, or used to. Whoever opens the link is shown as “name not confirmed” until {own ? "you say here" : "an owner of the team says"} who they are.
        </p>
      )}
      <button
        type="button" className="first" autoFocus={apart.some(({ id }) => id === link.person_id)}
        onClick={() => navigator.clipboard.writeText(link.link).then(() => setCopied(true), () => setError("The browser did not let the link be copied. Select it, and copy it yourself."))}
      >{copied ? "Copied" : "Copy the link"}</button>
      <input type="text" readOnly aria-label={`The link for ${link.name}`} value={link.link} onFocus={({ target }) => target.select()} />
    </div>
  );
  return (
    <div className="page">
      <h1 className="said">People</h1>
      {error && <p role="alert" className="warn">{error}</p>}
      {(lines.length > 0 || past.length > 0) && (
        <section>
          <h2>These wait for your word</h2>
          <p className="quiet">Only an owner can say who somebody is. Leave what you do not know: nothing changes until you answer.{lines.length > 0 && " Until then, names on the board can read “name not confirmed”."}</p>
          <ul className="settings">
            {lines.map((line) => {
              // Of a computer the owner says that it is nobody's here, and of a person that they are nobody else. Work from before is somebody's.
              const parted = line.principal_ref ? { principal_ref: line.principal_ref } : line.into ? { person_id: line.person_id } : undefined;
              // The answer is about them and not about the one other: whoever could be one of several is said to be none of them.
              const ofTwo = line.into && lines.filter((one) => one.into && one.person_id === line.person_id).length === 1;
              return (
              <li key={line.line}>
                <span>{askedOf(line, named, inviterOf(line.person_id), goesBy, isFrom)}{line.apart && (!line.into || isByName(line, named, isFrom, goesBy)) && <span className="quiet"> Somebody else could be meant.</span>}</span>
                <span className="space" />
                {parted && (
                  <button type="button" onClick={() => void run(ask("part-installation", { team_ref: team, ...parted }))}>
                    {line.into && ofTwo ? <>No, two people<span className="said">, {nameOf(line.person_id)} and {nameOf(line.into)}</span></> : <>No, somebody new<span className="said"> is {line.human_label}</span></>}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => {
                    if (line.into) setAsks({ is: "join", person: line.person_id, into: line.into, line: line.line });
                    else if (givesPlace(line)) setAsks({ is: "computer", person: line.person_id, line: line.line, owns: line.principal_ref === people?.owner_waits?.principal_ref });
                    else void run(hear(ask("confirm-list", { team_ref: team, lines: [line.line] })));
                  }}
                >
                  Yes<span className="said">, it is {nameOf(line.person_id)}{line.into && ` and ${nameOf(line.into)}`}</span>
                </button>
              </li>
              );
            })}
            {past.map(({ person_id: id, into }) => (
              <li key={id}>
                <span>Is “{nameOf(id)}” the gateway {nameOf(into)}?<span className="quiet"> It stands among the people. Say no if it is somebody’s computer.</span></span>
                <span className="space" />
                <button type="button" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "name", person: id, not: nameOf(into), at: pressed(event) })}>No, name them…<span className="said"> {nameOf(id)} is not the gateway {nameOf(into)}</span></button>
                <button type="button" aria-haspopup="dialog" onClick={(event) => (pressed(event), setAsks({ is: "join", person: id, into }))}>Yes<span className="said">, {nameOf(id)} is the gateway {nameOf(into)}</span></button>
              </li>
            ))}
          </ul>
          {alone.length > 1 && (
            <button type="button" onClick={() => void run(hear(ask("confirm-list", { team_ref: team, lines: alone.map(({ line }) => line) })))}>
              Yes to the {alone.length} that can mean nobody else
            </button>
          )}
        </section>
      )}
      {people?.move_done === false && (
        <section>
          <h2>The team is moving here</h2>
          <p>Until you say that everyone has arrived, the name that a new member's computer gives says nothing about who they are.</p>
          <button type="button" onClick={() => void run(hear(ask("confirm-list", { team_ref: team, move_done: true })))}>Everyone has arrived</button>
        </section>
      )}
      <section>
        <h2>{inTeam?.length === 1 ? "You are the only one here so far. Who is next?" : "Invite somebody"}</h2>
        <p className="quiet">Write a name, and you get a link to send to that person. It lets them in, once. They need a Google or Microsoft account, and nothing to install.</p>
        <form className="row" onSubmit={invite}>
          <label><span className="said">Their name</span><input type="text" placeholder="Their name" value={name} onChange={({ target }) => setName(target.value)} /></label>
          <button type="submit" className="first" disabled={!oneLine(name)}>Make a link</button>
        </form>
        {!apart.some(({ id }) => id === link?.person_id) && itsLink}
        {people?.invitations && (
          <>
            <h3>Nobody has opened these yet</h3>
            <ul className="settings">
              {people.invitations.map((one) => (
                <li key={one.invitation_id}>
                  {one.name} <span className="quiet">invited by {signed(shown, one.by.name, one.by.person_id)}, until {new Date(one.ends_at).toLocaleDateString(undefined, { dateStyle: "long" })}</span>
                  <span className="space" />
                  <button
                    type="button"
                    onClick={() => {
                      if (link?.invitation_id === one.invitation_id) setLink(undefined);
                      void run(ask("withdraw", { team_ref: team, invitation_id: one.invitation_id }));
                    }}
                  >Withdraw<span className="said"> the invitation of {one.name}</span></button>
                </li>
              ))}
            </ul>
          </>
        )}
      </section>
      <section>
        <h2>In the team</h2>
        {!people && !error && <p role="status" className="quiet">Reading who is there…</p>}
        {people && !own && (wasUnsure() || shown.people.some(({ waits }) => waits)) && <p className="quiet">Where the board says “name not confirmed”, no owner has said yet who that is.</p>}
        {own && people?.people.map(({ person_id, gateway }) => gateway?.apart && (
          <p key={person_id} className="quiet">
            Until {day(gateway.apart.at)}, the board had {andOf([...gateway.apart.people.map((one) => `${isOf(one.name, person_id) ? "somebody called " : ""}${signed(shown, one.name, one.person_id)}`), `the gateway ${nameOf(person_id)}`])} as one person. Each is on its own again.
            {gateway.apart.people.filter(({ named }) => named).map((one) => isOf(one.name, person_id)
              ? ` Is that somebody the gateway? Then press “Edit…” beside the ${one.name} that has “${namedOf(one.person_id!)?.label}” below it, and empty its name. A question comes at the top of this page: answer “Yes” to it.`
              : ` Is ${one.name} the gateway? Then press “Edit…” beside it and empty its name. A question comes at the top of this page: answer “Yes” to it. After that you can give ${nameOf(person_id)} the name ${one.name}.`)}
          </p>
        ))}
        <ul className={own ? "settings own folks" : "settings folks"}>
          {inTeam && [...inTeam, ...gateways].map((person) => (
            <li key={person.person_id} className={gatewayOf(person.person_id) ? "gate" : person.removed ? "removed" : undefined}>
              <Face name={person.name} id={person.person_id} isUnsure={waits(person.person_id)} />
              <span>
                {nameOf(person.person_id)}{isGateUnsaid(person.person_id) && <span className="said">, a gateway</span>}{waits(person.person_id) && <NotConfirmed />}{person.person_id === shown.you && " (you)"}
                {person.owner && <span className="quiet"> owns the team</span>}
                {person.removed && <span className="quiet"> was removed, and cannot open the board here</span>}
                {lineOf(shown, person.person_id) && <span className="small they-do">{lineOf(shown, person.person_id)}</span>}
                {namedBy(shown, person.person_id)}
                {person.accounts?.map((account) => (
                  <span key={account.address} className="quiet small">
                    {account.address || account.name}, since <When at={account.since} />{account.invited_by && `, invited by ${signed(shown, account.invited_by.name, account.invited_by.person_id)}`}
                  </span>
                ))}
                {!gatewayOf(person.person_id) && knownBy(person) && <span className="quiet small">{knownBy(person)}</span>}
                <NamesThere of={shown.people.find(({ id }) => id === person.person_id)?.elsewhere} isTold={isTold} />
              </span>
              {!person.removed && !gatewayOf(person.person_id) && <SessionsOf id={person.person_id} name={nameOf(person.person_id)} />}
              <span className="space" />
              {(own || person.person_id === shown.you) && !person.removed && shown.people.some(({ id }) => id === person.person_id) && (
                <button type="button" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "name", person: person.person_id, at: pressed(event) })}>Edit…<span className="said"> The name and description of {person.person_id === shown.you ? "you" : nameOf(person.person_id)}</span></button>
              )}
              {own && !person.owner && !gatewayOf(person.person_id) && (
                <>
                  <button type="button" aria-haspopup="dialog" onClick={(event) => setAsks({ is: "same", person: person.person_id, at: atOf(event) })}>
                    The same as…<span className="said"> Who {nameOf(person.person_id)} also is</span>
                  </button>
                  {!person.removed && <button type="button" onClick={() => setAsks({ is: "remove", person: person.person_id })}>Remove<span className="said"> {nameOf(person.person_id)}</span></button>}
                </>
              )}
              {own && (person.owner || gatewayOf(person.person_id)) && others.length > 0 && <span className="no-act" data-word="The same as…" />}
              {own && (person.owner || person.removed || gatewayOf(person.person_id)) && others.some(({ removed }) => !removed) && <span className="no-act" data-word="Remove" />}
            </li>
          ))}
        </ul>
      </section>
      {people && apart.length > 0 && (
        <section aria-labelledby={placeOfKnown()}>
          <h2 id={placeOfKnown()} tabIndex={-1}>On {from}, and not in the team</h2>
          <p className="quiet">They came with {from}. Work can be theirs here, and they cannot open the board. {own ? "Invite one, and all of it is theirs from the first day." : "An owner of the team can invite them, and all of it is theirs then."}</p>
          <ul className={own ? "settings own folks" : "settings folks"}>
            {apart.map((one) => (
              <li key={one.id} id={placeOfKnown(one.id)} tabIndex={-1}>
                <Face name={one.name} id={one.id} />
                <span>
                  {nameOf(one.id)}
                  <NamesThere of={one.elsewhere} isTold={isTold} and={theirWork(shown, one.id)} />
                </span>
                <span className="space" />
                {own && (
                  <>
                    {isInvited(one.id) ? <span className="quiet is-invited">Invited</span> : <button type="button" onClick={() => letIn(one.id)}>Invite<span className="said"> {nameOf(one.id)}</span></button>}
                    <button type="button" aria-haspopup="dialog" onClick={(event) => setAsks({ is: "same", person: one.id, at: atOf(event) })}>The same as…<span className="said"> Who {nameOf(one.id)} also is</span></button>
                  </>
                )}
                {link?.person_id === one.id && itsLink}
              </li>
            ))}
          </ul>
        </section>
      )}
      {own && isOwners && <Owners people={[...inTeam!, ...gateways.filter(({ owner }) => owner)]} computer={people.owner_waits} nameOf={nameOf} set={(of) => void run(ask("owner", { team_ref: team, ...of }))} />}
      {own && isOwners && <TeamPicture />}
      {own && isOwners && <TrialSwitches people={inTeam!} nameOf={nameOf} again={read} />}
      {asks?.is === "same" && people && (
        <Pick
          label={`Who ${nameOf(asks.person)} also is`} hint="The same person as…" about={nameOf(asks.person)} at={asks.at}
          options={persons.filter((other) => other.person_id !== asks.person).map((other) => ({ key: other.person_id, name: nameOf(other.person_id), also: namedOf(other.person_id)?.label ?? "", mark: <Face name={other.name} id={other.person_id} />, ...(namedOf(other.person_id)?.label && { hint: namedOf(other.person_id)!.label }) }))}
          close={() => setAsks((now) => (now?.is === "same" ? undefined : now))}
          pick={(into) => setAsks({ is: "join", person: asks.person, into })}
        />
      )}
      {asks?.is === "remove" && (
        <Sure
          label={`Remove ${nameOf(asks.person)}?`} yes={`Remove ${nameOf(asks.person)}`} close={() => setAsks(undefined)}
          run={() => void run(ask("remove", { team_ref: team, person_id: asks.person }))}
        >
          {named(asks.person)} cannot open the board in a browser any more, and the invitations they made end. Their work items stay as they are. A Brigade they have installed goes on until you revoke it with the command.
        </Sure>
      )}
      {asks?.is === "join" && gatewayOf(asks.into) && (
        <Sure
          label={`Is “${nameOf(asks.person)}” the gateway ${nameOf(asks.into)}?`} yes="Yes, it is" no="Cancel" close={() => setAsks(undefined)}
          run={() => void run(ask("join-persons", { team_ref: team, person_id: asks.person, into: asks.into }))}
        >
          Everything “{nameOf(asks.person)}” did then reads as done by the gateway {nameOf(asks.into)}, and “{nameOf(asks.person)}” leaves the list. This cannot be undone.
        </Sure>
      )}
      {asks?.is === "join" && !gatewayOf(asks.into) && (
        <Sure
          label={`Is ${nameOf(asks.person)} the same person as ${nameOf(asks.into)}?`} yes="Yes, one person" close={() => setAsks(undefined)}
          run={() => {
            if (asks.line) void run(hear(ask("confirm-list", { team_ref: team, lines: [asks.line] })));
            else void run(ask("join-persons", { team_ref: team, person_id: asks.person, into: asks.into }));
          }}
        >
          Everything {named(asks.person)} did and is assigned to goes to {named(asks.into)}. This cannot be undone.{ownsThen(asks.person, asks.into)}
        </Sure>
      )}
      {asks?.is === "computer" && (
        <Sure
          label={`Is this computer ${nameOf(asks.person)}’s?`} yes={`Yes, it is ${shortOf(nameOf(asks.person))}’s`} close={() => setAsks(undefined)}
          run={() => void run(hear(ask("confirm-list", { team_ref: team, lines: [asks.line] })))}
        >
          {asks.owns ? `This computer owns the team, so ${named(asks.person)} is an owner then too.` : `${named(asks.person)} owns the team, so the sessions on it can then do what an owner can.`}
        </Sure>
      )}
    </div>
  );
}

/** What somebody signs in with in other tools. `isTold`: whoever looks can say there who that is, so it leads to the place for that. */
function NamesThere({ of = [], and, isTold }: { of?: Person["elsewhere"] | undefined; and?: string | undefined; isTold: boolean }): ReactNode {
  const { team } = useWhere();
  const navigate = useNavigate();
  const all: ReactNode[] = of.flatMap<ReactNode>(({ tool, id, ...one }) => {
    const name = signsInAs({ tool, ...one });
    if (!name) return [];
    const words = `${name} on ${toolName(tool)}`;
    if (!isTold || tool !== "trello") return [words];
    const hash = placeOfThere(id);
    const go = (event: MouseEvent) => {
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      void navigate({ to: "/$team/trello", params: { team: team! }, search: {}, hash });
    };
    return [<a key={id} href={`/app/${team}/trello#${hash}`} onClick={go}>{words}</a>];
  });
  if (and) all.push(and);
  return all.length > 0 && <span className="quiet small">{all.map((one, at) => <Fragment key={at}>{at > 0 && ", "}{one}</Fragment>)}</span>;
}
/** How much of the work now is theirs. */
function theirWork({ items }: Shown, id: string): string | undefined {
  const count = items.filter((one) => one.assignee_id === id && one.stands === "lists").length;
  return count === 0 ? undefined : count === 1 ? "1 work item" : `${count} work items`;
}

const NO_NAME = "Somebody with no name";
/** In the order of the names that stand there, whatever language a browser has. Who was removed is last, for the owner, who alone is told of it. */
const BY_NAME = new Intl.Collator("en", { numeric: true });
const inOrder = (people: TeamPerson[]): TeamPerson[] =>
  [...people].sort((a, b) => Number(!!a.removed) - Number(!!b.removed) || BY_NAME.compare(a.name || NO_NAME, b.name || NO_NAME));

/**
 * What each person is called on this page: with a number when several have one name, the same number everywhere on it. A gateway is not
 * counted with them: its sign and its line tell it from somebody who is called as it is.
 */
function callEach(everybody: TeamPerson[], isGateway: (id: string) => boolean): Map<string, string> {
  const [gateways, people] = [true, false].map((is) => everybody.filter(({ person_id }) => isGateway(person_id) === is)) as [TeamPerson[], TeamPerson[]];
  const seen = new Map<string, number>();
  const names = people.map(({ name }) => name || NO_NAME);
  return new Map([
    ...gateways.map(({ person_id, name }) => [person_id, name] as const),
    ...people.map(({ person_id }, at) => {
      const name = names[at]!;
      const nth = (seen.get(name) ?? 0) + 1;
      seen.set(name, nth);
      return [person_id, names.filter((other) => other === name).length > 1 ? `${name} (${nth})` : name] as const;
    }),
  ]);
}

const day = (at: string): string => new Date(at).toLocaleDateString(undefined, { dateStyle: "long" });

type Says = (id: string, word: string) => boolean;
/** The board shows somebody by no name that a colleague was given, and the owner has to know what they call themselves. */
const isHidden = (line: Line, nameOf: (id: string) => string): boolean => !nameOf(line.person_id).toLowerCase().includes(line.human_label.toLowerCase());
/** Of whom nothing but the name of the computer that they signed in from says that they are the other one, who goes by it too. */
const isByName = (line: Line, nameOf: (id: string) => string, isFrom: Says, goesBy: Says): boolean =>
  !!line.into && !isHidden(line, nameOf) && isFrom(line.person_id, line.human_label) && goesBy(line.into, line.human_label);

/**
 * What the owner is asked. A label and a person are often called the same, so each side says what it is: a computer that
 * joined on a day, work from before a day, or somebody in the list on this page. A computer and somebody invited are asked
 * about for their name alone, so where the one in the list has it no more, the question says that they had it.
 */
function askedOf(line: Line, nameOf: (id: string) => string, inviter: string | undefined, goesBy: Says, isFrom: Says): ReactNode {
  const hadIt = (id: string) => !goesBy(id, line.human_label);
  const name = <b>{nameOf(line.person_id)}</b>;
  // One who was invited by a name and given another is asked about for the first, so the question says which it is.
  const isRenamed = inviter && !nameOf(line.person_id).split("@")[0]!.toLowerCase().startsWith(line.human_label.split("@")[0]!.toLowerCase());
  const before = isRenamed ? <>, who was called <b>{line.human_label}</b> before</> : ", who had that name before";
  const isOne = line.into && <>Is that the same person as <b>{nameOf(line.into)}</b> in the list below{hadIt(line.into) && before}?</>;
  if (isOne && inviter) return <>{inviter === "you" ? "You" : inviter} invited {name}, who has signed in. {isOne}</>;
  if (isOne && isHidden(line, nameOf)) return <>The computer of {name} calls its user <b>{line.human_label}</b>. {isOne}</>;
  if (isOne && isByName(line, nameOf, isFrom, goesBy)) return <>{name} signed in from a computer that calls its user <b>{line.human_label}</b>. {isOne}</>;
  if (line.into) return <>Are {name} and <b>{nameOf(line.into)}</b>, both in the list below, one person?</>;
  if (line.before) return <>Some work on the board is from before {day(line.before)} and is signed <b>{line.human_label}</b>. Did {name} in the list below do it?</>;
  return <>A computer joined the team on {day(line.joined_at!)} and calls its user <b>{line.human_label}</b>. Is that {name} in the list below{line.apart && hadIt(line.person_id) && ", who had that name before"}?</>;
}

/** What the page says of somebody below their name: what they or an owner wrote, and of a gateway otherwise what it is. */
const lineOf = (shown: Shown, id: string): string | undefined => {
  const { says, gateway } = shown.people.find((one) => one.id === id) ?? {};
  return says || gateway?.says;
};

/** The label of somebody who was given a name, and who gave it: their own hand, or the owner's. */
function namedBy(shown: Shown, id: string): ReactNode {
  const { name, named } = shown.people.find((one) => one.id === id) ?? {};
  if (!named) return null;
  const { label, by_id, at } = named;
  const by = by_id === undefined ? undefined : personNow(shown, by_id);
  const who = by === undefined ? undefined : called(shown, shown.people.find((one) => one.id === by)?.name);
  return (
    <span className="quiet small">
      {label && label !== name && `${label}, `}{by === id ? "chose this name" : `named by ${by === shown.you ? "you" : who ?? "somebody"}`}{at && ` on ${dayOf(at)}`}
    </span>
  );
}

/** How somebody is known, beside their accounts, which only the owner is told. */
function knownBy({ accounts, installations }: TeamPerson): string | undefined {
  if (!installations) return undefined;
  const computers = installations.filter(({ active }) => active).length;
  if (computers > 0) return computers === 1 ? "1 computer in the team" : `${computers} computers in the team`;
  if (accounts?.length) return undefined;
  return installations.length > 0 ? "no computer in the team any more" : "known from work on the board alone";
}
