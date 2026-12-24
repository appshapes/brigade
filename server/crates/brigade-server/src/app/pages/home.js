// Who you are here, and in which teams. The board itself takes this page's place when it is built.

import { acts, ask, heading, made, quiet, run, show, signIn } from "/app/app.js";

const said = {
  "#already-in": "You were in that team already. The link you opened still waits for the person it is for.",
  "#added": "That account is yours here too now.",
}[location.hash];
history.replaceState(null, "", location.pathname);

async function signedOut() {
  show(
    heading("Sign in to the Brigade Board"),
    quiet("The first time, you need a link from somebody in the team."),
    await signIn(),
  );
}

async function home() {
  let me;
  try {
    me = await ask("me");
  } catch (error) {
    if (error.code !== "unauthenticated") throw error;
    return signedOut();
  }
  const { account, teams } = me;
  const out = (everywhere) => async () => {
    await ask("sign-out", { everywhere });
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
      false,
    ),
  );
}

run(home);
