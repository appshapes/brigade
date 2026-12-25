// What the app's pages share: a request to the server, and how a page is put together.

const page = document.getElementById("page");

// Whose page this is, once `me` has said it. The cookie is the whole browser's, so the server refuses what this page asks when
// another account signed in in another tab. The app's tabs hear who is signed in, and who signed out: what one person wrote
// there is not shown to the next.
let account;
const tell = (channel, id) => {
  const to = new BroadcastChannel(channel);
  to.postMessage(id);
  to.close();
};

/** Who is signed in. */
export async function whoIsIt() {
  const me = await ask("me");
  account = me.account.id;
  tell("brigade-signed-in", account);
  return me;
}

export async function signOut(everywhere) {
  await ask("sign-out", { everywhere });
  tell("brigade-signed-out", account);
  account = undefined;
}

/** Asks the server, and hands back the result or throws its sentence. */
export async function ask(name, body = {}) {
  let answer;
  try {
    const response = await fetch(`/app/api/${name}`, {
      method: "POST",
      headers: { "Content-Type": "application/json", "Brigade-App": "1", ...(account && name !== "me" && { "Brigade-Account": account }) },
      body: JSON.stringify(body),
    });
    answer = await response.json();
  } catch {
    throw Object.assign(new Error("The server could not be reached. Try again."), { code: "unavailable" });
  }
  if (!answer.ok) {
    throw Object.assign(new Error(answer.error.message), { code: answer.error.code });
  }
  return answer.result;
}

/** An element with its text and its children: nothing of anybody's is ever read as HTML. */
export function made(tag, content = [], of = {}) {
  const element = Object.assign(document.createElement(tag), of);
  element.append(...[content].flat());
  return element;
}

export function show(...parts) {
  page.replaceChildren(...parts);
}

export function heading(text) {
  document.title = `Brigade Board: ${text}`;
  return made("h1", text);
}

export function quiet(text) {
  return made("p", text, { className: "quiet" });
}

/** Buttons in a row, each a text and what it does; `wanted` marks the first as the one that is most likely wanted.
 * What one throws is shown under them. */
export function acts(list, wanted = true) {
  const said = made("p", "", { role: "alert" });
  const buttons = list.map(([text, act], at) =>
    made("button", text, {
      type: "button",
      className: wanted && at === 0 ? "first" : "",
      onclick: async () => {
        for (const button of buttons) button.disabled = true;
        said.textContent = "";
        try {
          await act();
        } catch (error) {
          said.textContent = error.message;
          for (const button of buttons) button.disabled = false;
        }
      },
    }),
  );
  return made("div", [made("div", buttons, { className: "acts" }), said]);
}

/** The buttons that go to a provider, with what the sign-in is for. */
export async function signIn(what = {}, also = []) {
  const { providers } = await ask("providers");
  const go = ({ name, title }) => [
    `Continue with ${title}`,
    async () => location.assign((await ask("sign-in", { ...what, provider: name })).url),
  ];
  return acts([...providers.map(go), ...also]);
}

export function day(time) {
  return new Date(time).toLocaleString(undefined, { dateStyle: "long", timeStyle: "short" });
}

/** Shows a page, or why it could not be. */
export async function run(draw) {
  try {
    await draw();
  } catch (error) {
    show(heading("This did not work"), made("p", error.message));
  }
}
