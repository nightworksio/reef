// A message the files and the store each changed, in `hybrid` truth over a
// store in SQLite: what each side holds, one of them kept, and what the next
// sync makes of it.

import { Project, entered, expect, message, serve, sync, test } from "../support.mjs";

const HYBRID = `[project]
source = "en"
locales = ["nl", "ar"]
truth = "hybrid"
layer = "container"

[[catalog]]
format = "laravel-json"
path = "lang/{locale}.json"

[[catalog]]
format = "i18next"
path = "app/{locale}.json"
`;

const CART = { cart_one: "{{count}} ding", cart_other: "{{count}} dingen" };

const row = (page, name) => page.locator(".rows li", { hasText: name });
const side = (page, name) => page.locator(".side", { hasText: name });
const region = (page) => page.getByRole("region", { name: "This message is in conflict" });
const settled = (page) => page.locator(".settled");

// The project served, its `path` changed to `there` in the files after each
// text of `here` was saved in the editor under its label, and both found by a
// sync.
async function apart(page, serving, { path, key, here, there, role = "reviewer" }) {
  const files = { "reef.toml": HYBRID, "app/nl.json": CART };
  const project = new Project(files);
  sync(project);
  const running = await serving(serve(project));
  await entered(page, running, "--role=reviewer");
  await page.goto(message(running.url, "nl", path, key));
  for (const [label, text] of Object.entries(here)) {
    await page.getByRole("textbox", { name: label }).fill(text);
  }
  await page.keyboard.press("Control+Enter");
  await expect(page.locator(".status")).toContainText("Saved.");
  project.write(path, there);
  expect(sync(project)).toContain("1 in conflict");
  if (role !== "reviewer") {
    await page.getByRole("button", { name: "Sign out" }).click();
    await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
    await entered(page, running, `--role=${role}`);
  }
  return running;
}

const HELLO = {
  path: "lang/nl.json",
  key: "Hello",
  here: { Translation: "Dag" },
  there: { Hello: "<b>Hoi</b>" },
};

test("the files' version is kept, and is in the editor where nobody said how it stands", async ({ page, serving }) => {
  const { url, project } = await apart(page, serving, HELLO);
  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  await expect(page.locator(".side")).toHaveCount(3);
  await expect(side(page, "Before either changed it")).toContainText("Hallo");
  await expect(side(page, "In this editor")).toContainText("Dag");
  await expect(side(page, "In this editor")).toContainText("reviewed, by Eve, ");
  const files = side(page, "In the project's files");
  // A text of a catalog is a text, whatever it says.
  await expect(files.locator(".text")).toHaveText("<b>Hoi</b>");
  await expect(files).toContainText("changed");
  const keep = files.getByRole("button", { name: "Keep the files' version" });
  await expect(keep).toHaveAccessibleDescription(/In the project's files.*<b>Hoi<\/b>/);
  await keep.focus();
  await page.keyboard.press("Enter");
  await expect(settled(page)).toContainText("the files' version is kept, and is here now");
  await expect(region(page)).toHaveCount(0);
  const field = page.getByRole("textbox", { name: "Translation" });
  await expect(field).toHaveValue("<b>Hoi</b>");
  await expect(field).toBeFocused();

  expect(sync(project)).toContain("0 in conflict");
  await page.reload();
  await expect(field).toHaveValue("<b>Hoi</b>");
  await expect(settled(page)).toBeEmpty();
});

test("of a plural, each text says what its side did to it", async ({ page, serving }) => {
  const { url, project } = await apart(page, serving, {
    path: "app/nl.json",
    key: "cart",
    here: { Other: "{{count}} spullen" },
    there: { ...CART, cart_one: "{{count}} stuk" },
  });
  await page.goto(url);
  await page.getByText("1 in conflict").click();
  const said = (name) => side(page, name).locator(".when");
  await expect(said("Before either changed it")).toHaveText(["One", "Other"]);
  await expect(said("In the project's files")).toHaveText(["One changed", "Other as before"]);
  await expect(said("In this editor")).toHaveText(["One as before", "Other changed"]);
  await page.getByRole("button", { name: "Keep the editor's version" }).click();
  await expect(settled(page)).toContainText("the editor's version is kept");
  await expect(page.getByText("in conflict:")).toHaveCount(0);
  await expect(page.getByRole("searchbox", { name: "Find" })).toBeFocused();
  expect(sync(project)).toContain("0 in conflict");
  expect(project.read("app/nl.json")).toEqual({ cart_one: "{{count}} ding", cart_other: "{{count}} spullen" });
});

test("what both agreed on before is gone back to", async ({ page, serving }) => {
  const { url, project } = await apart(page, serving, HELLO);
  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  await page.getByRole("button", { name: "Go back to this" }).click();
  await expect(settled(page)).toContainText("as it was before either changed it");
  await expect(page.getByRole("textbox", { name: "Translation" })).toHaveValue("Hallo");
  sync(project);
  expect(project.read("lang/nl.json").Hello).toBe("Hallo");
});

test("a side the message is gone from takes it out, once that was asked", async ({ page, serving }) => {
  const { url, project } = await apart(page, serving, { ...HELLO, there: {} });
  await page.goto(url);
  await page.getByText("1 in conflict").click();
  const files = side(page, "In the project's files");
  await expect(files).toContainText("The translation was taken out here.");
  const out = files.getByRole("button", { name: "Take the translation out" });
  await out.focus();
  await page.keyboard.press("Enter");
  const question = page.getByRole("dialog", { name: "Take the translation of Hello out?" });
  await expect(question.getByRole("button", { name: "Leave it" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(question).toHaveCount(0);
  await expect(out).toBeFocused();
  await expect(page.locator(".side")).toHaveCount(3);

  await out.click();
  await question.getByRole("button", { name: "Take it out" }).click();
  // The editor's own text is there until then, and that is said.
  await expect(settled(page)).toContainText("still shows its own until the next `reef sync`");
  await expect(page.locator(".side")).toHaveCount(0);
  await expect(row(page, "Hello")).toContainText("Dag");
  expect(sync(project)).toContain("0 in conflict");
  await page.reload();
  await expect(row(page, "Hello")).toContainText("missing");
});

test("a side that changed since is refused in words, and the sides are read again", async ({ page, serving }) => {
  const { url, project } = await apart(page, serving, HELLO);
  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  await expect(side(page, "In the project's files")).toContainText("Hoi");
  project.write("lang/nl.json", { Hello: "Hee" });
  sync(project);
  await page.getByRole("button", { name: "Keep the files' version" }).click();
  await expect(page.getByRole("alert")).toContainText("changed since its conflict was read");
  await expect(side(page, "In the project's files").locator(".text")).toHaveText("Hee");
  await expect(settled(page)).toBeEmpty();
});

test("a translator is told of it, and takes no side", async ({ page, serving }) => {
  const { url } = await apart(page, serving, { ...HELLO, role: "translator" });
  await page.getByText("1 in conflict").click();
  await expect(page.getByText("Tell whoever looks after the project.")).toBeVisible();
  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  await expect(page.getByText("it waits until that is settled.")).toBeVisible();
  await expect(page.locator(".side")).toHaveCount(0);
});
