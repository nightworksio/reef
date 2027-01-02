// What the tests share: a project in a directory of its own, the binary that
// serves it, and a page that fails its test where the editor stops or is
// refused something by the page's own policy.

import { test as base, expect } from "@playwright/test";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer as createHttpServer } from "node:http";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const checkout = fileURLToPath(new URL("../../..", import.meta.url));

// The binary built with the editor in it: `just editor`, then `cargo build -p
// reef-cli`.
const reef = process.env.REEF_BIN ?? join(checkout, "target/debug/reef");

const TOML = `[project]
source = "en"
locales = ["nl", "ar"]

[[catalog]]
format = "laravel-json"
path = "lang/{locale}.json"

[[catalog]]
format = "i18next"
path = "app/{locale}.json"
`;

const FILES = {
  "reef.toml": TOML,
  "lang/en.json": {
    Hello: "Hello",
    "Paid on :date": "Paid on :date",
    "Sign out": "Sign out",
    "<img src=x onerror=alert(1)>": "<img src=x onerror=alert(1)>",
    Bye: "Bye",
  },
  "lang/nl.json": { Hello: "Hallo" },
  "lang/ar.json": { Hello: "مرحبا" },
  "app/en.json": { cart_one: "{{count}} item in your cart", cart_other: "{{count}} items in your cart" },
  "app/nl.json": { cart_one: "{{count}} ding in je mandje" },
  "app/ar.json": {},
};

export class Project {
  constructor(files = {}) {
    this.directory = mkdtempSync(join(tmpdir(), "reef-e2e-"));
    for (const [path, content] of Object.entries({ ...FILES, ...files })) {
      this.write(path, content);
    }
  }

  write(path, content) {
    const file = join(this.directory, path);
    mkdirSync(dirname(file), { recursive: true });
    const raw = typeof content === "string" || Buffer.isBuffer(content);
    writeFileSync(file, raw ? content : `${JSON.stringify(content, null, 4)}\n`);
  }

  // `more` at the end of reef.toml.
  configure(more) {
    this.write("reef.toml", this.text("reef.toml") + more);
    return this;
  }

  text(path) {
    return readFileSync(join(this.directory, path), "utf8");
  }

  read(path) {
    return JSON.parse(this.text(path));
  }
}

// A port nothing listens on.
export const free = () =>
  new Promise((resolve, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });

// The environment a server is run with: this one's, less what names a store
// or an address of somebody's own.
function environment(more) {
  const kept = { ...process.env, ...more };
  for (const name of ["DATABASE_URL", "LISTEN", "PORT"]) {
    if (!(name in more)) delete kept[name];
  }
  return kept;
}

class Running {
  said = "";

  constructor(project, port, command, env) {
    this.project = project;
    this.url = `http://localhost:${port}`;
    this.env = env;
    this.child = spawn(reef, command, { cwd: project.directory, env });
    this.gone = new Promise((resolve) => {
      this.child.once("exit", resolve);
      this.child.once("error", (error) => {
        this.said += error;
        resolve();
      });
    });
    for (const stream of [this.child.stdout, this.child.stderr]) {
      stream.on("data", (data) => (this.said += data));
    }
  }

  async listens() {
    await expect
      .poll(() => fetch(this.url).then((answer) => answer.status, () => 0), { message: "it listens", timeout: 15_000 })
      .toBe(200);
    return this;
  }

  // What `reef invite` says, run beside the server with its environment.
  invite(...options) {
    const cwd = this.project.directory;
    return execFileSync(reef, ["invite", ...options], { cwd, env: this.env, encoding: "utf8" });
  }

  async stop() {
    this.child.kill("SIGTERM");
    await this.gone;
  }
}

export async function edit(project) {
  const port = await free();
  return new Running(project, port, ["edit", "--port", String(port)], environment({})).listens();
}

// The store of a project that is served.
const stored = (project) => ({ DATABASE_URL: `sqlite:${join(project.directory, "reef.db")}` });

// What `reef sync` says of the project, which is well also where something is
// in conflict.
export function sync(project) {
  const options = { cwd: project.directory, env: environment(stored(project)), encoding: "utf8" };
  const { status, stdout, stderr } = spawnSync(reef, ["sync"], options);
  expect([0, 1], stdout + stderr).toContain(status);
  return stdout;
}

export async function serve(project, more = {}) {
  const port = await free();
  const env = environment({
    ...stored(project),
    LISTEN: `127.0.0.1:${port}`,
    REEF_URL: `http://localhost:${port}`,
    REEF_KEY: "a-key-of-the-tests-and-of-nothing-else",
    ...more,
  });
  return new Running(project, port, ["serve"], env).listens();
}

// A mail server that keeps the text of each mail it is sent.
export async function mailbox() {
  const mails = [];
  const server = createServer((socket) => {
    let mail = null;
    let rest = "";
    socket.write("220 mail.example ready\r\n");
    socket.on("error", () => {});
    socket.on("data", (data) => {
      const lines = (rest + data).split("\r\n");
      rest = lines.pop();
      for (const line of lines) {
        if (mail !== null) {
          if (line !== ".") {
            mail += `${line}\n`;
            continue;
          }
          mails.push(mail.replaceAll("=\n", "").replaceAll("=3D", "="));
          mail = null;
          socket.write("250 taken\r\n");
        } else if (line === "DATA") {
          mail = "";
          socket.write("354 go on\r\n");
        } else if (line === "QUIT") {
          socket.end("221 bye\r\n");
        } else {
          socket.write("250 mail.example\r\n");
        }
      }
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  return { port: server.address().port, mails, close: () => server.close() };
}

// An engine: a LibreTranslate that answers each text as `answers` says, with
// an error for one it does not name, and counts how often it was asked. It
// waits for `held` before it answers, where a test holds it back.
export async function engine(answers) {
  const stub = { asked: 0, held: Promise.resolve() };
  const server = createHttpServer((request, response) => {
    let body = "";
    request.on("data", (data) => (body += data));
    request.on("end", async () => {
      stub.asked += 1;
      await stub.held;
      const texts = JSON.parse(body).q.map((text) => answers[text]);
      const known = texts.every((text) => text !== undefined);
      response.writeHead(known ? 200 : 500, { "content-type": "application/json" });
      response.end(JSON.stringify(known ? { translatedText: texts } : { error: "secret of the service" }));
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  stub.toml = `\n[[engine]]\nid = "stub"\nkind = "libretranslate"\nurl = "http://127.0.0.1:${server.address().port}"\n`;
  stub.close = () => server.close();
  return stub;
}

// `serving(start)` waits for a server and stops it as the test ends, its
// project's directory with it.
export const test = base.extend({
  serving: async ({}, use) => {
    const started = [];
    await use(async (starting) => {
      const running = await starting;
      started.push(running);
      return running;
    });
    for (const running of started) {
      await running.stop();
      rmSync(running.project.directory, { recursive: true, force: true });
    }
  },
  context: async ({ context }, use) => {
    const wrong = [];
    context.on("weberror", (error) => wrong.push(String(error.error())));
    context.on("console", (message) => {
      if (/Content Security Policy|the editor stopped/.test(message.text())) wrong.push(message.text());
    });
    await use(context);
    expect(wrong, "the page went wrong").toEqual([]);
  },
});

export { expect };

// The page once whoever `running` invites with `options` signed in.
export async function entered(page, running, ...options) {
  const [link] = running.invite("--name", "Eve", ...options).split("\n");
  await page.goto(link);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(`${running.url}/queue/nl`);
}

// A device of `page`'s browser that holds passkeys, and knows whoever is there.
export async function device(page) {
  const chrome = await page.context().newCDPSession(page);
  await chrome.send("WebAuthn.enable");
  const { authenticatorId } = await chrome.send("WebAuthn.addVirtualAuthenticator", {
    options: {
      protocol: "ctap2",
      transport: "internal",
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  });
  return {
    passkeys: async () => (await chrome.send("WebAuthn.getCredentials", { authenticatorId })).credentials.length,
    knows: (isUserVerified) => chrome.send("WebAuthn.setUserVerified", { authenticatorId, isUserVerified }),
  };
}

// The people reef.toml names: Ada runs every language, Bo the Dutch, and Cy
// translates it.
export const PEOPLE = `
[editor]
auth = ["magic-link", "invite"]
[editor.people.ada]
email = "ada@example.test"
roles = ["admin"]
[editor.people.bo]
email = "bo@example.test"
locales = { nl = ["admin"] }
[editor.people.cy]
email = "cy@example.test"
locales = { nl = ["translator"] }
`;

// What `reef serve` mails through `mail` by.
export const mailing = (mail) => ({
  MAIL_THROUGH: "smtp",
  MAIL_FROM: "Reef <reef@example.test>",
  SMTP_HOST: "127.0.0.1",
  SMTP_PORT: String(mail.port),
  SMTP_SECURITY: "none",
});

// The page once `who`, whom reef.toml names, signed in by a link `mail` took.
export async function named(page, running, mail, who) {
  const before = mail.mails.length;
  await page.goto(running.url);
  await page.getByLabel("Your email address").fill(`${who}@example.test`);
  await page.keyboard.press("Enter");
  await expect.poll(() => mail.mails.length).toBe(before + 1);
  await page.goto(mail.mails[before].match(/http:\/\/localhost:\d+\/sign-in\?token=\S+/)[0]);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(`${running.url}/queue/nl`);
}

export const message = (url, locale, path, key) =>
  `${url}/message/${locale}?path=${encodeURIComponent(path)}&key=${encodeURIComponent(key)}`;

// What is said of the text in the fields: saved, or what is wrong with it.
// What is beside the message has words of its own for how it stands.
export const standing = (page) => page.locator("p.status");

// The drafts the browser of `page` keeps, by name, and anything else it does.
export const kept = (page) => page.evaluate(() => Object.entries(localStorage));
