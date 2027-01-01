// Starts the module `worker.sh` built inside workerd, Cloudflare's own runtime,
// behind the template's main module, and uses it as somebody who translates does:
// signs in by a mailed link, saves a translation, says something of it, has one
// translated again. GitHub, the mail's service and the engine are stood in for
// here, and nothing leaves this machine. It fails where any of it is not so.
//
// The build is deploy/worker/build, and Miniflare is `npm ci`'s in
// deploy/worker/tests.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, relative } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const template = join(import.meta.dirname, "../../deploy/worker");
const { Miniflare } = createRequire(join(template, "tests/from.js"))("miniflare");
const built = join(template, "build");

const NAME = "reef";
const SITE = "https://translate.example";
const ISSUER = "https://id.example";
// 32 characters, the fewest what signs a link has.
const LONG = "0123456789abcdef".repeat(2);
const TOKEN = "github_pat_of_the_test";
const BRANCH = "reef/translations";
const ENGLISH = '{\n  "bye": "Bye",\n  "hello": "Hello",\n  "thanks": "Thanks"\n}\n';
const DUTCH = '{\n  "hello": "Hallo"\n}\n';

// The database the template binds.
const DATABASE = { REEF_DB: { type: "d1", id: "reef" } };

const project = (more = "") => `[project]
source = "en"
locales = ["nl"]
layer = "serverless"
[[catalog]]
format = "i18next"
path = "locales/{locale}.json"
[[engine]]
id = "deepl"
kind = "deepl"
secret = "DEEPL_KEY"
[route]
default = ["deepl"]
[editor]
auth = ["magic-link", "invite"]
[editor.people.ada]
email = "ada@example.test"
roles = ["admin"]
${more}`;

// GitHub's API of one repository, as much of it as a branch's files ask for:
// each commit with every file it left, and what is made on the way to one.
const github = () => {
  const commits = [{ sha: "1".padStart(40, "0"), message: "The first", files: { "locales/en.json": ENGLISH, "locales/nl.json": DUTCH } }];
  const objects = new Map();
  const pulls = [];
  const head = () => commits.at(-1);
  // A commit, or the branch by its name.
  const at = (reference) => (reference === BRANCH ? head() : commits.find(({ sha }) => sha === reference));
  // As long as git's own, which nothing here holds it to.
  const sha = (content) => createHash("sha256").update(content).digest("hex").slice(0, 40);
  const named = (value) => {
    const name = sha(JSON.stringify(value) + objects.size);
    objects.set(name, value);
    return name;
  };
  const tree = ({ files }, directory, deep) => {
    const entries = new Map();
    for (const [path, content] of Object.entries(files)) {
      if (!path.startsWith(directory)) continue;
      const parts = path.slice(directory.length).split("/");
      const above = parts.length - 1;
      const deepest = deep ? above : Math.min(above, 1);
      for (let depth = 1; depth <= deepest; depth += 1) {
        const folder = parts.slice(0, depth).join("/");
        entries.set(folder, { path: folder, mode: "040000", type: "tree", sha: sha(folder) });
      }
      if (!deep && above > 0) continue;
      const own = parts.join("/");
      entries.set(own, { path: own, mode: "100644", type: "blob", sha: sha(content), size: Buffer.byteLength(content) });
    }
    return [...entries.values()];
  };
  const commit = (message, files) => commits.push({ sha: sha(message + commits.length), message, files: { ...head().files, ...files } });
  const graphql = ({ variables: { input } }) => {
    if (input === undefined) return { data: { repository: { id: "R_1", ref: { target: { oid: head().sha } } } } };
    const [{ name, beforeOid, afterOid, force }] = input.refUpdates;
    assert.deepEqual([name, force], [`refs/heads/${BRANCH}`, false]);
    if (beforeOid !== head().sha) {
      return { data: { updateRefs: null }, errors: [{ type: "UNPROCESSABLE", path: ["updateRefs"], message: "the branch moved on" }] };
    }
    const made = objects.get(afterOid);
    const files = objects.get(made.tree).tree.map(({ path, sha }) => [path, objects.get(sha)]);
    commit(made.message, Object.fromEntries(files));
    return { data: { updateRefs: { clientMutationId: null } } };
  };
  // What each request answers, by its method and what it asks for, of the rest
  // of its path.
  const routes = {
    "GET branches": (name) =>
      name === BRANCH ? { name, protected: false, commit: { sha: head().sha, commit: { tree: { sha: `tree-${head().sha}` } } } } : undefined,
    "GET git/trees": (wanted, query) => {
      const [reference, directory = ""] = wanted.split(":");
      const entries = tree(at(reference), directory && `${directory}/`, query.has("recursive"));
      return entries.length > 0 ? { sha: "t", tree: entries, truncated: false } : undefined;
    },
    "GET git/commits": (reference) => ({ sha: reference, tree: { sha: `tree-${reference}` } }),
    "GET ": () => ({ id: 1, name: "app", full_name: "acme/app", html_url: "https://github.com/acme/app", default_branch: "main" }),
    "GET compare": () => ({ ahead_by: commits.length - 1, behind_by: 0 }),
    "GET pulls": () => pulls,
    "POST pulls": (_, __, { title, body, head: name, base }) => {
      assert.deepEqual([name, base], [BRANCH, "main"]);
      const number = pulls.length + 1;
      const html_url = `https://github.com/acme/app/pull/${number}`;
      const from = { ref: name, sha: head().sha, repo: { full_name: "acme/app" } };
      pulls.push({ number, title, body, html_url, state: "open", created_at: "2026-12-01T00:00:00Z", base: { ref: base }, head: from });
      return pulls.at(-1);
    },
    "GET contents": (path, query) => {
      const content = at(query.get("ref")).files[path];
      if (content === undefined) return undefined;
      const encoded = Buffer.from(content).toString("base64");
      return { type: "file", encoding: "base64", path, size: Buffer.byteLength(content), content: encoded, sha: sha(content) };
    },
    "PUT contents": (path, _, body) => {
      const held = head().files[path];
      if ((held && sha(held)) !== body.sha) return undefined;
      commit(body.message, { [path]: Buffer.from(body.content, "base64").toString() });
      return { content: null, commit: { sha: head().sha } };
    },
    "POST git/blobs": (_, __, body) => ({ sha: named(Buffer.from(body.content, "base64").toString()) }),
    "POST git/trees": (_, __, body) => ({ sha: named({ base: body.base_tree, tree: body.tree }) }),
    "POST git/commits": (_, __, body) => ({ sha: named({ message: body.message, tree: body.tree }) }),
  };
  const answer = (method, path, query, body) => {
    const parts = path.split("/").slice(1);
    const kind = parts.splice(0, parts[0] === "git" ? 2 : 1).join("/");
    return routes[`${method} ${kind}`]?.(parts.join("/"), query, body);
  };
  return { commits, commit, head, pulls, answer, graphql };
};

// What the Worker is served with: `state` its bindings, and `vars` beside those
// every one here has. It answers what was asked of it and what it asked.
const serving = async (toml, state, vars = {}) => {
  const hub = github();
  const asked = [];
  const mails = [];
  const translated = [];
  const logged = [];
  const outside = async (request) => {
    const url = new URL(request.url);
    const sent = await request.text();
    const body = sent === "" ? undefined : JSON.parse(sent);
    asked.push(`${request.method} ${url.host}${decodeURIComponent(url.pathname)}`);
    if (url.host === "api.github.com") {
      assert.equal(request.headers.get("authorization"), `Bearer ${TOKEN}`);
      if (url.pathname === "/graphql") return Response.json(hub.graphql(body));
      const path = decodeURIComponent(url.pathname).replace("/repos/acme/app", "");
      const answer = hub.answer(request.method, path, url.searchParams, body);
      if (answer === undefined) return Response.json({ message: "Not Found" }, { status: 404 });
      return Response.json(answer, { status: request.method === "POST" ? 201 : 200 });
    }
    if (url.host === "api.postmarkapp.com") {
      mails.push(body);
      return Response.json({ ErrorCode: 0, Message: "OK", MessageID: "1" });
    }
    if (url.host === "api.deepl.com") {
      translated.push(sent);
      return Response.json({ translations: body.text.map(() => ({ detected_source_language: "EN", text: "Bedankt" })) });
    }
    if (request.url === `${ISSUER}/.well-known/openid-configuration`) {
      // As long as a provider may take, so that the Worker has to wait for it.
      await sleep(200);
      const at = { authorization_endpoint: `${ISSUER}/authorize`, token_endpoint: `${ISSUER}/token`, jwks_uri: `${ISSUER}/keys` };
      return Response.json({ issuer: ISSUER, ...at, response_types_supported: ["code"] });
    }
    return Response.json({ message: "nobody is here" }, { status: 599 });
  };
  const read = (path) => readFileSync(join(built, path), "utf8");
  const files = readdirSync(built, { recursive: true, withFileTypes: true }).filter((file) => file.isFile());
  const scripts = files.map((file) => relative(built, join(file.parentPath, file.name))).filter((path) => path.endsWith(".js"));
  const text = (value) => ({ type: "text", value });
  const told = {
    REEF_URL: SITE,
    REEF_KEY: LONG,
    REEF_FORGE: "github",
    REEF_REPOSITORY: "acme/app",
    REEF_BRANCH: BRANCH,
    REEF_FORGE_TOKEN: TOKEN,
    MAIL_THROUGH: "postmark",
    MAIL_FROM: "Reef <reef@example.test>",
    POSTMARK_TOKEN: "postmark-of-the-test",
    DEEPL_KEY: "deepl-of-the-test",
    ...vars,
  };
  const config = {
    name: NAME,
    compatibilityDate: "2026-07-01",
    manifest: {
      mainModule: "reef.mjs",
      modulesRoot: template,
      modules: {
        "reef.mjs": { type: "esm", contents: readFileSync(join(template, "reef.mjs"), "utf8") },
        "reef.toml": { type: "text", contents: toml },
        "build/app_bg.wasm": { type: "wasm", contents: readFileSync(join(built, "app_bg.wasm")) },
        ...Object.fromEntries(scripts.map((path) => [`build/${path}`, { type: "esm", contents: read(path) }])),
      },
    },
    env: { ...state, ...Object.fromEntries(Object.entries(told).map(([name, value]) => [name, text(value)])) },
    // The template's own class, whether or not this Worker keeps its state there.
    exports: { Held: { type: "durable-object", storage: "sqlite" } },
  };
  const worker = new Miniflare({
    cf: false,
    handleStructuredLogs: ({ level, message }) => logged.push(`${level} ${message}`),
    workers: [{ config, dev: { outboundService: { type: "fetcher", handler: outside } } }],
  });
  await worker.ready;
  let cookie = "";
  // Asks as the editor's page does, with whoever signed in.
  const ask = async (method, path, body) => {
    const headers = { origin: SITE, ...(cookie && { cookie }), ...(body && { "content-type": "application/json" }) };
    const answer = await worker.dispatchFetch(`${SITE}${path}`, { method, headers, body: body && JSON.stringify(body) });
    const set = answer.headers.getSetCookie().map((one) => one.split(";")[0]);
    if (set.length > 0) cookie = set.join("; ");
    const text = await answer.text();
    const json = (answer.headers.get("content-type") ?? "").includes("json");
    return { status: answer.status, body: json && text !== "" ? JSON.parse(text) : text };
  };
  return { hub, asked, mails, translated, logged, worker, ask };
};

// `use` made of what `serving` answers, which is stopped after it; where it
// fails, what the Worker wrote on its console is said first.
const within = async (reef, use) => {
  try {
    await use(reef);
  } catch (error) {
    console.error(reef.logged.join("\n"));
    throw error;
  } finally {
    await reef.worker.dispose();
  }
};

const eventually = async (what, holds) => {
  for (let tries = 0; tries < 100; tries += 1) {
    if (holds()) return;
    await sleep(50);
  }
  assert.fail(`${what} never came`);
};

const signedIn = async ({ ask, mails }) => {
  assert.equal((await ask("GET", "/api/project")).status, 401);
  assert.ok((await ask("POST", "/auth/link", { email: "ada@example.test" })).status < 300);
  await eventually("the mail of a link", () => mails.length > 0);
  const token = /\/sign-in\?token=(\S+)/.exec(mails.at(-1).TextBody)[1];
  assert.ok((await ask("POST", "/auth/link/open", { token })).status < 300);
  assert.equal((await ask("GET", "/auth/me")).status, 200);
};

const message = async ({ ask }, key) => (await ask("GET", `/api/message?locale=nl&path=locales/nl.json&key=${key}`)).body;
const place = { locale: "nl", path: "locales/nl.json" };

// What everything the Worker wrote and answered must not hold.
const kept = [TOKEN, "postmark-of-the-test", "deepl-of-the-test", "oidc-of-the-test", LONG];

const used = async (reef) => {
  const { hub, asked, translated, logged, worker, ask } = reef;
  assert.deepEqual(await ask("GET", "/health"), { status: 200, body: "ok" });
  assert.equal((await ask("GET", "/")).status, 200);
  for (const path of ["/api/project", "/api/queue?locale=nl", "/api/invites"]) {
    assert.equal((await ask("GET", path)).status, 401, path);
  }
  assert.deepEqual(asked, [], "somebody unknown had the Worker ask outside");

  await signedIn(reef);
  assert.equal((await ask("GET", "/api/project")).body.source, "en");
  const queue = (await ask("GET", "/api/queue?locale=nl")).body;
  assert.deepEqual(queue.messages.map(({ key }) => key), ["bye", "hello", "thanks"]);

  // A translation saved is one commit of the catalog and its record, which
  // leaves every other line as it was.
  const seen = (await message(reef, "bye")).version;
  const bye = { ...place, key: "bye", texts: [{ when: "", text: "Doei" }] };
  const saved = await ask("PUT", "/api/message", { ...bye, seen });
  assert.equal(saved.status, 200, JSON.stringify(saved));
  assert.equal(hub.commits.length, 2);
  assert.equal(hub.head().message, "Update the translations");
  assert.ok(hub.head().files["locales/nl.json"].includes('"hello": "Hallo"'));
  assert.ok(hub.head().files["locales/nl.json"].includes('"bye": "Doei"'));
  assert.ok(hub.head().files[".reef/state/nl/locales/nl.json.jsonl"].includes("person:ada"));
  assert.equal(hub.head().files["locales/en.json"], ENGLISH);

  // One of a message somebody changed on the branch writes nothing.
  const { version } = await message(reef, "bye");
  hub.commit("Another's", { "locales/nl.json": hub.head().files["locales/nl.json"].replace("Doei", "Dag") });
  const stale = await ask("PUT", "/api/message", { ...bye, seen: version });
  assert.equal(stale.status, 409, JSON.stringify(stale));
  assert.equal(hub.commits.length, 3);

  // Two at once of one catalog: neither waits for the other without end, and
  // what is answered as saved is there.
  const both = { hello: "Hoi", bye: "Tot ziens" };
  const at = Object.fromEntries(await Promise.all(Object.keys(both).map(async (key) => [key, (await message(reef, key)).version])));
  const save = ([key, text]) => ask("PUT", "/api/message", { ...place, key, texts: [{ when: "", text }], seen: at[key] });
  const saves = await Promise.all(Object.entries(both).map(save));
  assert.ok(saves.some(({ status }) => status === 200), JSON.stringify(saves));
  for (const [index, text] of Object.values(both).entries()) {
    assert.ok([200, 409].includes(saves[index].status), JSON.stringify(saves));
    assert.equal(hub.head().files["locales/nl.json"].includes(`"${text}"`), saves[index].status === 200);
  }
  assert.equal(hub.commits.length, 3 + saves.filter(({ status }) => status === 200).length);

  // What is said and done is in the database.
  assert.equal((await ask("POST", "/api/message/comments", { ...place, key: "bye", text: "Too short?" })).status, 201);
  const history = (await ask("GET", "/api/message/history?locale=nl&path=locales/nl.json&key=bye")).body;
  assert.ok(JSON.stringify(history).includes("person:ada"), JSON.stringify(history));

  // A translation again is a job, which the cron trigger has done.
  const job = { locale: "nl", messages: [{ path: "locales/nl.json", key: "thanks" }] };
  const queued = await ask("POST", "/api/translate", job);
  assert.equal(queued.status, 202, JSON.stringify(queued));
  assert.equal(translated.length, 0);
  const commits = hub.commits.length;
  const runtime = await worker.getWorker();
  assert.equal((await runtime.scheduled({ cron: "* * * * *", scheduledTime: new Date() })).outcome, "ok");
  assert.equal(translated.length, 1);
  assert.equal(hub.commits.length, commits + 1);
  assert.ok(hub.head().files["locales/nl.json"].includes('"thanks": "Bedankt"'));

  assert.equal((await ask("POST", "/auth/out")).status < 300, true);
  assert.equal((await ask("GET", "/api/project")).status, 401);
  for (const secret of kept) {
    assert.ok(!logged.join("\n").includes(secret), "the log holds a secret");
    assert.ok(!translated.join("\n").includes(secret), "an engine was sent a secret");
  }
  console.log(`worker: used in workerd over D1, with ${asked.length} requests outside`);
};

const inAnObject = async (reef) => {
  await signedIn(reef);
  const said = await reef.ask("POST", "/api/message/comments", { ...place, key: "hello", text: "Fine" });
  assert.equal(said.status, 201, JSON.stringify(said));
  console.log("worker: used in workerd over a Durable Object");
};

// Where the truth is in the store, the trigger fills it from the branch, and
// brings what somebody saved to the branch, as one commit.
const inStep = (pulls) => async (reef) => {
  const { hub, ask, worker } = reef;
  await signedIn(reef);
  const empty = await ask("GET", "/api/queue?locale=nl");
  assert.equal(empty.status, 409, JSON.stringify(empty));
  assert.ok(JSON.stringify(empty.body).includes("by itself, every minute:"), JSON.stringify(empty.body));
  const runtime = await worker.getWorker();
  const fires = async () => assert.equal((await runtime.scheduled({ cron: "* * * * *", scheduledTime: new Date() })).outcome, "ok");
  await fires();
  assert.equal(hub.commits.length, 1, "nothing changed, and something was committed");
  const { version } = await message(reef, "bye");
  const saved = await ask("PUT", "/api/message", { ...place, key: "bye", texts: [{ when: "", text: "Doei" }], seen: version });
  assert.equal(saved.status, 200, JSON.stringify(saved));
  assert.ok(!hub.head().files["locales/nl.json"].includes("Doei"), "the store's edit is in the file before a sync");
  const english = ENGLISH.replace("Thanks", "Thank you");
  hub.commit("Another's", { "locales/en.json": english });
  const before = hub.commits.length;
  await fires();
  assert.equal(hub.commits.length, before + 1, reef.logged.join("\n"));
  assert.ok(hub.head().files["locales/nl.json"].includes('"bye": "Doei"'));
  assert.ok(hub.head().files["locales/nl.json"].includes('"hello": "Hallo"'));
  assert.equal(hub.head().files["locales/en.json"], english);
  assert.ok(JSON.stringify(await message(reef, "thanks")).includes("Thank you"));
  await fires();
  assert.equal(hub.commits.length, before + 1, "in step, and something was committed");
  // What is edited on the branch is in one pull request; a store is published
  // into the branch itself here.
  assert.equal(hub.pulls.length, pulls, reef.logged.join("\n"));
  console.log("worker: it keeps its store and the branch in step");
};

// A budget is held by no Worker, so no engine is asked, and the rest goes on.
const budgeted = async (reef) => {
  const { ask, asked, hub, logged, translated, worker } = reef;
  await signedIn(reef);
  const suggested = await ask("POST", "/api/message/suggest", { ...place, key: "thanks" });
  assert.equal(suggested.status, 200, JSON.stringify(suggested));
  assert.deepEqual(suggested.body.silent, [{ engine: "deepl", why: "it is not set up" }]);
  const job = { locale: "nl", messages: [{ path: "locales/nl.json", key: "thanks" }] };
  assert.equal((await ask("POST", "/api/translate", job)).status, 202);
  await (await worker.getWorker()).scheduled({ cron: "* * * * *", scheduledTime: new Date() });
  assert.equal(translated.length, 0);
  assert.ok(!asked.some((one) => one.includes("deepl")), asked.join("\n"));
  assert.equal(hub.commits.length, 1);
  await eventually("why no engine is asked", () => logged.join("\n").includes("cannot hold it to `[context.budget]`"));
  const { version } = await message(reef, "bye");
  const saved = await ask("PUT", "/api/message", { ...place, key: "bye", texts: [{ when: "", text: "Doei" }], seen: version });
  assert.equal(saved.status, 200, JSON.stringify(saved));
  console.log("worker: with a budget it asks no engine, and saves");
};

// Whoever signs in at an OpenID provider is sent where it says, which the Worker
// asks it once, before it answers anybody. Two who come at once are not tried:
// of those a Worker that is starting answers the first alone
// (LUNARLIGHT-ADDITIONS.md).
const atProvider = async ({ asked, worker }) => {
  const begin = () => worker.dispatchFetch(`${SITE}/auth/with/oidc`, { redirect: "manual" });
  for (const answer of [await begin(), await begin()]) {
    const to = new URL(answer.headers.get("location"));
    assert.equal(`${to.origin}${to.pathname}`, `${ISSUER}/authorize`);
    assert.equal(to.searchParams.get("client_id"), "reef-1");
  }
  assert.deepEqual(asked, ["GET id.example/.well-known/openid-configuration"]);
  console.log("worker: it waits for an OpenID provider, and sends people there");
};

// A Worker that cannot serve what it is told says so on its console, by the
// names of its settings, and answers nothing else.
const refusing = (why) => async (reef) => {
  assert.equal((await reef.ask("GET", "/health")).status, 503);
  await eventually(`"${why}"`, () => reef.logged.join("\n").includes(why));
  for (const secret of kept) assert.ok(!reef.logged.join("\n").includes(secret));
};

await within(await serving(project(), DATABASE), used);
const object = { REEF_OBJECT: { type: "durable-object", worker: NAME, exportName: "Held" } };
await within(await serving(project('[store]\nbackend = "durable-object"\n'), object), inAnObject);
await within(await serving(project("[context.budget]\ntokens = 1000\n"), DATABASE), budgeted);
const oidc = project(`[editor.oidc]\nclient_id = "reef-1"\nissuer = "${ISSUER}"\n`).replace('"invite"]', '"invite", "oidc"]');
await within(await serving(oidc, DATABASE, { REEF_OIDC_SECRET: "oidc-of-the-test" }), atProvider);
const truth = (kept, more) => project(more).replace("[[catalog]]", `truth = "${kept}"\n[[catalog]]`);
const hybrid = '[store]\nbackend = "durable-object"\nsync_minutes = 1\n';
await within(await serving(truth("hybrid", hybrid), object), inStep(1));
const store = '[store]\nsync_minutes = 1\n[publish]\ninto = "commit"\n';
await within(await serving(truth("store", store), DATABASE), inStep(0));
const itself = `[publish]\nbranch = "${BRANCH}"\n`;
await within(await serving(truth("store", itself), DATABASE), refusing("REEF_BRANCH and `[publish] branch` are both"));
await within(await serving(project(), DATABASE, { REEF_FORGE_TOKEN: "" }), refusing("REEF_FORGE_TOKEN is missing"));
console.log("worker: one that is told wrong says what");
