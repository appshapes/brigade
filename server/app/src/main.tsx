// The Brigade Board in a browser: the addresses, and what each shows.

import "./page/held.ts";
import { keepsNothing } from "./core/keeps.ts";
import { createRootRoute, createRoute, createRouter, Navigate, Outlet, RouterProvider } from "@tanstack/react-router";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import type { MeAnswer } from "./shapes.ts";
import { isDay } from "./core/changed.ts";
import { timelineView } from "./core/timeline.ts";
import { parsed, viewOf, written } from "./core/view.ts";
import { show } from "./door/parts.ts";
import { inNoTeam, noCookies, notThere, removed } from "./door/wrong.ts";
import { BoardPage } from "./page/board.tsx";
import { HomePage } from "./page/home.tsx";
import { Beside } from "./page/item.tsx";
import { ListsPage, PeoplePage, SearchPage } from "./page/pages.tsx";
import { ProjectPage } from "./page/project.tsx";
import { ProjectsPage } from "./page/projects.tsx";
import { RoadmapPage } from "./page/roadmap.tsx";
import { Shell } from "./page/shell.tsx";
import { LookPage } from "./page/look.tsx";
import { TimelinePage } from "./page/timeline.tsx";
import { LAST_TEAM, me, Open, Opening, Trouble } from "./page/team.tsx";
import { signOut, Unbroken, Wrong } from "./page/wrong.tsx";

const root = createRootRoute({ component: Outlet, notFoundComponent: NoPage });

const start = createRoute({ getParentRoute: () => root, path: "/", component: Start });

const team = createRoute({ getParentRoute: () => root, path: "$team", component: OfTeam });
const first = createRoute({ getParentRoute: () => team, path: "/", component: ToHome });

const withItem = (Page: () => React.ReactNode) =>
  function PageWithItem() {
    return (
      <>
        <Page />
        <Outlet />
      </>
    );
  };
const home = createRoute({ getParentRoute: () => team, path: "home", component: withItem(HomePage) });
const homeItem = createRoute({ getParentRoute: () => home, path: "$item", component: Beside });
const board = createRoute({ getParentRoute: () => team, path: "board", validateSearch: viewOf, component: withItem(BoardPage) });
const boardItem = createRoute({ getParentRoute: () => board, path: "$item", component: Beside });
const roadmap = createRoute({ getParentRoute: () => team, path: "roadmap", validateSearch: ({ project }: Record<string, unknown>): { project?: string } => (typeof project === "string" && project ? { project } : {}), component: withItem(RoadmapPage) });
const roadmapItem = createRoute({ getParentRoute: () => roadmap, path: "$item", component: Beside });
const search = createRoute({
  getParentRoute: () => team,
  path: "search",
  validateSearch: ({ words }: Record<string, unknown>): { words?: string } => (typeof words === "string" && words ? { words } : {}),
  component: withItem(SearchPage),
});
const searchItem = createRoute({ getParentRoute: () => search, path: "$item", component: Beside });
const projects = createRoute({ getParentRoute: () => team, path: "projects", component: ProjectsPage });
const project = createRoute({ getParentRoute: () => team, path: "projects/$project", validateSearch: ({ since }: Record<string, unknown>): { since?: string } => (isDay(since) ? { since } : {}), component: withItem(ProjectPage) });
const projectItem = createRoute({ getParentRoute: () => project, path: "$item", component: Beside });
const lists = createRoute({ getParentRoute: () => team, path: "lists", component: ListsPage });
const timeline = createRoute({ getParentRoute: () => team, path: "timeline", validateSearch: timelineView, component: withItem(TimelinePage) });
const timelineItem = createRoute({ getParentRoute: () => timeline, path: "$item", component: Beside });
const ofBoard = ({ board }: Record<string, unknown>): { board?: string } => (typeof board === "string" && board ? { board } : {});
const ofWorkspace = ({ board, workspace }: Record<string, unknown>): { board?: string; workspace?: string } => (typeof board === "string" && board ? { board } : typeof workspace === "string" && workspace ? { workspace } : {});
const trello = createRoute({ getParentRoute: () => team, path: "trello", validateSearch: ofWorkspace, component: () => <LookPage tool="trello" /> });
const jira = createRoute({ getParentRoute: () => team, path: "jira", validateSearch: ofBoard, component: () => <LookPage tool="jira" /> });
const people = createRoute({ getParentRoute: () => team, path: "people", component: PeoplePage });

const router = createRouter({
  basepath: "/app",
  routeTree: root.addChildren([
    start,
    team.addChildren([
      first, home.addChildren([homeItem]), board.addChildren([boardItem]), roadmap.addChildren([roadmapItem]), search.addChildren([searchItem]), projects, project.addChildren([projectItem]), lists, people, timeline.addChildren([timelineItem]), trello, jira,
    ]),
  ]),
  parseSearch: parsed,
  // What breaks on a part of the page is told by `Unbroken`, and not by the router's own words.
  disableGlobalCatchBoundary: true,
  stringifySearch: written,
});
declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}

/** Where a person lands who asks for no page: one word, should it be the board. */
const LANDS = "/$team/home";

function ToHome() {
  const { team: team_ref } = team.useParams();
  return <Navigate to={LANDS} params={{ team: team_ref }} replace />;
}

function OfTeam() {
  const { team: team_ref } = team.useParams();
  return <Open key={team_ref} team_ref={team_ref}><Shell /></Open>;
}

/** Goes to the team that was open last. */
function Start() {
  const [who, setWho] = useState<MeAnswer>();
  const [failed, setFailed] = useState<unknown>();
  const [again, setAgain] = useState(0);
  useEffect(() => {
    setFailed(undefined);
    me(localStorage.getItem(LAST_TEAM) ?? undefined).then(setWho, setFailed);
  }, [again]);
  if (failed) return <Trouble error={failed} again={() => setAgain(again + 1)} />;
  if (!who) return <Opening />;
  const last = localStorage.getItem(LAST_TEAM);
  const to = who.teams.find(({ team_ref }) => team_ref === last) ?? who.teams[0];
  if (to) return <Navigate to={LANDS} params={{ team: to.team_ref }} replace />;
  // Whoever was let go of by the only team they were in is told so, and by which.
  if (who.left) {
    const names = who.left.map(({ team_name }) => team_name).join(" and ");
    return <Wrong is={`removed ${names}`} page={(mine) => removed(names, who.account.address || who.account.name, ["Sign out", signOut], mine)} />;
  }
  return <Wrong is="in no team" page={() => inNoTeam(signOut)} />;
}

function NoPage() {
  return <Wrong is="not there" page={notThere} />;
}

const draw = () => keepsNothing ? show(noCookies()) : createRoot(document.getElementById("app")!).render(<StrictMode><Unbroken><RouterProvider router={router} /></Unbroken></StrictMode>);
// Safari runs this before the page has its style, when that comes later, and the board would be drawn without it first. The page
// is loaded once the style is there or has failed, and nobody waits for ever for one that does neither: without it the board can
// still be read.
if (document.querySelector<HTMLLinkElement>('link[rel="stylesheet"]')?.sheet) draw();
else {
  await new Promise<unknown>((then) => {
    addEventListener("load", then, { once: true });
    setTimeout(then, 10_000);
  });
  draw();
}
