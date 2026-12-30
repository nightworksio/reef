// What is beside a message: the glossary, the memory, the code, what an
// engine suggests, comments and history.

import { Project, edit, engine, entered, expect, kept, message, serve, test } from "../support.mjs";

const translation = (page) => page.getByRole("textbox", { name: "Translation" });
const part = (page, name) => page.locator("details.part", { hasText: name });
const status = (page) => page.locator(".status");

const GLOSSARY = `[[term]]
source = "Bye"
note = "<b onclick=alert(1)>What one says</b> as one goes."
locale.nl = { use = "Doei", forbid = ["<i>Later</i>"] }

[[term]]
source = "Hello"
keep = true
`;

const remembered = (source, target) =>
  `${JSON.stringify({ source, target, key: "k", origin: "human", state: "approved", at: "2026-12-01T00:00:00Z" })}\n`;

const BESIDE = {
  ".reef/glossary.toml": GLOSSARY,
  ".reef/memory/en-nl.jsonl": remembered("Bye", "Doei dan") + remembered("Hello", "Hoi"),
  "app/Bye.php": "<?php\n\necho '<script>'; echo __('Bye');\n",
};

const laravel = '\n[scan]\nroots = ["app"]\nframeworks = ["laravel"]\n';

const beside = () => new Project(BESIDE).configure(laravel);

test("the glossary, the memory and the code are shown beside a message, as text", async ({ page, serving }) => {
  const { url } = await serving(edit(beside()));
  page.on("dialog", () => expect(false, "nothing of a catalog runs").toBe(true));
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  const glossary = part(page, "Glossary (1)");
  await expect(glossary).toContainText("Bye: Doei, not <i>Later</i>");
  await expect(glossary).toContainText("<b onclick=alert(1)>What one says</b> as one goes.");
  await expect(glossary.locator("i, b[onclick]")).toHaveCount(0);
  await expect(part(page, "Translated before (1)")).toContainText("The same text");
  const code = part(page, "In the code (1)");
  await expect(code.locator("pre")).toBeHidden();
  await code.locator("summary").click();
  await expect(code).toContainText("app/Bye.php:3");
  await expect(code.locator("pre")).toContainText("echo '<script>'; echo __('Bye');");
  // Folded as somebody left it, at the next message too.
  await page.keyboard.press("Alt+ArrowUp");
  await page.keyboard.press("Alt+ArrowDown");
  await expect(code.locator("pre")).toBeVisible();
  // And where they go on in the moment they fold it, before the browser says
  // that they did.
  await code.locator("summary").evaluate((title) => {
    title.click();
    const init = { key: "ArrowUp", altKey: true, bubbles: true, cancelable: true };
    title.dispatchEvent(new KeyboardEvent("keydown", init));
  });
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText("Bye");
  await page.keyboard.press("Alt+ArrowDown");
  await expect(code).toHaveCount(1);
  await expect(code.locator("pre")).toBeHidden();

  await page.goto(message(url, "nl", "lang/nl.json", "Paid on :date"));
  await expect(page.getByText("No term of the glossary is in it.")).toBeVisible();
  await expect(page.getByText("The memory has nothing like it.")).toBeVisible();
  await expect(page.getByText("No place in the code was found that uses it.")).toBeVisible();
});

const PNG = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
  "base64",
);

test("the picture of a message is shown where one was taken, and to nobody else", async ({ page, serving }) => {
  const digest = "ab12";
  const index = {
    Bye: { digest, page: "/<b>login</b>", whole: false },
    Hello: { digest: "cd34", page: "/", whole: true },
  };
  const files = { ".reef/screens/index.json": index, [`.reef/screens/${digest}.png`]: PNG };
  const running = await serving(serve(new Project(files)));
  await entered(page, running, "--locale", "ar=translator");
  await page.goto(message(running.url, "nl", "lang/nl.json", "Bye"));
  const picture = part(page, "In the app").getByRole("img", {
    name: "The page /<b>login</b> of the app, with a box around this text",
  });
  await expect(picture).toBeVisible();
  await expect.poll(() => picture.evaluate((image) => image.naturalWidth)).toBe(1);
  await expect(part(page, "In the app")).toContainText("a part of the text alone");

  // One that is gone, and a message without one, say nothing.
  const gone = page.waitForResponse((answer) => answer.url().includes("digest=cd34"));
  await page.goto(message(running.url, "nl", "lang/nl.json", "Hello"));
  expect((await gone).status()).toBe(404);
  await expect(part(page, "In the app")).toHaveCount(0);
  await page.goto(message(running.url, "nl", "lang/nl.json", "Sign out"));
  await expect(page.getByText("No term of the glossary is in it.")).toBeVisible();
  await expect(part(page, "In the app")).toHaveCount(0);

  const signedOut = await fetch(`${running.url}/api/picture?digest=${digest}`);
  expect(signedOut.status).toBe(401);
});

test("a match is put in by a key or a button, is a draft, and what it replaced comes back", async ({ page, serving }) => {
  const { url, project } = await serving(edit(beside()));
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  const use = part(page, "Translated before").getByRole("button", { name: "Use this" });
  await expect(use).toHaveAttribute("aria-keyshortcuts", "Alt+Enter");
  await translation(page).fill("Tot later");
  await page.keyboard.press("Alt+Enter");
  await expect(translation(page)).toHaveValue("Doei dan");
  await expect(translation(page)).toBeFocused();
  await expect(status(page)).toContainText("Not saved yet.");
  await expect.poll(async () => (await kept(page)).map(([, draft]) => JSON.parse(draft).texts[0].text)).toEqual(["Doei dan"]);
  expect(project.read("lang/nl.json")).toEqual({ Hello: "Hallo" });

  await page.keyboard.press("Control+z");
  await expect(translation(page)).toHaveValue("Tot later");
  await page.getByRole("button", { name: "Redo" }).click();
  await expect(translation(page)).toHaveValue("Doei dan");
  // What is typed after it is not lost by a step back either.
  await translation(page).fill("Doei dan!");
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(translation(page)).toHaveValue("Tot later");
  await page.getByRole("button", { name: "Redo" }).click();
  await expect(translation(page)).toHaveValue("Doei dan!");

  await translation(page).fill("");
  await use.click();
  await expect(translation(page)).toHaveValue("Doei dan");
  await page.keyboard.press("Control+Enter");
  await expect(status(page)).toContainText("Saved.");
  expect(project.read("lang/nl.json").Bye).toBe("Doei dan");
  await expect(page.getByRole("button", { name: "Undo" })).toHaveCount(0);
});

test("the message is drawn before what is beside it, which says when it failed", async ({ page, serving }) => {
  const { url } = await serving(edit(beside()));
  let answer;
  const held = new Promise((resolve) => (answer = resolve));
  let failing = true;
  await page.route("**/api/message/context?**", async (route) => {
    await held;
    await (failing ? route.fulfill({ status: 500, body: "<html>" }) : route.continue());
  });
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  await expect(translation(page)).toBeFocused();
  await expect(page.getByText("Looking in the glossary and the memory…")).toBeVisible();
  await translation(page).fill("Doei");
  answer();
  await expect(page.getByText("Reef answered with something unexpected (500).")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
  failing = false;
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(part(page, "Glossary (1)")).toBeVisible();
  await expect(translation(page)).toHaveValue("Doei");
});

test("an engine is asked by its button alone, and what it says is held to the checks", async ({ page, serving }) => {
  const answers = { Bye: "Tot ziens" };
  const stub = await engine(answers);
  try {
    const { url, project } = await serving(edit(beside().configure(stub.toml)));
    await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
    await expect(part(page, "Translated before")).toBeVisible();
    expect(stub.asked).toBe(0);
    await page.getByRole("button", { name: "Suggest a translation" }).click();
    const suggested = page.getByRole("region", { name: "Suggested" });
    // The glossary asks for another word, so it is there to start from alone.
    await expect(suggested).toContainText("None passed the checks. This is the last, to start from.");
    await expect(suggested).toContainText("Tot ziens");
    await expect(suggested.locator(".found li")).toHaveCount(1);
    await expect(suggested.locator(".found li")).toContainText("Doei");
    expect(stub.asked).toBe(1);
    await expect(translation(page)).toHaveValue("");
    // The key takes what was asked for, before the memory.
    await page.keyboard.press("Alt+Enter");
    await expect(translation(page)).toHaveValue("Tot ziens");
    expect(project.read("lang/nl.json")).toEqual({ Hello: "Hallo" });

    // One that refuses is said in words, without what its service said.
    await page.goto(message(url, "nl", "lang/nl.json", "Sign out"));
    await page.getByRole("button", { name: "Suggest a translation" }).click();
    await expect(suggested).toContainText("No engine had a translation.");
    await expect(suggested).toContainText("stub: its service refused the request.");
    await expect(suggested).not.toContainText("secret of the service");

    // One that passes is the engine's own.
    answers["Sign out"] = "Uitloggen";
    await page.getByRole("button", { name: "Ask again" }).click();
    await expect(suggested).toContainText("By stub.");
    await expect(suggested).toContainText("Uitloggen");
    await expect(suggested.locator(".found li")).toHaveCount(0);
  } finally {
    stub.close();
  }
});

test("a suggestion for a message somebody left is dropped", async ({ page, serving }) => {
  const stub = await engine({ Bye: "Tot ziens" });
  let answer;
  stub.held = new Promise((resolve) => (answer = resolve));
  try {
    const { url } = await serving(edit(new Project().configure(stub.toml)));
    await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
    await page.getByRole("button", { name: "Suggest a translation" }).click();
    await expect(page.getByText("Asking the engines…")).toBeVisible();
    await page.keyboard.press("Alt+ArrowUp");
    await expect(page.getByRole("heading", { level: 1 })).not.toHaveText("Bye");
    const came = page.waitForResponse("**/api/message/suggest");
    answer();
    await came;
    await expect(page.getByRole("button", { name: "Suggest a translation" })).toBeVisible();
    await expect(page.getByText("Tot ziens")).toHaveCount(0);
    await expect(translation(page)).toHaveValue("");
  } finally {
    stub.close();
  }
});

test("no engine and no store are said in one quiet line each", async ({ page, serving }) => {
  const { url } = await serving(edit(new Project()));
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  await expect(page.getByText("Comments and history are kept where Reef has a store")).toHaveCount(1);
  await expect(page.getByLabel("Add a comment")).toHaveCount(0);
  await page.getByRole("button", { name: "Suggest a translation" }).click();
  await expect(page.getByText("No engine is set up for this language")).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a comment is added and shown as text, and the history says what was done", async ({ page, serving }) => {
  const running = await serving(serve(new Project()));
  await entered(page, running, "--role=reviewer");
  await page.goto(message(running.url, "nl", "lang/nl.json", "Bye"));
  await expect(page.getByText("Nothing was done to it here yet.")).toBeVisible();
  const comments = page.locator("details.part", { hasText: "Comments" });
  await comments.locator("summary").click();
  const field = page.getByLabel("Add a comment");
  await field.fill("<img src=x onerror=alert(1)> or Dag?");
  // Begun and not sent, it stays while somebody looks at another message.
  await page.keyboard.press("Alt+ArrowUp");
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText("Bye");
  await expect(field).toHaveValue("");
  await page.keyboard.press("Alt+ArrowDown");
  await expect(field).toHaveValue("<img src=x onerror=alert(1)> or Dag?");
  // The key that saves a translation sends the comment from its own field.
  await field.focus();
  await page.keyboard.press("Control+Enter");
  await expect(comments.locator("summary")).toHaveText("Comments (1)");
  await expect(comments.locator(".said-of-it")).toHaveText("<img src=x onerror=alert(1)> or Dag?");
  await expect(page.locator("img")).toHaveCount(0);
  await expect(field).toHaveValue("");
  expect(running.project.read("lang/nl.json")).toEqual({ Hello: "Hallo" });

  await translation(page).fill("Doei");
  await page.keyboard.press("Control+Enter");
  await expect(status(page)).toContainText("Saved.");
  const history = page.locator("details.part", { hasText: "History (1)" });
  await history.locator("summary").click();
  await expect(history).toContainText("wrote it, and it was reviewed");
});

test("a comment that was not sent stays, and signing out asks first", async ({ page, serving }) => {
  const running = await serving(serve(new Project()));
  await entered(page, running, "--role=reviewer");
  await page.getByRole("link", { name: /^Bye/ }).click();
  await page.locator("details.part summary", { hasText: "Comments" }).click();
  await page.getByLabel("Add a comment").fill("Dag?");
  await page.route("**/api/message/comments", (route) => route.abort());
  await page.getByRole("button", { name: "Comment", exact: true }).click();
  await expect(page.getByRole("alert")).toContainText("Reef does not answer.");
  await expect(page.getByLabel("Add a comment")).toHaveValue("Dag?");
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByRole("dialog")).toContainText("You typed 1 comment and did not save it.");
});

test("somebody with no role reads what is beside a message and comments, and asks no engine", async ({ page, serving }) => {
  const running = await serving(serve(beside()));
  await entered(page, running, "--locale", "ar=translator");
  await page.goto(message(running.url, "nl", "lang/nl.json", "Hello"));
  await expect(part(page, "Translated before")).toContainText("Hoi");
  await expect(page.getByRole("button", { name: "Use this" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Suggest a translation" })).toHaveCount(0);
  await page.keyboard.press("Alt+Enter");
  await expect(translation(page)).toHaveValue("Hallo");
  await page.locator("details.part summary", { hasText: "Comments" }).click();
  await page.getByLabel("Add a comment").fill("Is dit goed?");
  await page.getByRole("button", { name: "Comment", exact: true }).click();
  await expect(page.locator(".said-of-it")).toHaveText("Is dit goed?");
});

test("a server without a store fails at nothing, whichever answer comes first", async ({ page, serving }) => {
  for (const late of ["comments", "history"]) {
    const { url } = await serving(edit(new Project()));
    let answer;
    const held = new Promise((resolve) => (answer = resolve));
    await page.route(`**/api/message/${late}?*`, async (route) => {
      await held;
      await route.continue();
    });
    await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
    await expect(page.getByText("Comments and history are kept where")).toBeVisible();
    answer();
    await expect(page.getByRole("button", { name: "Try again" })).toHaveCount(0);
    await page.unrouteAll({ behavior: "wait" });
  }
});
