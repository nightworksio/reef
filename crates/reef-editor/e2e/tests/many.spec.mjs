// The queue as a whole: conflicts settled, many messages at once, and the
// place somebody comes back to.

import { Project, edit, engine, entered, expect, message, serve, test } from "../support.mjs";

const RECORD = ".reef/state/nl/lang/nl.json.jsonl";

const lines = (...records) => records.map((one) => `${JSON.stringify(one)}\n`).join("");

const apart = () =>
  new Project({
    [RECORD]: lines(
      { key: "Hello", state: "machine", by: "engine:deepl" },
      { key: "Hello", state: "reviewed", by: "person:ana", at: "2026-12-01T10:00:00Z" },
    ),
  });

// `Hello`, `Bye` and `Sign out`, each translated by a machine.
const machined = () => new Project({ "lang/nl.json": { Hello: "Hallo", Bye: "Doei", "Sign out": "Uitloggen" } });

const row = (page, name) => page.locator(".rows li", { hasText: name });

test("a reviewer settles a conflict from the queue, each choice said for what it is", async ({ page, serving }) => {
  const { url, project } = await serving(edit(apart()));
  await page.goto(url);
  await page.getByText("1 in conflict").click();
  const conflict = page.locator(".conflict");
  await expect(conflict.getByRole("link", { name: "Hello" })).toBeVisible();
  await expect(conflict).toContainText("machine, by the engine deepl");
  await expect(conflict).toContainText("reviewed, by ana, ");
  // Neither record says of which text it was.
  await expect(conflict.getByText("This was said of another text.")).toHaveCount(2);
  // The list read again leaves whoever is settling one where they are.
  const first = conflict.getByRole("button", { name: "Settle it so" }).first();
  await first.evaluate((button) => button.setAttribute("data-same", ""));
  await row(page, "Bye").getByRole("checkbox").click();
  await page.getByRole("button", { name: "Mark outdated" }).click();
  await expect(page.getByText("0 marked outdated.")).toBeVisible();
  await expect(first).toHaveAttribute("data-same", "");
  await first.click();
  await expect(page.getByText("in conflict:")).toHaveCount(0);
  await expect(row(page, "Hello")).toContainText("machine");
  expect(project.text(RECORD).trim().split("\n")).toHaveLength(1);
});

test("a conflict is settled where its message is open, and it is written again", async ({ page, serving }) => {
  const { url } = await serving(edit(apart()));
  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  const field = page.getByRole("textbox", { name: "Translation" });
  await expect(field).not.toBeEditable();
  const settling = page.getByRole("region", { name: "This message is in conflict" });
  // Nothing to translate it with is asked for until then.
  await expect(page.getByText("Comments and history are kept where")).toBeVisible();
  await expect(page.getByText("The project has no message")).toHaveCount(0);
  const beside = page.waitForResponse((answer) => answer.url().includes("/api/message/context"));
  await settling.getByRole("button", { name: "Settle it so" }).first().click();
  expect((await beside).status()).toBe(200);
  await expect(settling).toHaveCount(0);
  await expect(field).toBeEditable();
  await expect(field).toBeFocused();
});

test("a conflict that moved since is refused in words, and read again", async ({ page, serving }) => {
  const { url, project } = await serving(edit(apart()));
  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  const settling = page.getByRole("region", { name: "This message is in conflict" });
  await expect(settling.getByRole("button")).toHaveCount(2);
  project.write("lang/nl.json", { Hello: "Goedendag" });
  await settling.getByRole("button").first().click();
  await expect(page.getByRole("alert")).toContainText("changed since its conflict was read");
  await settling.getByRole("button").first().click();
  await expect(settling).toHaveCount(0);
});

test("a translator is told of a conflict, and settles and approves nothing", async ({ page, serving }) => {
  const running = await serving(serve(apart()));
  await entered(page, running, "--role=translator");
  await page.getByText("1 in conflict").click();
  await expect(page.getByText("Tell whoever looks after the project.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Settle it so" })).toHaveCount(0);
  await expect(page.getByRole("checkbox")).toHaveCount(0);
  await expect(page.getByRole("group", { name: "With the messages selected" })).toHaveCount(0);
  await page.goto(message(running.url, "nl", "lang/nl.json", "Hello"));
  await expect(page.getByText("This message was changed in two places, and it waits")).toBeVisible();
  await expect(page.getByRole("button", { name: "Settle it so" })).toHaveCount(0);
});

const moved = async (page, name, to) => {
  await row(page, name).getByRole("link").click();
  await page.getByRole("button", { name: to, exact: true }).click();
  await expect(page.locator(".status")).toContainText(`It is ${to} now.`);
  await page.getByRole("link", { name: "All messages" }).click();
};

test("many are approved by the keyboard, and those refused stay selected with why", async ({ page, serving }) => {
  const { url, project } = await serving(edit(machined()));
  await page.goto(`${url}/queue/nl?state=machine`);
  await moved(page, "Hello", "reviewed");
  await moved(page, "Bye", "reviewed");
  await page.getByRole("button", { name: /^all/ }).click();
  await row(page, "Hello").getByRole("link").focus();
  const picking = page.getByRole("group", { name: "With the messages selected" });
  await page.keyboard.press("Space");
  await expect(picking).toContainText("1 selected");
  await expect(row(page, "Hello").getByRole("checkbox")).toBeChecked();
  await page.keyboard.press("Space");
  await expect(picking).toContainText("Space selects the message you are at");
  // Down to the last, all of them selected on the way.
  for (let at = 0; at < 5; at += 1) await page.keyboard.press("Shift+ArrowDown");
  await expect(picking).toContainText("6 selected");
  // From the list, a tab leads to what is done with them.
  await page.keyboard.press("Tab");
  await expect(picking.getByRole("button", { name: "Approve", exact: true })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(picking).toContainText("2 approved. 4 were not, and are still selected");
  await expect(row(page, "Hello")).toContainText("approved");
  await expect(row(page, "Hello").getByRole("checkbox")).not.toBeChecked();
  await expect(row(page, "Sign out")).toContainText("no transition leads from `machine` to `approved`");
  await expect(row(page, "Sign out").getByRole("checkbox")).toBeChecked();
  expect(project.text(RECORD).match(/"state":"approved"/g)).toHaveLength(2);
});

test("many are marked outdated by the mouse, a click with shift selecting between", async ({ page, serving }) => {
  const { url } = await serving(edit(machined()));
  await page.goto(url);
  await row(page, "Hello").getByRole("checkbox").click();
  await row(page, "Bye").getByRole("checkbox").click({ modifiers: ["Shift"] });
  const picking = page.getByRole("group", { name: "With the messages selected" });
  await expect(picking).toContainText("5 selected");
  await row(page, "Paid on").getByRole("checkbox").click();
  await row(page, "<img").getByRole("checkbox").click();
  // One that the list shows no more is still among them, and is said to be.
  await page.getByRole("searchbox", { name: "Find" }).fill("hello");
  await expect(picking).toContainText("3 selected, 2 of them not in this list");
  await page.getByRole("searchbox", { name: "Find" }).fill("");
  await picking.getByRole("button", { name: "Mark outdated" }).click();
  await expect(picking).toContainText("3 marked outdated.");
  await expect(page.getByRole("button", { name: "outdated 3" })).toBeVisible();
  await expect(page.getByRole("checkbox", { checked: true })).toHaveCount(0);
});

test("many are translated again once a question says how many, and are said to be queued", async ({ page, serving }) => {
  const stub = await engine({ Hello: "Hoi", Bye: "Dag", "Sign out": "Afmelden" });
  let answer;
  stub.held = new Promise((resolve) => (answer = resolve));
  try {
    const project = machined().configure(stub.toml);
    project.write(RECORD, lines({ key: "Sign out", state: "approved", by: "person:ana" }));
    const { url } = await serving(edit(project));
    await page.goto(url);
    const picking = page.getByRole("group", { name: "With the messages selected" });
    for (const name of ["Hello", "Bye", "Sign out"]) await row(page, name).getByRole("checkbox").click();
    const again = picking.getByRole("button", { name: "Translate again…" });
    await again.focus();
    // A key pressed twice asks, and asks no engine: the focus is on what leaves
    // it.
    await page.keyboard.press("Enter");
    const question = page.getByRole("dialog", { name: "Translate 2 messages again?" });
    await expect(question).toContainText("which may cost money");
    await expect(question).toContainText("1 message of those selected is not asked for");
    await expect(question.getByRole("button", { name: "Not now" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(question).toHaveCount(0);
    await expect(again).toBeFocused();
    await page.keyboard.press("Enter");
    await page.keyboard.press("Escape");
    await expect(again).toBeFocused();
    await expect(picking).toContainText("3 selected");
    expect(stub.asked).toBe(0);

    await page.keyboard.press("Enter");
    await question.getByRole("button", { name: "Translate again" }).click();
    await expect(picking).toContainText("2 messages are queued to be translated again.");
    await expect(picking).toContainText("1 selected");
    // They are queued, and not done.
    await expect(row(page, "Hello")).toContainText("Hallo");
    answer();
    await expect.poll(() => project.read("lang/nl.json").Hello).toBe("Hoi");
    await picking.getByRole("button", { name: "Read the list again" }).click();
    await expect(row(page, "Hello")).toContainText("Hoi");
    await expect(row(page, "Bye")).toContainText("Dag");
    await expect(row(page, "Sign out")).toContainText("Uitloggen");

    // Of what an engine may not replace alone, nothing is asked.
    await again.click();
    await expect(picking).toContainText("1 message of those selected is not asked for");
    await expect(page.getByRole("dialog")).toHaveCount(0);
  } finally {
    answer();
    stub.close();
  }
});

test("a translator has many translated again and approves none, and a refusal is said", async ({ page, serving }) => {
  const stub = await engine({});
  try {
    const running = await serving(serve(machined().configure(stub.toml)));
    await entered(page, running, "--role=translator");
    await page.route("**/api/translate", (route) => route.abort());
    await row(page, "Hello").getByRole("link").focus();
    await page.keyboard.press("Space");
    const picking = page.getByRole("group", { name: "With the messages selected" });
    await expect(picking.getByRole("button", { name: "Approve", exact: true })).toHaveCount(0);
    await expect(picking.getByRole("button", { name: "Mark outdated" })).toHaveCount(0);
    await picking.getByRole("button", { name: "Translate again…" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Translate again" }).click();
    await expect(page.getByRole("alert")).toContainText("Reef does not answer.");
    // What was not asked for is still selected.
    await expect(picking).toContainText("1 selected");
    await page.unroute("**/api/translate");
    await picking.getByRole("button", { name: "Translate again…" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Translate again" }).click();
    await expect(picking).toContainText("1 message is queued to be translated again.");
    // The button that asked is gone, and the focus is not lost with it.
    await expect(picking.getByRole("button", { name: "Select all shown" })).toBeFocused();
  } finally {
    stub.close();
  }
});

test("without an engine nothing is offered to be translated again", async ({ page, serving }) => {
  const { url } = await serving(edit(machined()));
  await page.goto(url);
  await row(page, "Hello").getByRole("checkbox").click();
  await expect(page.getByRole("button", { name: "Mark outdated" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Translate again…" })).toHaveCount(0);
});

test("an approval is of what was seen: one changed since is refused", async ({ page, serving }) => {
  const { url, project } = await serving(edit(machined()));
  await page.goto(`${url}/queue/nl?state=machine`);
  await moved(page, "Hello", "reviewed");
  await page.getByRole("button", { name: /^reviewed/ }).click();
  await row(page, "Hello").getByRole("checkbox").click();
  project.write("lang/nl.json", { ...project.read("lang/nl.json"), Hello: "Goedendag" });
  await page.getByRole("button", { name: "Approve", exact: true }).click();
  const picking = page.getByRole("group", { name: "With the messages selected" });
  await expect(picking).toContainText("0 approved. 1 was not, and is still selected");
  expect(project.text(RECORD)).not.toContain('"approved"');
});

test("somebody who comes back is where they were, however far down", async ({ page, serving }) => {
  const names = Array.from({ length: 450 }, (_, at) => `Text ${String(at).padStart(3, "0")}`);
  const english = Object.fromEntries(names.map((name) => [name, name]));
  const { url } = await serving(edit(new Project({ "lang/en.json": english, "lang/nl.json": {} })));
  await page.goto(url);
  await expect(page.locator(".row")).toHaveCount(200);
  await page.getByRole("button", { name: "Show more" }).click();
  await page.getByRole("link", { name: /^Text 350/ }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Text 350");
  await page.goBack();
  const back = page.getByRole("link", { name: /^Text 350/ });
  await expect(back).toBeFocused();
  await expect(back).toBeInViewport();

  // Translated, it is missing no more: the one after it is where it was.
  await page.getByRole("button", { name: /^missing/ }).click();
  await page.getByRole("button", { name: "Show more" }).click();
  await back.click();
  await page.getByRole("textbox", { name: "Translation" }).fill("Vertaald");
  await page.keyboard.press("Control+Enter");
  await expect(page.locator(".status")).toContainText("Saved.");
  await page.getByRole("link", { name: "All messages" }).click();
  await expect(page.getByRole("link", { name: /^Text 351/ })).toBeFocused();
});
