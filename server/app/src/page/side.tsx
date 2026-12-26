// The side bar: the team, where to go, what is starred, and the person at its foot.

import { useEffect, useRef, useState, type MouseEvent } from "react";
import { useNavigate } from "@tanstack/react-router";
import { ask, sentence } from "../core/ask.ts";
import { starsOf } from "../core/stars.ts";
import { asStar, written } from "../core/view.ts";
import { calledNow, isPlain, PAGES, useStars } from "./bar.tsx";
import { Keys } from "./commands.tsx";
import { atOf, Dialog, Pick, type At } from "./dialog.tsx";
import { useDragRow } from "./drag.ts";
import { useWritten, whenAnswered } from "./drafts.ts";
import { Icon, Mark, type IconName } from "./icons.tsx";
import { Face, ListMark } from "./looks.tsx";
import { leaveNothing } from "./stores.ts";
import { useLongWay } from "./once.ts";
import { isByKey } from "./pressed.ts";
import { useShown, useTeam } from "./team.tsx";
import { useTheme } from "./theme.ts";
import { useQuery, useUi, useView, useWhere, type Page } from "./ui.tsx";

const isMineAlone = (search: Record<string, unknown>, you: string): boolean => {
  const { assignee, ...rest } = search;
  return Object.keys(rest).length === 0 && [assignee].flat().join() === you;
};

export function SideBar({ out, close }: { out: boolean; close: () => void }) {
  const { me } = useTeam();
  const shown = useShown();
  const ui = useUi();
  const { team, page, project } = useWhere();
  const search = useQuery();
  const navigate = useNavigate();
  const longWay = useLongWay();
  const bar = useRef<HTMLElement>(null);
  useEffect(() => {
    if (out) bar.current?.querySelector<HTMLElement>("a, button")?.focus();
  }, [out]);
  const go = (event: MouseEvent, to: string) => {
    if (!isPlain(event)) return;
    longWay("menu");
    event.preventDefault();
    close();
    void navigate({ href: `/app/${team}/${to}` });
  };
  const mine = page === "board" && isMineAlone(search, shown.you);
  const link = (to: string, name: string, icon: IconName, here: boolean, keys?: string) => (
    <li key={to}>
      <a href={`/app/${team}/${to}`} aria-current={here ? "page" : undefined} onClick={(event) => go(event, to)}>
        <Icon is={icon} /><span className="cut">{name}</span>{keys && <Keys keys={keys} />}
      </a>
    </li>
  );
  const of = (key: Page) => link(key, PAGES[key].name, PAGES[key].icon, page === key && !(key === "board" && mine));
  const { account } = me;
  return (
    <nav
      ref={bar} aria-label="The board" className={out ? "side out" : "side"}
      onKeyDown={(event) => event.key === "Escape" && out && (event.preventDefault(), close())}
    >
      <button type="button" className="plain team" aria-haspopup="dialog" aria-label={`Team: ${shown.team_name}`} onClick={(event) => ui.setOver({ is: "team", at: atOf(event) })}>
        <Mark /><b className="cut">{shown.team_name}</b><Icon is="open" />
      </button>
      <ul>
        {of("home")}
        {of("board")}
        {link(`board${written({ assignee: shown.you })}`, "My work", "mine", mine)}
        {of("roadmap")}
        {of("search")}
      </ul>
      {/* A team that never made a project sees nothing of projects. */}
      {shown.projects && shown.projects.length > 0 && (
        <>
          <h2 id="projects">Projects</h2>
          <ul aria-labelledby="projects">{shown.projects.map(({ id, name }) => link(`projects/${id}`, name, "page", project === id))}</ul>
        </>
      )}
      <Stars go={go} />
      <h2>The team</h2>
      <ul>{of("lists")}{of("people")}</ul>
      <span className="space" />
      <button type="button" className="plain account" aria-haspopup="dialog" onClick={(event) => ui.setOver({ is: "account", at: atOf(event) })}>
        <Face name={account.name || account.address} /><span className="said">Your account: </span><span className="cut">{account.name || account.address}</span><Icon is="open" />
      </button>
    </nav>
  );
}

function Stars({ go }: { go: (event: MouseEvent, to: string) => void }) {
  const shown = useShown();
  const { team, page, item } = useWhere();
  const view = useView();
  const { stars, put, take } = useStars();
  const { store } = useTeam();
  /** A star goes before another, or last, among those there are by then. */
  const { start, onClickCapture } = useDragRow({
    now: (star) => star,
    done: (star, before) => {
      const now = starsOf(store.team_ref).shown;
      const others = now.filter((other) => other !== star);
      const place = before === undefined ? others.length : others.indexOf(before);
      if (now.includes(star) && place >= 0 && now.indexOf(star) !== place) put(star, place);
    },
  });
  const list = useRef<HTMLUListElement>(null);
  /** Whoever takes one away by a key goes on at the next one. */
  const takeAway = (event: MouseEvent, one: string, at: number) => {
    if (isByKey(event)) {
      const next = list.current?.children[at + 1] ?? list.current?.children[at - 1] ?? list.current?.parentElement;
      next?.querySelector("a")?.focus();
    }
    take(one);
  };
  if (stars.length === 0) return <><h2>Starred</h2><p className="no-stars">Press <Icon is="star" /> on a work item or a filter that you come back to, and it stands here.</p></>;
  const here = item ? `${page}/${item}` : `${page}${asStar(view)}`;
  return (
    <>
      <h2 id="starred">Starred</h2>
      <ul ref={list} aria-labelledby="starred" className="stars" onClickCapture={onClickCapture}>
        {stars.map((one, at) => {
          const { name, icon, list: of, gone } = calledNow(shown, one);
          return (
            <li key={one} className={gone ? "gone" : undefined} data-star={one} onPointerDown={start}>
              <a href={`/app/${team}/${one}`} title={at < 9 ? `${name} (G ${at + 1})` : name} draggable={false} aria-current={here === one ? "page" : undefined} onClick={(event) => go(event, one)}>
                {of === undefined ? <Icon is={icon} /> : <ListMark shown={shown} list={of} />}<span className="cut">{name}</span>
              </a>
              <button type="button" className="quiet-act" aria-label={`Take the star from ${name}`} title="Take the star away" onClick={(event) => takeAway(event, one, at)}><Icon is="star" filled /></button>
            </li>
          );
        })}
      </ul>
    </>
  );
}

export function Teams({ at, close }: { at?: At | undefined; close: () => void }) {
  const { me } = useTeam();
  const { team } = useWhere();
  const navigate = useNavigate();
  return (
    <Pick
      label="Team" hint="Go to a team…" keys={<Keys keys="g t" />} at={at} close={close} chosen={team}
      options={me.teams.map(({ team_ref, team_name, owner }) => ({ key: team_ref, name: team_name, mark: <Face name={team_name} />, ...(owner ? { hint: "you own it" } : {}) }))}
      pick={(ref) => ref !== team && void navigate({ to: "/$team", params: { team: ref } })}
    />
  );
}

const THEMES = [["auto", "As the system"], ["light", "Light"], ["dark", "Dark"]] as const;

export function Account({ at, close }: { at?: At | undefined; close: () => void }) {
  const { me: { account } } = useTeam();
  const ui = useUi();
  const { theme, set } = useTheme();
  const [error, setError] = useState("");
  const drafts = useWritten();
  const [isWarned, setWarned] = useState(false);
  const out = (everywhere: boolean) => async () => {
    try {
      // Pressed again it goes, whatever waits.
      if (!(await whenAnswered()) && !isWarned) {
        setWarned(true);
        return setError("What you wrote last is not on the board. Look at it first: when you sign out now, it is gone.");
      }
      await ask("sign-out", { everywhere });
      leaveNothing();
      location.reload();
    } catch (error) {
      setError(sentence(error));
    }
  };
  return (
    <Dialog label="Your account" close={close} as="picker" at={at}>
      <div className="account-menu">
        <p className="who-it-is"><Face name={account.name || account.address} /><span><b>{account.name || account.address}</b>{account.name && <span className="quiet small">{account.address}</span>}</span></p>
        <fieldset className="either">
          <legend className="said">Dark or light</legend>
          {THEMES.map(([key, name]) => (
            <label key={key}><input type="radio" name="theme" checked={theme === key} onChange={() => set(key)} />{name}</label>
          ))}
        </fieldset>
        <ul>
          <li><button type="button" className="plain" onClick={() => ui.setOver({ is: "menu", items: false })}><Icon is="menu" />Commands <Keys keys="mod+k" /></button></li>
          <li><button type="button" className="plain" onClick={() => ui.setOver({ is: "keys" })}><Icon is="keys" />Keys <Keys keys="?" /></button></li>
        </ul>
        <ul>
          <li><a className="button plain" href="/app/sign-in">Add another account</a></li>
          <li><button type="button" className="plain" onClick={() => void out(false)()}>Sign out</button></li>
          <li><button type="button" className="plain" onClick={() => void out(true)()}>Sign out everywhere</button></li>
        </ul>
        {drafts.length > 0 && <p className="small quiet">What you have written and not sent goes when you sign out.</p>}
        {error && <p role="alert">{error}</p>}
      </div>
    </Dialog>
  );
}
