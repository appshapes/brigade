// The page of a link: whose team it is for, and whom to sign in with.

import { acts, ask, day, heading, made, quiet, run, show, signIn, whoIsIt } from "/app/plain.js";

// The secret stands after the "#", so no request for this page had it. It leaves the address, and with it the
// browser's history, before anything else happens.
const link = location.hash.slice(1);
history.replaceState(null, "", location.pathname);
// A link that is pasted while this page is open changes only what is after the "#", which loads nothing by itself.
addEventListener("hashchange", () => location.reload());

run(async () => {
  if (!link) {
    show(heading("Open your link again"), made("p", "The address of this page has no link in it any more."));
    return;
  }
  let of;
  try {
    of = await ask("link", { link });
  } catch (error) {
    // Whoever opens the link that let them in once more is on their way to the board.
    if (error.code === "conflict" && (await whoIsIt().then(() => true, () => false))) {
      location.replace("/app/");
      return;
    }
    throw error;
  }
  if (!of.installation) {
    const by = of.by.name || "Somebody in the team";
    show(
      heading(`${by} invited you to the board of ${of.team_name}`),
      made("p", `The invitation is for ${of.name}. Sign in with an account of yours, and it is you from then on.`),
      quiet(`It lets one person in, once, until ${day(of.ends_at)}.`),
      await signIn({ link }),
    );
    return;
  }
  const { human_label: label, joined_at: joined } = of.installation;
  const which = label ? `“${label}”` : "with no label";
  show(
    heading("Is this your Brigade?"),
    made("p", `This link is for the member ${which} of the team ${of.team_name}, which joined on ${day(joined)}.`),
    made("p", "Say yes only if you made the link yourself, on a computer of yours. Who signs in with it is that member."),
    acts([
      [
        "Yes, it is mine",
        async () => {
          const buttons = await signIn({ link, mine: true });
          show(heading(`Sign in to the board of ${of.team_name}`), buttons);
        },
      ],
      [
        "No",
        async () => {
          await ask("refuse-link", { link });
          show(
            heading("Nobody was signed in"),
            made("p", "The link is worth nothing any more. If somebody sent it to you, tell them: an invitation is what they want."),
          );
        },
      ],
    ]),
  );
});
