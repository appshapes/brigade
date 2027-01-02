// The built server with a team's board in it, and a provider that signs in whoever a test says: what the tests of the
// app on the real server need. `BRIGADE_SERVER` names the binary, as `target/debug/brigade-server`.

import assert from "node:assert/strict";
import { spawn, type ChildProcess } from "node:child_process";
import { createHash, createPrivateKey, createPublicKey, sign, X509Certificate } from "node:crypto";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { createServer, type Server } from "node:http";
import { Agent, request } from "node:https";
import { createServer as listener, type AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

export const BINARY = process.env.BRIGADE_SERVER;
const SECRET = "a-client-secret-for-tests";

/** The certificate that the first server of this run made for itself, and its key: the later ones have the same, so that a browser trusts them all. */
let certificate: { its: Buffer; key: Buffer } | undefined;

export interface File {
  path: string;
  text: string;
}

interface Example {
  board: number;
  files: File[];
  /** Two projects, for the board as it is after the first `board`. */
  projects: File[];
}

export async function example(): Promise<Example> {
  const example = JSON.parse(await readFile(join(import.meta.dirname, "../examples/files.json"), "utf8")) as Example;
  // Who is who is the server's to say, so a member pushes no such change.
  const others = (files: File[]) => files.filter(({ path }) => !path.startsWith("people/"));
  const before = others(example.files.slice(0, example.board));
  return { board: before.length, files: others(example.files), projects: example.projects };
}

const free = (): Promise<number> =>
  new Promise((found) => {
    const server = listener().listen(0, "127.0.0.1", () => {
      const { port } = server.address() as AddressInfo;
      server.close(() => found(port));
    });
  });

const listening = (server: Server): Promise<string> =>
  new Promise((found) => server.listen(0, "127.0.0.1", () => found(`http://127.0.0.1:${(server.address() as AddressInfo).port}`)));

/** Google, as far as a sign-in goes: its page signs in `who` at once, and its token says so. */
async function google(who: () => string): Promise<{ url: string; server: Server }> {
  const key = createPrivateKey({
    key: await readFile(join(import.meta.dirname, "../../testdata/app/signing-key.der")),
    format: "der",
    type: "pkcs8",
  });
  const codes = new Map<string, { challenge: string; nonce: string; who: string }>();
  const server = createServer((asked, answer) => {
    const url = new URL(asked.url!, `http://${asked.headers.host}`);
    const says = (value: unknown, status = 200) => answer.writeHead(status, { "Content-Type": "application/json" }).end(JSON.stringify(value));
    if (url.pathname.endsWith("/openid-configuration")) {
      const { origin } = url;
      return says({ issuer: origin, authorization_endpoint: `${origin}/authorize`, token_endpoint: `${origin}/token`, jwks_uri: `${origin}/keys` });
    }
    if (url.pathname === "/keys") return says({ keys: [{ ...createPublicKey(key).export({ format: "jwk" }), kid: "k1", use: "sig" }] });
    if (url.pathname === "/authorize") {
      const of = (name: string) => url.searchParams.get(name)!;
      const code = `code-${codes.size}`;
      codes.set(code, { challenge: of("code_challenge"), nonce: of("nonce"), who: who() });
      return answer.writeHead(302, { Location: `${of("redirect_uri")}?${new URLSearchParams({ state: of("state"), code })}` }).end();
    }
    let body = "";
    asked.on("data", (part) => (body += part));
    asked.on("end", () => {
      const form = new URLSearchParams(body);
      const code = codes.get(form.get("code") ?? "");
      const challenge = createHash("sha256").update(form.get("code_verifier") ?? "").digest("base64url");
      if (!code || code.challenge !== challenge || form.get("client_secret") !== SECRET) return says({ error: "invalid_grant" }, 400);
      const part = (value: unknown) => Buffer.from(JSON.stringify(value)).toString("base64url");
      const claims = {
        iss: url.origin, aud: form.get("client_id"), sub: `id of ${code.who}`, nonce: code.nonce, name: code.who,
        email: `${code.who.toLowerCase()}@example.com`, exp: Math.floor(Date.now() / 1000) + 3600,
      };
      const signed = `${part({ alg: "RS256", kid: "k1" })}.${part(claims)}`;
      says({ id_token: `${signed}.${sign("sha256", Buffer.from(signed), key).toString("base64url")}` });
    });
  });
  return { url: await listening(server), server };
}

export class Real {
  address = "";
  team = "";
  /** Whom the provider signs in. */
  who = "Kim";
  /** What the server wrote to its log since it started. */
  said = "";
  #owner = "";
  #secret = "";
  #port = 0;
  #agent = new Agent({ rejectUnauthorized: false, keepAlive: true });
  #process: ChildProcess | undefined;
  #provider: Server | undefined;
  #scratch = "";
  #log: string[] = [];

  /** `at` is the address people know the server by, when something stands before it, `more` what else its configuration of the app has, and `log` where it
   * writes: the feed is what a real one has. */
  static async start(files: File[], at: (port: number) => Promise<string> = async (port) => `https://localhost:${port}`, more: object = {}, log: "file" | "feed" = "file"): Promise<Real> {
    const real = new Real();
    real.#log = log === "file" ? ["--log", "file"] : [];
    try {
      await real.#starts(files, at, more);
    } catch (error) {
      // What is left open keeps the tests from ever ending, and then nobody reads why.
      await real.close();
      throw error;
    }
    return real;
  }

  async #starts(files: File[], at: (port: number) => Promise<string>, more: object): Promise<void> {
    const scratch = (this.#scratch = await mkdtemp(join(tmpdir(), "brigade-app-")));
    const { url, server } = await google(() => this.who);
    this.#provider = server;
    const port = await free();
    this.address = await at(port);
    await writeFile(join(scratch, "secret"), SECRET);
    const provider = { name: "google", client_id: "us-at-google", client_secret_file: join(scratch, "secret"), stand_in: url };
    await writeFile(join(scratch, "app.json"), JSON.stringify({ address: this.address, providers: [provider], ...more }));
    this.#port = port;
    const tls = join(this.data, "tls");
    if (certificate) {
      await mkdir(tls, { recursive: true, mode: 0o700 });
      await writeFile(join(tls, "certificate.pem"), certificate.its);
      await writeFile(join(tls, "key.pem"), certificate.key, { mode: 0o600 });
    }
    await this.runs();
    certificate ??= { its: await readFile(join(tls, "certificate.pem")), key: await readFile(join(tls, "key.pem")) };
    const made = await this.#ask("/v1/team/create", { team_name: "harbour", human_label: "dana@example.com" });
    this.#owner = made.credential as string;
    this.team = made.team_ref as string;
    this.#secret = made.join_secret as string;
    await this.push(files);
  }

  /** Starts the server on its data, and says how long that took, in milliseconds. */
  async runs(): Promise<number> {
    const [scratch, from] = [this.#scratch, Date.now()];
    await rm(join(scratch, "address"), { force: true });
    this.#process = spawn(
      resolve(BINARY!),
      ["--data", this.data, "--listen", `127.0.0.1:${this.#port}`, "--address-file", join(scratch, "address"),
        ...this.#log, "--tls-self-signed", "--app-config", join(scratch, "app.json")],
      { stdio: ["ignore", "ignore", "pipe"] },
    );
    this.said = "";
    this.#process.on("error", (error) => (this.said += error.message));
    this.#process.stderr!.on("data", (part) => (this.said += part));
    const end = Date.now() + 30_000;
    while (!(await readFile(join(scratch, "address"), "utf8").catch(() => "")).endsWith("\n")) {
      assert.ok(this.#process.exitCode === null && Date.now() < end, `the server did not start:\n${this.said}`);
      await new Promise((then) => setTimeout(then, 20));
    }
    return Date.now() - from;
  }

  /** Ends the server, as a crash does unless `signal` is another. */
  async ends(signal: NodeJS.Signals = "SIGKILL"): Promise<void> {
    // One that never started, or has ended, tells of no end.
    if (!this.#process || this.#process.exitCode !== null || this.#process.signalCode !== null) return;
    const ended = new Promise((then) => this.#process!.once("exit", then));
    this.#process.kill(signal);
    await ended;
  }

  get pid(): number {
    return this.#process!.pid!;
  }

  /**
   * What has Chromium trust the certificate of this run's servers, and no other. Where it only puts up with one
   * (`ignoreHTTPSErrors`), each new connection is refused first and its request starts over. A page that is opened while others wait for
   * a connection is handed theirs, which are refused too, and after 32 starts Chromium gives up: `ERR_TOO_MANY_RETRIES` (work item 827).
   * It also keeps no file of such a server.
   */
  async trusted(): Promise<string[]> {
    const { publicKey } = new X509Certificate(await readFile(join(this.data, "tls/certificate.pem")));
    const key = createHash("sha256").update(publicKey.export({ type: "spki", format: "der" })).digest("base64");
    return [`--ignore-certificate-errors-spki-list=${key}`];
  }

  get data(): string {
    return join(this.#scratch, "data");
  }

  /** Asks as the Brigade of the team's owner does, or as one that is in no team yet. */
  #ask(path: string, body: unknown, credential = this.#owner): Promise<Record<string, unknown>> {
    return new Promise((done, failed) => {
      const headers = { "Content-Type": "application/json", ...(credential && { Authorization: `Bearer ${credential}` }) };
      const asked = request({ host: "127.0.0.1", port: this.#port, path, method: "POST", headers, agent: this.#agent }, (answer) => {
        let text = "";
        answer.on("data", (part) => (text += part));
        answer.on("end", () => {
          const { ok, result, error } = JSON.parse(text);
          if (ok) done(result);
          else failed(new Error(`${path}: ${JSON.stringify(error)}`));
        });
      });
      asked.on("error", failed);
      asked.end(JSON.stringify(body));
    });
  }

  member(name: string, body: object): Promise<Record<string, unknown>> {
    return this.#ask(`/v1/board/${name}`, { team_ref: this.team, ...body });
  }

  async push(files: File[]): Promise<void> {
    for (let from = 0; from < files.length; from += 100) {
      const changes = files.slice(from, from + 100).map(({ path, text }) => ({ path, content: text }));
      await this.member("push", { changes });
    }
  }

  /** A session of the owner's on the roster. */
  async session(): Promise<{ says(sentence: string): Promise<unknown>; ends(): Promise<unknown> }> {
    const { session_id } = await this.#ask("/v1/session/register", {
      team_ref: this.team, harness: "claude-code", harness_version: "1", session_name: "alpha", activity: "busy", inbound: "accept", lease_seconds: 600,
    });
    return {
      says: (session_description) => this.#ask("/v1/session/heartbeat", { session_id, heartbeat: { session_description } }),
      ends: () => this.#ask("/v1/session/close", { session_id }),
    };
  }

  /** Another computer joins the team, and calls its user so; or the one of that credential calls its user by another name now. */
  async joins(human_label: string, credential = ""): Promise<string> {
    return ((await this.#ask("/v1/team/join", { join_secret: this.#secret, human_label }, credential)).credential as string) ?? credential;
  }

  async invitation(name: string): Promise<string> {
    return (await this.member("invite", { name })).link as string;
  }

  /** A computer's own link, for a browser of whoever is at it: the owner's, or the one of that credential. */
  async own(credential = this.#owner): Promise<string> {
    return (await this.#ask("/v1/board/open", { team_ref: this.team }, credential)).link as string;
  }

  async close(): Promise<void> {
    this.#agent.destroy();
    this.#provider?.close();
    await this.ends("SIGTERM");
    await rm(this.#scratch, { recursive: true, force: true });
  }
}

/** Trello, as far as one made-up board goes that Kim added the server's account to. Its limits and its refusals are the server's own tests' to say. */
export async function atTrello(): Promise<{ config: object; close: () => Promise<void> }> {
  const ACCOUNT = "aaaaaaaaaaaaaaaaaaaaaa01";
  const read = async (kind: string) => JSON.parse(await readFile(join(import.meta.dirname, `../../crates/brigade-connect/testdata/boards/ferry-app/1.${kind}.json`), "utf8"));
  const [board, history] = [await read("board"), await read("actions")];
  const inCard = board.cards.map((card: { id: string }) => ({ ...card, checklists: board.checklists.filter(({ idCard }: { idCard: string }) => idCard === card.id) }));
  const added = [{ id: "6b4000010000000000000000", type: "addMemberToBoard", date: new Date().toISOString(), data: { idMemberAdded: ACCOUNT }, memberCreator: { id: "aaaaaaaaaaaaaaaaaaaaaa02", fullName: "Kim Ortiz", username: "kim" } }];
  const server = createServer((asked, answer) => {
    const { pathname, searchParams } = new URL(asked.url!, "http://trello");
    const said: Record<string, unknown> = {
      // The server asks who it is, and for its boards and its workspaces, at one address.
      "/1/members/me": {
        id: ACCOUNT, username: "brigadesync", fullName: "Brigade (sync)",
        boards: [{ ...board, cards: undefined, idMemberCreator: "aaaaaaaaaaaaaaaaaaaaaa02" }], organizations: [],
      },
      [`/1/boards/${board.id}`]: { ...board, cards: undefined, checklists: undefined },
      [`/1/boards/${board.id}/cards/visible`]: inCard.filter(({ closed }: { closed: boolean }) => !closed),
      [`/1/boards/${board.id}/cards/all`]: board.cards,
      [`/1/boards/${board.id}/actions`]: searchParams.get("filter")?.includes("addMemberToBoard") ? added : history,
    };
    const one = said[pathname];
    answer.writeHead(one ? 200 : 404, { "Content-Type": "application/json" }).end(JSON.stringify(one ?? "not found"));
  });
  const url = await listening(server);
  const scratch = await mkdtemp(join(tmpdir(), "brigade-trello-"));
  const file = join(scratch, "word");
  await writeFile(file, "aWordForTests");
  return {
    config: { mail_address: "brigade@ferry.example", api_key_file: file, token_file: file, stand_in: url },
    close: async () => {
      server.closeAllConnections();
      await new Promise((over) => server.close(over));
      await rm(scratch, { recursive: true, force: true });
    },
  };
}
