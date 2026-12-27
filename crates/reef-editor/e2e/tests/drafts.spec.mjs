// What somebody typed and did not save, kept in their browser.

import { Project, edit, expect, kept, message, standing, test } from "../support.mjs";

const translation = (page) => page.getByRole("textbox", { name: "Translation" });
const offer = (page) => page.getByRole("region", { name: "You typed something here before" });

const NAME = "reef/draft/1/local/nl/lang%2Fnl.json/Bye";

test("a draft of a page that was closed is offered back until it is saved", async ({ context, serving }) => {
  const { url, project } = await serving(edit(new Project()));
  const at = message(url, "nl", "lang/nl.json", "Bye");
  let page = await context.newPage();
  await page.goto(at);
  await translation(page).fill("Doei");
  // Kept once they pause.
  await expect.poll(() => kept(page)).toHaveLength(1);
  const [[name, draft]] = await kept(page);
  expect(name).toBe(NAME);
  expect(Object.keys(JSON.parse(draft)).sort()).toEqual(["seen", "texts"]);
  expect(JSON.parse(draft).texts).toEqual([{ when: "", text: "Doei" }]);
  await page.close();

  page = await context.newPage();
  await page.goto(at);
  await expect(offer(page)).toContainText("Doei");
  await expect(offer(page)).toContainText("Nothing of it is saved yet.");
  await expect(page.getByRole("button", { name: "Go on with it" })).toBeFocused();
  // Offered, and neither written over what is there nor saved.
  await expect(translation(page)).toHaveValue("");
  await expect(translation(page)).not.toBeEditable();
  expect(project.read("lang/nl.json")).toEqual({ Hello: "Hallo" });
  await page.keyboard.press("Enter");
  await expect(translation(page)).toHaveValue("Doei");
  await expect(translation(page)).toBeFocused();
  await page.keyboard.press("Control+Enter");
  await expect(standing(page)).toContainText("Saved.");
  expect(project.read("lang/nl.json").Bye).toBe("Doei");
  expect(await kept(page)).toEqual([]);
  await page.reload();
  await expect(translation(page)).toHaveValue("Doei");
  await expect(offer(page)).toHaveCount(0);
});

test("a page closed as soon as something is typed keeps it all the same", async ({ context, serving }) => {
  const { url } = await serving(edit(new Project()));
  const at = message(url, "nl", "lang/nl.json", "Bye");
  let page = await context.newPage();
  await page.goto(at);
  await translation(page).fill("Do");
  await page.goto("about:blank");
  await page.goto(at);
  await expect(offer(page)).toContainText("Do");
});

test("a text typed as somebody goes on to another message is kept at once", async ({ page, serving }) => {
  const { url } = await serving(edit(new Project()));
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  // Before any pause is over: none of its waits ends while the clock stands.
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 1_000);
  await translation(page).fill("Doei");
  expect(await kept(page)).toEqual([]);
  await page.keyboard.press("Alt+ArrowUp");
  await expect.poll(async () => (await kept(page)).map(([name]) => name)).toEqual([NAME]);
});

test("a draft says that its message moved since, and is discarded when they say so", async ({ context, serving }) => {
  const { url, project } = await serving(edit(new Project()));
  const at = message(url, "nl", "lang/nl.json", "Hello");
  let page = await context.newPage();
  await page.goto(at);
  await translation(page).fill("Hoi");
  await expect.poll(() => kept(page)).toHaveLength(1);
  await page.close();
  project.write("lang/nl.json", { Hello: "Goedendag" });

  page = await context.newPage();
  await page.goto(at);
  await expect(offer(page)).toContainText("The message changed since you typed it.");
  await expect(offer(page)).toContainText("Hoi");
  await expect(translation(page)).toHaveValue("Goedendag");
  await page.getByRole("button", { name: "Discard it" }).click();
  await expect(offer(page)).toHaveCount(0);
  await expect(translation(page)).toHaveValue("Goedendag");
  await expect(translation(page)).toBeEditable();
  expect(await kept(page)).toEqual([]);
  expect(project.read("lang/nl.json")).toEqual({ Hello: "Goedendag" });
});

test("a browser that keeps nothing says so once, and the text stays", async ({ page, serving }) => {
  const { url } = await serving(edit(new Project()));
  await page.addInitScript(() => {
    Storage.prototype.setItem = () => {
      throw new DOMException("full", "QuotaExceededError");
    };
  });
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  await translation(page).fill("Doei");
  await expect(page.getByText("This browser keeps no drafts")).toHaveCount(1);
  await translation(page).fill("Doei!");
  await expect(standing(page)).toContainText("Not saved yet.");
  await expect(page.getByText("This browser keeps no drafts")).toHaveCount(1);
  await expect(page.getByRole("alert")).toHaveCount(0);
  await page.keyboard.press("Alt+ArrowUp");
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText("Bye");
  await page.keyboard.press("Alt+ArrowDown");
  await expect(translation(page)).toHaveValue("Doei!");
});
