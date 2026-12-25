// Signs somebody in, and tells who is signed in already who they are here and lets them add another account.

import { acts, heading, made, quiet, run, show, signIn, signOut, whoIsIt } from "/app/plain.js";

const said = {
  "#already-in": "You were in that team already. The link you opened still waits for the person it is for.",
  "#added": "That account is yours here too now.",
}[location.hash];
// The page they come back to. The server takes an address of the app's and no other, so nothing is followed here.
const back = new URLSearchParams(location.search).get("back") ?? undefined;
history.replaceState(null, "", location.pathname + location.search);

async function signedOut() {
  show(
    heading("Sign in to the Brigade Board"),
    quiet("The first time, you need a link from somebody in the team."),
    await signIn({ back }),
  );
}

async function home() {
  let me;
  try {
    me = await whoIsIt();
  } catch (error) {
    if (error.code !== "unauthenticated") throw error;
    return signedOut();
  }
  const { account, teams } = me;
  const out = (everywhere) => async () => {
    await signOut(everywhere);
    await signedOut();
  };
  show(
    heading(`Hello, ${teams[0]?.name || account.name || account.address}`),
    ...(said ? [made("p", said)] : []),
    quiet(`You are signed in with ${account.address || account.name}.`),
    made(
      "ul",
      teams.map((team) =>
        made("li", [team.team_name, made("span", `${team.name}${team.owner ? ", the team's owner" : ""}`)]),
      ),
    ),
    acts(
      [
        ["To the board", async () => location.assign("/app/")],
        ["Sign out", out(false)],
        ["Sign out everywhere", out(true)],
        [
          "Add another account",
          async () => {
            show(
              heading("Add another account of yours"),
              made("p", "You sign in with either of them from then on, and are the same person."),
              await signIn({ add: true }, [["Back", home]]),
            );
          },
        ],
      ],
    ),
    quiet("What you wrote on the board in this browser and have not sent is deleted when you sign out."),
  );
}

run(home);
