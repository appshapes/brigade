// The smaller pages: search in every text, the board's lists, and the team's people.

import { useNavigate } from "@tanstack/react-router";
import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";
import type { InviteAnswer, Line, PeopleAnswer, TeamPerson } from "../shapes.ts";
import { ask, Failed, sentence } from "../core/ask.ts";
import { oneLine } from "../core/acts.ts";
import { hasWords } from "../core/view.ts";
import { Dialog } from "./dialog.tsx";
import { Face, ListMark, listName, numbered } from "./looks.tsx";
import { Excerpt, useSearch } from "./over.tsx";
import { useShown, useTeam, When } from "./team.tsx";
import { useOpenItem, useQuery, useWhere, useWords } from "./ui.tsx";

// Search

export function SearchPage(): ReactNode {
  const shown = useShown();
  const open = useOpenItem();
  const navigate = useNavigate();
  const { team, item: beside } = useWhere();
  const query = useQuery();
  const asked = typeof query.words === "string" ? query.words : "";
  const [words, type] = useWords(asked, (words) => {
    void navigate({ to: "/$team/search", params: { team }, search: (words ? { words } : {}) as never, replace: true });
  });
  const { found, more, state } = useSearch(words);
  const byNumber = /^#?\d+$/.test(words.trim()) ? shown.items.filter((item) => hasWords(item, words)) : [];
  const hits = [
    ...byNumber.map((item) => ({ item, excerpt: undefined })),
    ...found.flatMap((hit) => {
      const item = shown.byId.get(hit.id);
      return item && !byNumber.includes(item) ? [{ item, excerpt: hit.in === "title" ? undefined : hit }] : [];
    }),
  ];
  return (
    <div className="page">
      <header><h1>Search</h1></header>
      <input type="search" autoFocus={!beside} aria-label="Words in titles, descriptions and comments, or a number" placeholder="Words in titles, descriptions and comments" value={words} onChange={({ target }) => type(target.value)} />
      <p role="status" className="quiet">
        {typeof state === "object" ? state.error : !words.trim() ? "Every word has to be somewhere in the work item." : state === "asks" ? "Searching…" : `${hits.length}${more ? " and more" : ""} found`}
      </p>
      <ul className="hits">
        {hits.map(({ item, excerpt }) => (
          <li key={item.id}>
            <a href={open.address(item.id)} data-id={item.id} aria-current={beside === item.id || undefined} onClick={(event) => open.click(event, item.id)}>
              <span className="number">{numbered(item)}</span>
              <span className="title">{item.title}</span>
              <span className="in"><ListMark shown={shown} list={item.list} />{item.closed ? "Closed" : listName(shown, item.list)}</span>
              {excerpt && <Excerpt of={excerpt} />}
            </a>
          </li>
        ))}
      </ul>
    </div>
  );
}

// The lists

export function ListsPage(): ReactNode {
  const shown = useShown();
  const { act } = useTeam();
  const [name, setName] = useState("");
  const [asks, setAsks] = useState<string>();
  const { lists, past_lists, limits } = shown;
  const keys = lists.map(({ key }) => key);
  const move = (from: number, to: number) => {
    const next = [...keys];
    next.splice(to, 0, ...next.splice(from, 1));
    act({ do: "lists", lists: next });
  };
  const count = (key: string) => shown.items.filter((item) => item.list === key && !item.closed && !item.kind).length;
  const add = (event: FormEvent) => {
    event.preventDefault();
    if (!oneLine(name)) return;
    act({ do: "lists", lists: [...keys, oneLine(name)] });
    setName("");
  };
  const asked = lists.find(({ key }) => key === asks);
  return (
    <div className="page">
      <header><h1>Lists</h1></header>
      <p className="quiet">These are the columns of the board, for everyone in the team. A hidden list is left out until somebody asks for it.</p>
      <ol className="settings">
        {lists.map((list, at) => (
          <li key={list.key}>
            <ListMark shown={shown} list={list.key} />
            <Named name={list.name} label={`The name of the list ${list.name}`} most={limits.list_name} save={(name) => act({ do: "rename-list", list: list.key, name })} />
            <span className="quiet">{count(list.key)} open{list.key === shown.finished_list ? ", finished work" : ""}{list.hidden ? ", hidden" : ""}</span>
            <span className="space" />
            <button type="button" className="plain" disabled={at === 0} aria-label={`Move ${list.name} up`} onClick={() => move(at, at - 1)}>↑</button>
            <button type="button" className="plain" disabled={at === lists.length - 1} aria-label={`Move ${list.name} down`} onClick={() => move(at, at + 1)}>↓</button>
            <button type="button" onClick={() => act({ do: list.hidden ? "unhide-list" : "hide-list", list: list.key })}>{list.hidden ? "Show" : "Hide"}<span className="said"> {list.name}</span></button>
            <button type="button" disabled={lists.length === 1} onClick={() => setAsks(list.key)}>Take off<span className="said"> the board: {list.name}</span></button>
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
                {list.name} <span className="quiet">{count(list.key)} open</span><span className="space" />
                <button type="button" onClick={() => act({ do: "lists", lists: [...keys, list.key] })}>Bring back<span className="said"> {list.name}</span></button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {asked && (
        <Sure
          label={`Take ${asked.name} off the board?`} yes="Take it off" close={() => setAsks(undefined)}
          run={() => act({ do: "lists", lists: keys.filter((key) => key !== asked.key) })}
        >
          {count(asked.key) > 0
            ? `The ${count(asked.key)} open work items in it stay, and are shown under its name until somebody moves them.`
            : "No open work item is in it."} It can be brought back.
        </Sure>
      )}
    </div>
  );
}

/** A name that can be changed where it stands. */
function Named({ name, label, most, save }: { name: string; label: string; most: number; save: (name: string) => void }) {
  const [text, setText] = useState(name);
  useEffect(() => setText(name), [name]);
  const end = () => {
    const next = oneLine(text);
    if (next && next !== name) save(next);
    else setText(name);
  };
  return (
    <input
      type="text" aria-label={label} value={text} maxLength={most} onChange={({ target }) => setText(target.value)} onBlur={end}
      onKeyDown={(event) => {
        if (event.key === "Enter") end();
        if (event.key === "Escape") setText(name);
      }}
    />
  );
}

/** Asks once more before what cannot be taken back, or touches everyone. */
function Sure({ label, yes, close, run, children }: { label: string; yes: string; close: () => void; run: () => void; children: ReactNode }) {
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      <p>{children}</p>
      <div className="acts">
        <button type="button" autoFocus onClick={close}>No</button>
        <button type="button" className="first" onClick={() => (close(), run())}>{yes}</button>
      </div>
    </Dialog>
  );
}

// The people

type Asked = { is: "remove"; person: TeamPerson } | { is: "join"; person: TeamPerson; into: TeamPerson };

export function PeoplePage(): ReactNode {
  const { team } = useWhere();
  const { me } = useTeam();
  const shown = useShown();
  const [people, setPeople] = useState<PeopleAnswer>();
  const [error, setError] = useState<string>();
  const [name, setName] = useState("");
  const [link, setLink] = useState<InviteAnswer>();
  const [copied, setCopied] = useState(false);
  const [asks, setAsks] = useState<Asked>();
  const own = me.teams.find(({ team_ref }) => team_ref === team)?.owner ?? false;

  const read = useCallback(() => {
    ask("people", { team_ref: team }).then(setPeople, (error) => setError(sentence(error)));
  }, [team]);
  // A person who turned out to be another changes the board's people too.
  useEffect(read, [read, shown.people]);

  /** Asks the server for something, then reads who is there again. */
  const run = async <Result,>(request: Promise<Result>, then?: (result: Result) => void) => {
    setError(undefined);
    try {
      then?.(await request);
      read();
    } catch (error) {
      setError(error instanceof Failed ? sentence(error) : String(error));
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
  const nameOf = (id: string) => people?.people.find(({ person_id }) => person_id === id)?.name ?? "somebody";
  const lines = people?.waiting ?? [];
  const alone = lines.filter(({ apart }) => !apart);
  return (
    <div className="page">
      <header><h1>People</h1></header>
      {error && <p role="alert" className="warn">{error}</p>}
      <section>
        <h2>Invite somebody</h2>
        <p className="quiet">You get a link that lets one person in, once. They sign in with a Google or Microsoft account, and need no Brigade.</p>
        <form className="row" onSubmit={invite}>
          <label><span className="said">Their name</span><input type="text" placeholder="Their name" value={name} onChange={({ target }) => setName(target.value)} /></label>
          <button type="submit" className="first" disabled={!oneLine(name)}>Make a link</button>
        </form>
        {link && (
          <div className="link" role="status">
            <p>This link is for {link.name}, and is shown only now. Send it to nobody else.</p>
            <button
              type="button" className="first"
              onClick={() => navigator.clipboard.writeText(link.link).then(() => setCopied(true), () => setError("The browser did not let the link be copied. Select it, and copy it yourself."))}
            >{copied ? "Copied" : "Copy the link"}</button>
            <input type="text" readOnly aria-label={`The link for ${link.name}`} value={link.link} onFocus={({ target }) => target.select()} />
          </div>
        )}
        {people?.invitations && (
          <>
            <h3>Nobody has opened these yet</h3>
            <ul className="settings">
              {people.invitations.map((one) => (
                <li key={one.invitation_id}>
                  {one.name} <span className="quiet">invited by {one.by.name}, until {new Date(one.ends_at).toLocaleDateString(undefined, { dateStyle: "long" })}</span>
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
      {lines.length > 0 && (
        <section>
          <h2>These wait for your word</h2>
          <p className="quiet">You own the team, so only you can say who somebody is.</p>
          <ul className="settings">
            {lines.map((line) => (
              <li key={line.line}>
                <span>{saidOf(line, nameOf)}{line.apart && <span className="quiet"> Somebody else could be meant.</span>}</span>
                <span className="space" />
                {line.principal_ref && (
                  <button type="button" onClick={() => void run(ask("part-installation", { team_ref: team, principal_ref: line.principal_ref! }))}>
                    No, somebody new<span className="said"> is {line.human_label}</span>
                  </button>
                )}
                <button type="button" onClick={() => void run(ask("confirm-list", { team_ref: team, lines: [line.line] }), setPeople)}>
                  Yes<span className="said"> {line.human_label} is {nameOf(line.person_id)}</span>
                </button>
              </li>
            ))}
          </ul>
          {alone.length > 1 && (
            <button type="button" onClick={() => void run(ask("confirm-list", { team_ref: team, all: true }), setPeople)}>
              Yes to the {alone.length} that can mean nobody else
            </button>
          )}
        </section>
      )}
      {people?.move_done === false && (
        <section>
          <h2>The team is moving here</h2>
          <p>Until you say that everyone has arrived, a new member's label says nothing about who they are.</p>
          <button type="button" onClick={() => void run(ask("confirm-list", { team_ref: team, move_done: true }), setPeople)}>Everyone has arrived</button>
        </section>
      )}
      <section>
        <h2>In the team</h2>
        {!people && !error && <p role="status" className="quiet">Reading who is there…</p>}
        <ul className="settings">
          {people?.people.map((person) => (
            <li key={person.person_id} className={person.removed ? "removed" : undefined}>
              <Face name={person.name} />
              <span>
                {person.name || "Somebody with no name"}{person.person_id === shown.you && " (you)"}
                {person.owner && <span className="quiet"> owns the team</span>}
                {person.removed && <span className="quiet"> was removed, and cannot open the board here</span>}
                {person.accounts?.map((account) => (
                  <span key={account.address} className="quiet small">
                    {account.address || account.name}, since <When at={account.since} />{account.invited_by && `, invited by ${account.invited_by.name}`}
                  </span>
                ))}
              </span>
              <span className="space" />
              {own && !person.owner && (
                <>
                  <select
                    aria-label={`${person.name} is the same person as`} value=""
                    onChange={({ target }) => {
                      const into = people.people.find(({ person_id }) => person_id === target.value);
                      if (into) setAsks({ is: "join", person, into });
                    }}
                  >
                    <option value="">Is the same as…</option>
                    {people.people.filter((other) => other !== person).map((other) => <option key={other.person_id} value={other.person_id}>{other.name}</option>)}
                  </select>
                  {!person.removed && <button type="button" onClick={() => setAsks({ is: "remove", person })}>Remove<span className="said"> {person.name}</span></button>}
                </>
              )}
            </li>
          ))}
        </ul>
      </section>
      {asks?.is === "remove" && (
        <Sure
          label={`Remove ${asks.person.name}?`} yes={`Remove ${asks.person.name}`} close={() => setAsks(undefined)}
          run={() => void run(ask("remove", { team_ref: team, person_id: asks.person.person_id }))}
        >
          {asks.person.name} cannot open the board in a browser any more, and the invitations they made end. Their work items stay as they are. A Brigade they have installed goes on until you revoke it with the command.
        </Sure>
      )}
      {asks?.is === "join" && (
        <Sure
          label={`Is ${asks.person.name} the same person as ${asks.into.name}?`} yes="Yes, one person" close={() => setAsks(undefined)}
          run={() => void run(ask("join-persons", { team_ref: team, person_id: asks.person.person_id, into: asks.into.person_id }))}
        >
          Everything {asks.person.name} did and is assigned to becomes {asks.into.name}'s. This cannot be undone.
        </Sure>
      )}
    </div>
  );
}

function saidOf(line: Line, nameOf: (id: string) => string): ReactNode {
  const name = <b>{nameOf(line.person_id)}</b>;
  if (line.into) return <>Is {name} the same person as <b>{nameOf(line.into)}</b>?</>;
  if (line.before) return <>Was what <b>{line.human_label}</b> did before {new Date(line.before).toLocaleDateString(undefined, { dateStyle: "long" })} done by {name}?</>;
  return <>Is <b>{line.human_label}</b>, who joined on {new Date(line.joined_at!).toLocaleDateString(undefined, { dateStyle: "long" })}, {name}?</>;
}
