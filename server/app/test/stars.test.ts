// The stars as a tab shows them while the server answers late, refuses, or is asked by another browser.

import assert from "node:assert/strict";
import { test } from "node:test";
import { Failed } from "../src/core/ask.ts";
import { Stars, starsOf, withStars } from "../src/core/stars.ts";
import type { StarAnswer, StarAsk } from "../src/shapes.ts";

const turn = () => new Promise((then) => setImmediate(then));

/** A server that answers when it is told to. */
function server(stars: string[] = []) {
  const asked: { ask: StarAsk; answer(): Promise<unknown>; fail(): Promise<unknown>; lose(): Promise<unknown> }[] = [];
  const send = (ask: StarAsk) =>
    new Promise<StarAnswer>((done, failed) => {
      asked.push({
        ask,
        answer: () => {
          stars = stars.filter((one) => one !== ask.star);
          if (!ask.gone) stars.splice(ask.place ?? 0, 0, ask.star);
          done({ team_ref: ask.team_ref, stars: [...stars] });
          return turn();
        },
        fail: () => (failed(new Error("No.")), turn()),
        /** It is done, and nobody hears of it. */
        lose: () => {
          stars = stars.filter((one) => one !== ask.star);
          if (!ask.gone) stars.splice(ask.place ?? 0, 0, ask.star);
          failed(new Failed({ code: "unavailable", message: "The server could not be reached.", retryable: true }));
          return turn();
        },
      });
    });
  return { asked, send, others: (star: string) => void stars.push(star) };
}

test("each change is shown at once, and goes to the server after the one before it", async () => {
  const { asked, send, others } = server(["a"]);
  const kept = new Stars("t", send);
  kept.read(["a"]);
  const never = (text: string) => assert.fail(text);
  kept.put("b", 0, never);
  kept.put("a", undefined, never);
  assert.deepEqual([kept.shown, asked.length], [["b"], 1]);
  // Another browser's star comes with the first answer, and what is still on its way stays on top of it.
  others("c");
  await asked[0]!.answer();
  assert.deepEqual([kept.shown, asked[1]?.ask], [["b", "c"], { team_ref: "t", star: "a", gone: true }]);
  await asked[1]!.answer();
  assert.deepEqual([kept.shown, asked.length], [["b", "c"], 2]);
});

test("what the server does not take goes back and is said, and the next one goes on", async () => {
  const { asked, send } = server(["a"]);
  const kept = new Stars("t", send);
  kept.read(["a"]);
  const said: string[] = [];
  let told = 0;
  kept.subscribe(() => told++);
  kept.put("b", 0, (text) => said.push(text));
  kept.put("c", 1, (text) => said.push(text));
  await asked[0]!.fail();
  assert.deepEqual([kept.shown, said.length], [["a", "c"], 1]);
  await asked[1]!.answer();
  assert.deepEqual([kept.shown, told], [["a", "c"], 3]);
});

test("an answer to who is signed in that is older than a star does not take the star away", async () => {
  const kept = starsOf("u");
  let answer: (stars: string[]) => void = () => {};
  const asking = () => new Promise<{ teams: { team_ref: string; stars: string[]; put_away: [] }[] }>((done) => (answer = (stars) => done({ teams: [{ team_ref: "u", stars, put_away: [] }] })));
  const first = withStars(asking);
  answer(["a"]);
  await first;
  assert.deepEqual(kept.shown, ["a"]);
  const late = withStars(asking);
  // The page is no page here, so the request fails: what counts is that something was changed meanwhile.
  kept.put("b", 0, () => {});
  await turn();
  answer(["z"]);
  await late;
  assert.ok(!kept.shown.includes("z"));
});

test("one whose answer was lost is sent again, and nobody is told that it was not done", async () => {
  const { asked, send } = server(["a", "b"]);
  const kept = new Stars("t", send);
  kept.read(["a", "b"]);
  kept.put("a", undefined, (text) => assert.fail(text));
  await asked[0]!.lose();
  assert.deepEqual([kept.shown, asked.length], [["b"], 2]);
  await asked[1]!.answer();
  assert.deepEqual([kept.shown, asked.length], [["b"], 2]);
});

test("a star of another browser that came meanwhile stays when this one is refused", async () => {
  const { asked, send } = server(["a"]);
  const kept = new Stars("t", send);
  kept.read(["a"]);
  kept.put("b", 0, () => {});
  kept.read(["a", "c"]);
  await asked[0]!.fail();
  assert.deepEqual(kept.shown, ["a", "c"]);
});

test("of two answers to who is signed in the later question's stays, and somebody else's is not taken", async () => {
  const kept = starsOf("v");
  const answers: ((stars: string[]) => void)[] = [];
  const asking = () => new Promise<{ teams: { team_ref: string; stars: string[]; put_away: [] }[] }>((done) => answers.push((stars) => done({ teams: [{ team_ref: "v", stars, put_away: [] }] })));
  const [first, second] = [withStars(asking), withStars(asking)];
  answers[1]!(["new"]);
  await second;
  answers[0]!(["old"]);
  await first;
  assert.deepEqual(kept.shown, ["new"]);
  const other = withStars(asking, () => false);
  answers[2]!(["theirs"]);
  await other;
  assert.deepEqual(kept.shown, ["new"]);
});

test("a list that was asked for before a star was answered does not take that star away", async () => {
  const { asked, send } = server(["a"]);
  const kept = new Stars("w", send);
  kept.put("b", 0, () => {});
  const during = kept.moves;
  await asked[0]!.answer();
  assert.notEqual(kept.moves, during);
});

test("what still waits goes at once when the page does", async () => {
  const { asked, send } = server([]);
  const kept = new Stars("x", send);
  kept.put("a", 0, () => {});
  kept.put("b", 0, () => {});
  kept.put("a", undefined, () => {});
  kept.leave();
  assert.deepEqual(asked.map(({ ask }) => [ask.star, ask.gone ?? ask.place]), [["a", 0], ["b", 0], ["a", true]]);
  // They go side by side and can come in another order, so of one that was moved again and again the last place goes alone.
  const next = server(["a", "b", "c"]);
  const moved = new Stars("t", next.send);
  moved.read(["a", "b", "c"]);
  for (const place of [1, 2, 1, 0]) moved.put("c", place, () => {});
  moved.leave();
  assert.deepEqual(next.asked.map(({ ask }) => [ask.star, ask.place]), [["c", 1], ["c", 0]]);
});
