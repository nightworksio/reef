// Starts the module `worker.sh` built inside workerd, Cloudflare's own runtime,
// behind the template's main module, and uses it as somebody who translates does:
// signs in by a mailed link, saves a translation, says something of it, has one
// translated again. It fails where any of it is not so. What stands in for the
// rest of the world is deploy/worker/tests/serving.mjs.
//
// The build is deploy/worker/build, and Miniflare is `npm ci`'s in
// deploy/worker/tests.
import assert from "node:assert/strict";
import { setTimeout as sleep } from "node:timers/promises";

import { BRANCH, DATABASE, ENGLISH, ISSUER, LONG, OBJECT, TOKEN, project, serving } from "../../deploy/worker/tests/serving.mjs";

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

// A budget of a run is held by no Worker, so no engine is asked, and the rest goes on.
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
  await eventually("why no engine is asked", () => logged.join("\n").includes("has no run to hold it to `[context.budget]` by"));
  const { version } = await message(reef, "bye");
  const saved = await ask("PUT", "/api/message", { ...place, key: "bye", texts: [{ when: "", text: "Doei" }], seen: version });
  assert.equal(saved.status, 200, JSON.stringify(saved));
  console.log("worker: with a budget of a run it asks no engine, and saves");
};

// One of a month is counted in the Worker's store: the engine is asked within it,
// and not past it.
const counted = (enough) => async (reef) => {
  const { ask, translated } = reef;
  await signedIn(reef);
  const suggested = await ask("POST", "/api/message/suggest", { ...place, key: "thanks" });
  assert.equal(suggested.status, enough ? 200 : 429, JSON.stringify(suggested));
  assert.equal(translated.length, enough ? 1 : 0);
  if (!enough) assert.ok(JSON.stringify(suggested.body).includes("this month"), JSON.stringify(suggested.body));
  console.log(`worker: a month's budget ${enough ? "has the engine asked" : "that is spent asks it nothing"}`);
};

// Whoever signs in at an OpenID provider is sent where it says, which the Worker
// asks it once, before it answers anybody. Two who come at once are not tried:
// of those a Worker that is starting answers the first alone
// (LUNARLIGHT-ADDITIONS.md).
const atProvider = async ({ asked, worker, url }) => {
  const begin = () => worker.dispatchFetch(`${url}/auth/with/oidc`, { redirect: "manual" });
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
await within(await serving(project('[store]\nbackend = "durable-object"\n'), OBJECT), inAnObject);
await within(await serving(project("[context.budget]\ntokens = 1000\n"), DATABASE), budgeted);
for (const [tokens, enough] of [[1000, true], [1, false]]) {
  const budget = `[context.budget]\ntokens = ${tokens}\nper = "month"\n`;
  await within(await serving(project(budget), DATABASE), counted(enough));
}
const oidc = project(`[editor.oidc]\nclient_id = "reef-1"\nissuer = "${ISSUER}"\n`).replace('"invite"]', '"invite", "oidc"]');
await within(await serving(oidc, DATABASE, { REEF_OIDC_SECRET: "oidc-of-the-test" }), atProvider);
const truth = (kept, more) => project(more).replace("[[catalog]]", `truth = "${kept}"\n[[catalog]]`);
const hybrid = '[store]\nbackend = "durable-object"\nsync_minutes = 1\n';
await within(await serving(truth("hybrid", hybrid), OBJECT), inStep(1));
const store = '[store]\nsync_minutes = 1\n[publish]\ninto = "commit"\n';
await within(await serving(truth("store", store), DATABASE), inStep(0));
const itself = `[publish]\nbranch = "${BRANCH}"\n`;
await within(await serving(truth("store", itself), DATABASE), refusing("REEF_BRANCH and `[publish] branch` are both"));
await within(await serving(project(), DATABASE, { REEF_FORGE_TOKEN: "" }), refusing("REEF_FORGE_TOKEN is missing"));
console.log("worker: one that is told wrong says what");
