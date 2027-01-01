// What Reef's Worker is tested with: the module `worker.sh` built, started in
// workerd behind the template's main module, and GitHub, the mail's service and
// the engine stood in for. Nothing leaves this machine.
//
// `.github/scripts/worker.mjs` asks it as a program does, and the editor's tests
// (crates/reef-editor/e2e/tests/worker.spec.mjs) have a browser use it.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

import { Miniflare } from "miniflare";

const template = join(import.meta.dirname, "..");
const built = join(template, "build");

const NAME = "reef";
const SITE = "https://translate.example";
export const ISSUER = "https://id.example";
// 32 characters, the fewest what signs a link has.
export const LONG = "0123456789abcdef".repeat(2);
export const TOKEN = "github_pat_of_the_test";
export const BRANCH = "reef/translations";
export const ENGLISH = '{\n  "bye": "Bye",\n  "hello": "Hello",\n  "thanks": "Thanks"\n}\n';
const DUTCH = '{\n  "hello": "Hallo"\n}\n';

// The database the template binds.
export const DATABASE = { REEF_DB: { type: "d1", id: "reef" } };

// The Durable Object it binds in its place.
export const OBJECT = { REEF_OBJECT: { type: "durable-object", worker: NAME, exportName: "Held" } };

export const project = (more = "") => `[project]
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
// every one here has; on a `port` of this machine, where a browser is to reach
// it. It answers what was asked of it and what it asked.
export const serving = async (toml, state, vars = {}, port = undefined) => {
  const site = port === undefined ? SITE : `http://localhost:${port}`;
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
    REEF_URL: site,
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
    ...(port !== undefined && { host: "127.0.0.1", port }),
    handleStructuredLogs: ({ level, message }) => logged.push(`${level} ${message}`),
    workers: [{ config, dev: { outboundService: { type: "fetcher", handler: outside } } }],
  });
  await worker.ready;
  let cookie = "";
  // Asks as the editor's page does, with whoever signed in.
  const ask = async (method, path, body) => {
    const headers = { origin: site, ...(cookie && { cookie }), ...(body && { "content-type": "application/json" }) };
    const answer = await worker.dispatchFetch(`${site}${path}`, { method, headers, body: body && JSON.stringify(body) });
    const set = answer.headers.getSetCookie().map((one) => one.split(";")[0]);
    if (set.length > 0) cookie = set.join("; ");
    const text = await answer.text();
    const json = (answer.headers.get("content-type") ?? "").includes("json");
    return { status: answer.status, body: json && text !== "" ? JSON.parse(text) : text };
  };
  return { hub, asked, mails, translated, logged, worker, ask, url: site };
};
