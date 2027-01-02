// The pages before the board: signing in, a link that lets somebody in, and what is said when either came to nothing. The server
// answers one page for all of them, and says in its head what became of a sign-in that a provider sent back.
//
// The tone, here and wherever something went wrong (work item 620): what happened first, in plain words; then what became of what
// was the person's; then one thing to do. Nothing blames whoever reads, and nothing jokes. What can go wrong on every page is in
// `wrong.ts`.

import { keepsNothing } from "../core/keeps.ts";
import { ask, Failed, isOf, signsOut } from "../core/ask.ts";
import { dropOld, textsOf } from "../core/kept.ts";
import { isLeaving } from "../core/leaving.ts";
import type { LinkAnswer, MeAnswer, SignInAsk } from "../shapes.ts";
import type { Draws } from "./drawing.ts";
import { bold, copies, day, deeds, does, made, show, type Page } from "./parts.ts";
import { answers, failed, forWhoeverRuns, noCookies, notThere, removed, stopped, told } from "./wrong.ts";

const theme = localStorage.getItem("brigade-theme");
if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme;

/** What the server says of the page it answers with; nothing on one that somebody opened. */
interface Said {
  /** What came to nothing: a refusal's reason. */
  is?: string;
  /** The same as a sentence. */
  why?: string;
  /** With whom the sign-in was. */
  title?: string;
  /** The account that it was with, where that is known. */
  who?: string;
  /** Whether an invitation still waits for whoever reads. */
  waits?: boolean;
  /** It was to add an account to somebody signed in, or by a member's own link. Neither can be tried again from here. */
  was?: "add" | "own";
  /** The team that let the account go. */
  team?: string;
  /** By which the server's log says what broke. */
  reference?: string;
}
const said = JSON.parse(document.querySelector<HTMLMetaElement>('meta[name="brigade-door"]')?.content || "{}") as Said;

// The secret of a link stands after the "#", so no request for this page had it. It leaves the address, and with it the browser's
// history, before anything else happens.
const isJoin = /\/app\/join\/?$/.test(location.pathname);
const mark = location.hash.slice(1);
// The page they come back to. The server takes an address of the app's and no other, so nothing is followed here.
const back = new URLSearchParams(location.search).get("back") ?? undefined;
// What a provider sent is worth nothing a second time: whoever loads the page anew comes to the invitation, or to the sign-in.
history.replaceState(null, "", said.is && said.is !== "not_there" ? (said.waits ? "/app/join" : "/app/sign-in") : location.pathname + location.search);
// A link that is pasted while this page is open changes only what is after the "#", which loads nothing by itself.
addEventListener("hashchange", () => location.reload());
// Whoever comes back with the browser's own button finds the page anew, and not the one that sent them away.
addEventListener("pageshow", ({ persisted }) => persisted && location.reload());

// Whose page this is, once `me` has said it. The app's tabs hear who is signed in, and who signed out: what one person wrote there
// is not shown to the next.
let account: string | undefined;
const tell = (channel: string): void => {
  const to = new BroadcastChannel(channel);
  to.postMessage(account);
  to.close();
};
async function whoIsIt(): Promise<MeAnswer> {
  const me = await ask("me", {});
  isOf((account = me.account.id));
  tell("brigade-signed-in");
  return me;
}

const reason = (error: unknown): string => (error instanceof Failed ? (error.reason ?? error.code) : "");
/** For whoever came by a link, which this page does not have. */
const BY_LINK = [bold("You came by an invitation? "), "Open its link once more."];
const MADE_IT = [bold("You made it yourself, with brigade board open? "), "Run that once more."];
const TOLD = "The board is told your name and your mail address, and never your password.";

/** The ways to sign in: a button for each provider that this server has, by that provider's own rules for it. */
async function ways(what: SignInAsk, before: () => unknown): Promise<HTMLElement> {
  const { providers } = await ask("providers", {});
  const alert = made("p", "", { className: "went-wrong" });
  alert.setAttribute("role", "alert");
  const buttons = providers.map(({ name, title }) => {
    const button = made("button", [], { type: "button", className: `way ${name}` });
    // Google's mark is another file in the dark, as Google publishes it.
    const marks = { google: ["google-light.png", "google-dark.png"], microsoft: ["microsoft.svg"] }[name] ?? [];
    marks.forEach((file, nth) => button.append(made("img", [], { src: `/app/${file}`, alt: "", width: 22, height: 22, className: marks.length > 1 ? ["light", "dark"][nth]! : "" })));
    button.append(made("span", `Sign in with ${title}`));
    button.onclick = () =>
      void does(async () => {
        const { url } = await asked({ ...what, provider: name });
        away(title, url, before);
      }, buttons, alert);
    return button;
  });
  const work = providers.some((one) => one.work_only) ? [made("p", "With Microsoft, use your work or school account.", { className: "fine" })] : [];
  return made("div", [...buttons, ...work, alert], { className: "ways" });
}

/** Asks where the browser goes. What a sign-in before this one was for is known for ten minutes, and only an invitation is missed then. */
async function asked(what: SignInAsk & { provider: string }): Promise<{ url: string }> {
  try {
    return await ask("sign-in", what);
  } catch (error) {
    if (!what.again || reason(error) !== "begin_again") throw error;
    if (said.waits || isJoin) throw new Error("This page has waited too long. Open the link of your invitation once more.");
    return ask("sign-in", { provider: what.provider });
  }
}

/** On the way to a provider, whose page can take a while. */
function away(title: string, url: string, before: () => unknown): void {
  show({
    title: `On the way to ${title}`, lead: "You choose your account there, and come straight back here.", draws: "handed",
    body: [made("p", [made("i"), "One moment."], { className: "fine trying" })],
    small: [[bold("Nothing happens? "), made("a", `Go on to ${title}`, { href: url }), ", or ", made("button", "sign in another way", { type: "button", className: "in-line", onclick: () => (stop(), void start(before)) }), "."]],
  });
  location.assign(url);
}

const FIRST_TIME = [bold("Here for the first time? "), "Somebody in your team sends you a link. Open it, and it brings you in. If you have Brigade on this computer, say “Open our board” to your session instead."];

async function signedOut(): Promise<void> {
  show({
    title: "Sign in to your team’s board", lead: "What is planned, what is under way and what is done, for everyone who works on it.", draws: "handed",
    body: [await ways({ ...(back !== undefined && { back }) }, signedOut)],
    small: [FIRST_TIME, TOLD],
  });
}

/** Tells who is signed in already who they are here, and lets them sign out or add another account. */
async function signedIn({ account: { id, name, address, provider }, teams, left }: MeAnswer): Promise<void> {
  const called = teams[0]?.name || name || address;
  const news = { "already-in": "You were in that team already. The link you opened still waits for the person it is for.", added: "That account is yours here too now." }[mark];
  const out = (everywhere: boolean) => async () => {
    await signsOut(everywhere);
    // What is asked from here on is nobody's.
    isOf((account = undefined));
    await signedOut();
  };
  if (teams.length === 0 && left) return show(removed(left.map(({ team_name }) => team_name).join(" and "), address || name, ["Sign out", out(false)], { texts: textsOf(id), isOnlyHere: false }));
  const add = async () =>
    show({
      title: "Add another account of yours", lead: "You sign in with either of them from then on, and are the same person.", draws: "place", place: called,
      body: [await ways({ add: true }, add), deeds(["Back", home])],
    });
  show({
    title: `Hello, ${called}`, lead: news ?? `You are signed in with ${address || name}${provider === "microsoft" ? " at Microsoft" : ""}.`, draws: "place", place: called,
    body: [
      made("ul", teams.map((team) => made("li", [made("span", team.team_name), made("span", `${team.name}${team.owner ? ", an owner of the team" : ""}`, { className: "fine" })])), { className: "teams" }),
      deeds(["To the board", () => location.assign("/app/")], ["Sign out", out(false)], ["Sign out everywhere", out(true)], ["Add another account", add]),
    ],
    small: ["What you wrote on the board in this browser and have not sent is deleted when you sign out."],
  });
}

async function home(): Promise<void> {
  let me: MeAnswer;
  try {
    me = await whoIsIt();
  } catch (error) {
    if (error instanceof Failed && error.code === "unauthenticated") return signedOut();
    throw error;
  }
  await signedIn(me);
}

/** A link that lets nobody in: that it was used, or that it is over. The server knows either for thirty days. */
function ended(is: string): void {
  if (is === "link_used") {
    return show({
      title: "This invitation has been used", lead: "It lets one person in, once. If that was you, you need no link any more: just sign in.", draws: "place",
      body: [deeds(["Sign in", () => location.assign("/app/sign-in")])],
      small: [[bold("It was not you? "), "Tell whoever sent you the link. They can see who came in, and can send you a new one."]],
    });
  }
  const line = "My link to the board lets me in no more. Could you send me a new one?";
  show({
    title: is === "link_over" ? "This invitation is over" : "This link lets nobody in any more",
    lead: is === "link_over" ? "It ran out, or was taken back. A new one is made in a moment by anybody in the team." : "It was used, it is over, or its end was lost on the way. If you came in with it, just sign in. If not, a new one is made in a moment by anybody in the team.",
    draws: "outside", body: [deeds(copies("Copy a line to send them", line), ["Sign in", () => location.assign("/app/sign-in")])], small: [`“${line}”`, MADE_IT],
  });
}
const isEnded = (is: string): boolean => ["link_used", "link_over", "link_ended"].includes(is);

/** The page of a link: whose team it is for, and whom to sign in with. */
async function join(): Promise<void> {
  let of: LinkAnswer;
  // Somebody pressed "Sign out" and it is not known what came of it. It is found out before anybody signs in here.
  if (isLeaving()) await ask("me", {}).catch(() => {});
  // One that was here a moment ago, on its way to a provider, is known to the server by the browser's cookie.
  const what: SignInAsk = mark ? { link: mark } : { again: true };
  try {
    of = await ask("link", what);
  } catch (error) {
    if (!mark && reason(error) === "begin_again") {
      return show({ title: "Open your link once more", lead: "The address of this page has no link in it any more, so that nobody finds one there. Open it from where it was sent to you.", draws: "outside", small: [MADE_IT, FIRST_TIME] });
    }
    // Whoever opens the link that let them in once more is on their way to the board.
    if (isEnded(reason(error)) && (await whoIsIt().then(() => true, () => false))) return location.replace("/app/");
    if (isEnded(reason(error))) return ended(reason(error));
    throw error;
  }
  if (of.installation) return ofInstallation(of, of.installation, what);
  const by = of.by?.name || "Somebody in the team";
  const name = of.name ?? "";
  show({
    title: `Join ${of.team_name} on its board`, who: { name: by, says: of.by?.waits ? `Somebody called ${by} invited you` : `${by} invited you` }, draws: "place", place: name,
    lead: ["See what the team has planned, what is under way and what is done, and add to it. Sign in once, and you are in as ", bold(name), "."],
    body: [await ways(what, join)],
    small: [
      ...(of.by?.waits ? [[bold("Not sure who that is? "), "No owner of the team has confirmed that name yet. Ask whoever sent you the link before you sign in."]] : []),
      `The invitation is for you alone and works once, until ${day(of.ends_at)}.`, TOLD,
    ],
  });
}

/** A member's own link says which computer it was made on, so that nobody signs in as somebody else by a link that was sent to them. */
function ofInstallation(of: LinkAnswer, { human_label, joined_at }: NonNullable<LinkAnswer["installation"]>, what: SignInAsk): void {
  const which = human_label ? `“${human_label}”` : "with no label";
  const yes = async () =>
    show({ title: `Sign in to the board of ${of.team_name}`, lead: `You are the member ${which} there from then on.`, draws: "place", place: human_label, body: [await ways({ ...what, mine: true }, yes)], small: [TOLD] });
  show({
    title: "Is this your Brigade?", draws: "place", place: human_label,
    lead: `This link is for the member ${which} of the team ${of.team_name}, which joined on ${day(joined_at)}. Say yes only if you made the link yourself, on a computer of yours. Who signs in with it is that member. If you own the team, the sessions on that computer can then do everything that you can.`,
    body: [deeds(["Yes, it is mine", yes], ["No", async () => {
      await ask("refuse-link", what);
      show({ title: "Nobody was signed in", lead: "The link is worth nothing any more. If somebody sent it to you, tell them: an invitation is what they want.", draws: "outside" });
    }])],
  });
}

/** What came back from a provider without a sign-in. The way is open still: the server knows by a cookie which link or page it was for. */
async function sentBack(): Promise<void> {
  const { is = "", why = "", title: provider = "The other side", who, waits, was } = said;
  if (isEnded(is)) return ended(is);
  if (is === "not_there") {
    return show(notThere());
  }
  if (is === "left_team") return show(removed(said.team, who, ["Sign in with another account", () => location.assign("/app/sign-in")]));
  if (was) return notTried(was, is, is === "stopped" ? `${provider} sent you back without signing you in.` : why);
  // Whose invitation it is stands here as on its own page: another person may be at this browser by now.
  let invited: LinkAnswer | undefined;
  try {
    invited = waits ? await ask("link", { again: true }) : undefined;
  } catch (error) {
    // It was used, or taken back, while its reader was at the provider.
    if (isEnded(reason(error))) return ended(reason(error));
    // Without whose it is, nobody goes on with it. One that has waited too long is not gone on with anyway.
    if (reason(error) !== "begin_again") throw error;
  }
  const whose = invited?.name ? [[bold("The invitation "), `is for ${invited.name}, to the board of ${invited.team_name}.`]] : [];
  const calm = waits ? " Nothing has happened, and your invitation still waits for you." : " Nothing has happened.";
  const pages: Record<string, { title: string; lead: string; draws?: Draws; small?: Page["small"] }> = {
    stopped: {
      title: "You are not signed in yet", lead: `${provider} sent you back without signing you in. If you changed your mind, that is all right.${calm}`,
      small: [[bold("You did not stop it yourself? "), "Your organisation may allow only some apps. Try your other account, or ask whoever looks after accounts there."]],
    },
    begin_again: { title: "Let us begin again", lead: `This sign-in is not known here any more: another one was begun since, or it took a while. It ends by itself, so that nobody else can go on with it.${calm}`, small: waits ? [] : [BY_LINK] },
    unknown_account: {
      title: "No team here knows this account yet", draws: "outside", lead: "That is easily put right. Mostly it is one of two things: your team knows you by another account, or your invitation is still to come.",
      small: [[bold("No invitation yet? "), "Ask somebody in your team for a link. It works once, and lets this account in."]],
    },
    account_not_taken: { title: "This account cannot be used here", lead: why, draws: "outside" },
    internal: { title: "Something broke on our side", lead: `It was nothing you did.${calm}`, draws: "gone", small: forWhoeverRuns("If it goes on", said.reference) },
    unavailable: { title: "You could not be signed in just now", lead: `${why}${calm}`, draws: "gone" },
  };
  const { title, lead, draws = "place", small } = pages[is] ?? { title: "You are not signed in yet", lead: why };
  show({ title, lead, draws, small: [...whose, ...(small ?? [])], place: who, who: who ? { name: who, says: who } : undefined, body: [await ways({ again: true }, sentBack)] });
}

/** An account that was to be added, or a member's own link: the person who began it says once more that it is theirs. */
function notTried(was: "add" | "own", is: string, why: string): void {
  if (was === "add") {
    return show({ title: "That account was not added", lead: `${why} Nothing has changed for the account you had.`, draws: "place", body: [deeds(["Go on", () => location.assign("/app/sign-in")])] });
  }
  if (is === "other_account") {
    return show({ title: "This link goes with another account", lead: why, draws: "outside", body: [deeds(["Sign in with that one", () => location.assign("/app/sign-in")])] });
  }
  if (is === "is_two_persons") {
    return show({
      title: "The team would have no owner left", lead: `Nothing has changed. ${why}`, draws: "place",
      small: [
        [bold("Was it the wrong account? "), "Run brigade board open on that computer once more, and sign in with another one."],
        [bold("Are both of them you? "), "On that computer, brigade board people shows the two, and brigade board join makes them one, which cannot be undone. Then run brigade board open once more."],
      ],
      body: [deeds(["Sign in without the link", () => location.assign("/app/sign-in")])],
    });
  }
  show({
    title: "You are not signed in yet", lead: `${why} Open your own link once more: it asks again whether it is yours, because nobody else should go on with it.`, draws: "place",
    small: [[bold("Its five minutes are over? "), "Run brigade board open once more."]],
  });
}

async function start(shows: () => unknown = () => (said.is ? sentBack() : isJoin ? join() : home())): Promise<void> {
  dropOld();
  try {
    await shows();
  } catch (error) {
    // A link is in this page and nowhere else, so it is not loaded anew for one more try.
    const again = () => start(shows);
    const asks = (isAgain: boolean) => Promise.all([answers("providers", {}), ...(isAgain ? [answers("me", {}), answers("link", mark ? { link: mark } : { again: true })] : [])]);
    show(error instanceof Failed ? failed(error, { asks, again }) : stopped(told(error), undefined, again));
  }
}
if (keepsNothing) show(noCookies(isJoin));
else void start();
